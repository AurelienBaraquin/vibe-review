//! Dev self-test (`VR_SELFTEST=1`, debug builds only): drives a whole review by
//! script — screenshot, freeze & draw, region, replay, note, preview — so the
//! pipeline can be checked without touching the keyboard or the mouse.
//! It covers the screen for a few seconds.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::{log, note, overlay, preview, replay, session};

fn wait(s: f64) {
    std::thread::sleep(Duration::from_secs_f64(s));
}

pub fn run(app: AppHandle) {
    std::thread::spawn(move || {
        // In memory only: the user's settings file is not touched.
        {
            let state = app.state::<session::State>();
            let mut s = state.settings.lock().unwrap();
            s.preview = true;
            // VR_SELFTEST_REMOTE=1: also send through a real private link.
            s.remote = std::env::var("VR_SELFTEST_REMOTE").is_ok_and(|v| v == "1");
            // VR_SELFTEST_REPO=<git url>: push the review to a branch there.
            if let Ok(repo) = std::env::var("VR_SELFTEST_REPO") {
                s.remote = true;
                s.tunnel = std::env::var("VR_SELFTEST_REMOTE").is_ok_and(|v| v == "1");
                s.projects.push(crate::settings::Project {
                    name: "Self-test".into(),
                    repo,
                    words: String::new(),
                });
                s.active_project = Some("Self-test".into());
            }
        }
        wait(2.0);
        session::toggle(&app);
        wait(1.0);
        session::take_capture(&app);
        wait(1.0);
        overlay::start(&app, overlay::FreezeMode::Draw);
        wait(5.0);
        overlay::start(&app, overlay::FreezeMode::Region);
        wait(4.0);
        replay::save(&app);
        wait(2.0);
        note::open(&app);
        wait(2.0);
        let shown = app.get_webview_window("note").is_some();
        note::finish(
            &app,
            Some(format!("self-test note (window shown: {shown})")),
        );
        wait(1.0);
        session::toggle(&app);

        // Preview: wait for the window, then send with one capture removed.
        for _ in 0..240 {
            if app.get_webview_window("preview").is_some() {
                break;
            }
            wait(0.5);
        }
        wait(2.0);
        let shown = app.get_webview_window("preview").is_some();
        let result = preview::preview_load(app.clone()).and_then(|data| {
            tauri::async_runtime::block_on(preview::preview_send(
                app.clone(),
                format!("{} (edited)", data.transcript),
                vec!["capture_03".into()],
            ))
        });
        log(
            &app,
            format!("Self-test preview (window shown: {shown}): {result:?}"),
        );
    });
}
