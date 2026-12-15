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
        app.state::<session::State>()
            .settings
            .lock()
            .unwrap()
            .preview = true;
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
