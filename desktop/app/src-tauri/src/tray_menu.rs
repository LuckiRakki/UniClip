// SPDX-License-Identifier: GPL-3.0-only
//! UniClip's own tray menu (Tray menu board): a small themed window opened at the tray icon on
//! right-click and destroyed as soon as it loses focus, so it costs no memory while closed.

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const LABEL: &str = "traymenu";
const SIZE: (f64, f64) = (288.0, 336.0);

/// Opens the menu with its bottom-right corner at `at` (the click), kept inside that monitor.
pub fn show(app: &AppHandle, at: PhysicalPosition<f64>) {
    close(app);
    let Ok(w) = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#traymenu".into()))
        .title("UniClip")
        .inner_size(SIZE.0, SIZE.1)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .map_err(|e| eprintln!("tray menu: {e}"))
    else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let (wd, ht) = ((SIZE.0 * scale) as i32, (SIZE.1 * scale) as i32);
    let (mut x, mut y) = (at.x as i32 - wd, at.y as i32 - ht);
    if let Ok(Some(m)) = w.monitor_from_point(at.x, at.y) {
        let (p, s) = (m.work_area().position, m.work_area().size);
        x = x.clamp(p.x, p.x + s.width as i32 - wd);
        y = y.clamp(p.y, p.y + s.height as i32 - ht);
    }
    let _ = w.set_position(PhysicalPosition::new(x, y));
    // Close when it loses focus to another app. Windows also sends a focus-lost while focus
    // moves into the window's own webview (right after it opens), so wait a moment and check
    // that focus really went elsewhere.
    let app2 = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Focused(false) = e {
            let app = app2.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if let Some(w) = app.get_webview_window(LABEL) {
                    if !w.is_focused().unwrap_or(false) {
                        close(&app);
                    }
                }
            });
        }
    });
    let _ = w.show();
    let _ = w.set_focus();
}

pub fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}
