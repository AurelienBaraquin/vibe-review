//! One-shot private link (SPEC EXP-05): a local HTTP server that serves the
//! sealed review behind a random token, exposed by a free Cloudflare Quick
//! Tunnel (no account).
//!
//! New quick tunnel names can take minutes to appear in DNS (cloudflared issue
//! #1835), so the link is prepared when the review **starts** and the review is
//! attached when it ends. It closes 2 minutes after the first complete
//! download (the bytes are still travelling, a failed download can be retried)
//! or 15 minutes after the review was attached. One link at a time.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

use tauri::AppHandle;

use crate::{
    log,
    session::{pill, PillState},
};

/// How long the review stays downloadable once attached.
const TTL: Duration = Duration::from_secs(15 * 60);
/// A prepared link with no review attached closes after this.
const IDLE: Duration = Duration::from_secs(3 * 3600);
/// Kept open after the first complete send.
const GRACE: Duration = Duration::from_secs(120);
const START_TIMEOUT: Duration = Duration::from_secs(40);

#[derive(Default)]
struct Payload {
    bytes: Option<Arc<Vec<u8>>>,
    attached: Option<Instant>,
}

struct Link {
    child: Child,
    stop: Arc<AtomicBool>,
    payload: Arc<Mutex<Payload>>,
    url: String,
}

static CURRENT: Mutex<Option<Link>> = Mutex::new(None);
/// A link is being started in the background by `prepare`.
static PREPARING: AtomicBool = AtomicBool::new(false);

/// Closes the open link, if any. Returns whether one was open.
pub fn close() -> bool {
    let link = CURRENT.lock().unwrap().take();
    match link {
        Some(mut link) => {
            link.stop.store(true, Ordering::SeqCst);
            let _ = link.child.kill();
            let _ = link.child.wait();
            true
        }
        None => false,
    }
}

pub fn is_open() -> bool {
    CURRENT.lock().unwrap().is_some()
}

/// Opens a link in the background, ready for the review being recorded.
pub fn prepare(app: &AppHandle) {
    close();
    PREPARING.store(true, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        match start(&app) {
            Ok(link) => {
                log(
                    &app,
                    format!("Private link prepared: {}", host_of(&link.url)),
                );
                *CURRENT.lock().unwrap() = Some(link);
                crate::refresh_tray(&app);
            }
            Err(e) => log(&app, format!("Private link not prepared: {e}")),
        }
        PREPARING.store(false, Ordering::SeqCst);
    });
}

/// Attaches the sealed review to the prepared link (or opens one now) and
/// returns the URL to download it.
pub fn open(app: &AppHandle, bytes: Vec<u8>) -> Result<String, String> {
    // A link being prepared in the background may still be starting.
    let deadline = Instant::now() + START_TIMEOUT;
    while PREPARING.load(Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    if !is_open() {
        let link = start(app)?;
        *CURRENT.lock().unwrap() = Some(link);
    }
    let guard = CURRENT.lock().unwrap();
    let link = guard.as_ref().ok_or("private link closed")?;
    *link.payload.lock().unwrap() = Payload {
        bytes: Some(Arc::new(bytes)),
        attached: Some(Instant::now()),
    };
    Ok(link.url.clone())
}

fn host_of(url: &str) -> &str {
    url.rsplit_once('/').map(|(h, _)| h).unwrap_or(url)
}

/// Starts the local server and the tunnel.
fn start(app: &AppHandle) -> Result<Link, String> {
    let server = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = server.local_addr().map_err(|e| e.to_string())?.port();
    let token = vr_core::seal::new_key();

    let bin = super::cloudflared::ensure(app)?;
    let mut cmd = Command::new(bin);
    cmd.args(["tunnel", "--no-autoupdate", "--url"])
        .arg(format!("http://127.0.0.1:{port}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("cloudflared: {e}"))?;
    // cloudflared prints the URL on stderr; keep draining it so it never blocks.
    let (tx, rx) = mpsc::channel();
    let stderr = child.stderr.take().ok_or("cloudflared: no output")?;
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(url) = find_url(&line) {
                let _ = tx.send(url);
            }
        }
    });
    let host = match rx.recv_timeout(START_TIMEOUT) {
        Ok(host) => host,
        Err(_) => {
            let _ = child.kill();
            return Err("Cloudflare gave no link (offline, or blocked on this network?)".into());
        }
    };

    let stop = Arc::new(AtomicBool::new(false));
    let payload = Arc::new(Mutex::new(Payload::default()));
    let app = app.clone();
    let path = format!("/{token}");
    let (thread_stop, thread_payload) = (stop.clone(), payload.clone());
    std::thread::spawn(move || {
        let sent = serve(&server, &path, &thread_payload, &thread_stop, GRACE, || {
            log(&app, "The agent downloaded the review");
            pill(
                &app,
                PillState::Ready {
                    message: "The agent got the review".into(),
                },
            );
            crate::session::hide_pill_later(&app);
        });
        if thread_stop.load(Ordering::SeqCst) {
            return; // Replaced by a newer link, or closed by the user.
        }
        close();
        crate::refresh_tray(&app);
        log(
            &app,
            if sent {
                "Private link closed"
            } else {
                "Private link expired without a download"
            },
        );
    });
    Ok(Link {
        child,
        stop,
        payload,
        url: format!("{host}/{token}"),
    })
}

