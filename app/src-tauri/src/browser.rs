//! Address of the page shown in a browser window (SPEC CAP-09), read from the
//! address bar through UI Automation. Best effort: a short timeout, `None` on
//! any failure or for apps that are not browsers.

use std::time::Duration;

/// Browsers whose address bar we know how to find.
const BROWSERS: [&str; 6] = ["chrome", "msedge", "edge", "brave", "firefox", "opera"];

/// The window's app name looks like a browser (process or product name).
pub fn is_browser(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    BROWSERS.iter().any(|b| app.contains(b))
}

/// Keeps what an address bar can hold; adds `https://` when the browser hides it.
pub fn normalize(value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() || v.contains(char::is_whitespace) {
        return None; // empty, or the user is typing a search
    }
    if v.contains("://") || v.starts_with("about:") {
        return Some(v.to_string());
    }
    let host = v.split('/').next().unwrap_or("");
    let looks_like_host = host.contains('.') || host.starts_with("localhost");
    looks_like_host.then(|| format!("https://{v}"))
}

/// Reads the address bar of the window `hwnd` (at most ~400 ms).
pub fn url(app: Option<&str>, hwnd: Option<u32>) -> Option<String> {
    if !app.is_some_and(is_browser) {
        return None;
    }
    let hwnd = hwnd?;
    let (tx, rx) = std::sync::mpsc::channel();
    // UI Automation needs COM: keep it on its own short-lived thread.
    std::thread::spawn(move || {
        let _ = tx.send(read_address_bar(hwnd));
    });
    rx.recv_timeout(Duration::from_millis(400))
        .ok()
        .flatten()
        .and_then(|v| normalize(&v))
}

#[cfg(windows)]
fn read_address_bar(hwnd: u32) -> Option<String> {
    use uiautomation::{
        controls::ControlType, patterns::UIValuePattern, types::Handle, UIAutomation,
    };

    let automation = UIAutomation::new().ok()?;
    let window = automation
        .element_from_handle(Handle::from(hwnd as isize))
        .ok()?;
    // Chromium and Firefox: the first edit field of the window is the address bar.
    let edit = automation
        .create_matcher()
        .from(window)
        .control_type(ControlType::Edit)
        .depth(30)
        .timeout(300)
        .find_first()
        .ok()?;
    edit.get_pattern::<UIValuePattern>().ok()?.get_value().ok()
}

#[cfg(not(windows))]
fn read_address_bar(_hwnd: u32) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_are_recognised() {
        assert!(is_browser("Google Chrome"));
        assert!(is_browser("msedge.exe"));
        assert!(is_browser("Firefox"));
        assert!(!is_browser("Code"));
    }

    #[test]
    fn address_bar_values() {
        assert_eq!(
            normalize("github.com/a/b").as_deref(),
            Some("https://github.com/a/b")
        );
        assert_eq!(
            normalize("localhost:5173/x").as_deref(),
            Some("https://localhost:5173/x")
        );
        assert_eq!(
            normalize("http://127.0.0.1:3000").as_deref(),
            Some("http://127.0.0.1:3000")
        );
        assert_eq!(normalize("how to center a div"), None);
        assert_eq!(normalize(""), None);
    }

    /// Manual check: `cargo test -p vibe-review open_browser_urls -- --ignored --nocapture`
    /// prints the address of every open browser window.
    #[test]
    #[ignore]
    fn open_browser_urls() {
        for w in xcap::Window::all().unwrap() {
            let app = w.app_name().unwrap_or_default();
            if is_browser(&app) && !w.is_minimized().unwrap_or(true) {
                println!("{app}: {:?}", url(Some(&app), w.id().ok()));
            }
        }
    }
}