/// Serves until `grace` after the first complete send, the deadlines, or
/// `stop`. Returns whether the review was sent. A minimal HTTP/1.1 server:
/// one request per connection, then close.
fn serve(
    server: &TcpListener,
    path: &str,
    payload: &Mutex<Payload>,
    stop: &AtomicBool,
    grace: Duration,
    mut on_first: impl FnMut(),
) -> bool {
    let started = Instant::now();
    let mut closes_at: Option<Instant> = None;
    let _ = server.set_nonblocking(true);
    while !stop.load(Ordering::SeqCst) {
        let (bytes, attached) = {
            let p = payload.lock().unwrap();
            (p.bytes.clone(), p.attached)
        };
        let deadline = closes_at
            .or(attached.map(|t| t + TTL))
            .unwrap_or(started + IDLE);
        if Instant::now() >= deadline {
            break;
        }
        match server.accept() {
            Ok((stream, _)) => {
                if answer(stream, path, bytes.as_deref()).unwrap_or(false) && closes_at.is_none() {
                    closes_at = Some(Instant::now() + grace);
                    on_first();
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    closes_at.is_some()
}

/// Answers one request; `Ok(true)` when the review was sent in full.
fn answer(mut stream: TcpStream, path: &str, bytes: Option<&Vec<u8>>) -> std::io::Result<bool> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(120)))?;
    // Read the request head (bounded).
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16 * 1024 {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&buf[..n]);
    }
    let line = String::from_utf8_lossy(&head);
    let mut parts = line.split_whitespace();
    let ours = parts.next() == Some("GET") && parts.next() == Some(path);
    let sent = match (ours, bytes) {
        (true, Some(bytes)) => {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(header.as_bytes())?;
            stream.write_all(bytes)?;
            true
        }
        (true, None) => {
            // Review still being recorded: the fetch script retries.
            stream.write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 10\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
            false
        }
        (false, _) => {
            stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
            false
        }
    };
    stream.flush()?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(sent)
}

/// The quick tunnel URL in a cloudflared log line.
fn find_url(line: &str) -> Option<String> {
    line.match_indices("https://").find_map(|(i, _)| {
        let url: String = line[i..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-'))
            .collect();
        url.ends_with(".trycloudflare.com").then_some(url)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_quick_tunnel_url() {
        let line = "2026-12-16T10:00:00Z INF |  https://calm-river-test.trycloudflare.com                    |";
        assert_eq!(
            find_url(line).as_deref(),
            Some("https://calm-river-test.trycloudflare.com")
        );
        assert_eq!(
            find_url("INF see https://www.cloudflare.com/website-terms/"),
            None
        );
    }

    #[test]
    fn waits_for_the_review_then_serves_it() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let stop = AtomicBool::new(false);
        let payload = Arc::new(Mutex::new(Payload::default()));
        let attach = payload.clone();
        let client = std::thread::spawn(move || {
            let get = |p: &str| {
                reqwest::blocking::get(format!("http://127.0.0.1:{port}{p}"))
                    .map(|r| (r.status().as_u16(), r.bytes().unwrap().to_vec()))
                    .unwrap()
            };
            let early = get("/tok");
            let wrong = get("/nope");
            *attach.lock().unwrap() = Payload {
                bytes: Some(Arc::new(b"sealed".to_vec())),
                attached: Some(Instant::now()),
            };
            (early, wrong, get("/tok"))
        });
        let mut first = 0;
        assert!(serve(
            &server,
            "/tok",
            &payload,
            &stop,
            Duration::ZERO,
            || first += 1
        ));
        let (early, wrong, right) = client.join().unwrap();
        assert_eq!(early.0, 503);
        assert_eq!(wrong.0, 404);
        assert_eq!(right, (200, b"sealed".to_vec()));
        assert_eq!(first, 1);
    }
}
