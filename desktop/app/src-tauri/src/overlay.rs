// SPDX-License-Identifier: GPL-3.0-only
//! The "Clipping is on" card shown over a game when its buffer starts: a small transparent,
//! click-through, always-on-top window that never takes focus. Nothing is injected into the game.
//! A game in exclusive fullscreen hides every other window, so there it falls back to a notification.

use std::time::Duration;

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};

const LABEL: &str = "overlay";
const SIZE: (f64, f64) = (400.0, 88.0);
const SHOWN_FOR: Duration = Duration::from_millis(3500);

fn exclusive_fullscreen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Top-right corner of the work area of the monitor `hwnd` is on, in physical pixels.
fn corner(hwnd: isize, width: f64, margin: i32) -> Option<PhysicalPosition<i32>> {
    unsafe {
        let mon = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut info).ok().ok()?;
        let r = info.rcWork;
        Some(PhysicalPosition::new(r.right - width as i32 - margin, r.top + margin))
    }
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Shows `title` and `sub` over the game window `hwnd` for a few seconds.
pub fn show(app: &AppHandle, hwnd: isize, title: &str, sub: &str) {
    if exclusive_fullscreen() {
        let _ = app.notification().builder().title(title).body(sub).show();
        return;
    }
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let url = format!("index.html#overlay?t={}&s={}", encode(title), encode(sub));
    let Ok(w) = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("UniClip overlay")
        .inner_size(SIZE.0, SIZE.1)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
    else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    if let Some(pos) = corner(hwnd, SIZE.0 * scale, (24.0 * scale) as i32) {
        let _ = w.set_position(pos);
    }
    let _ = w.set_ignore_cursor_events(true);
    let _ = w.show();
    // Destroyed, not hidden: a webview left around would cost RAM for the whole session.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOWN_FOR);
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_for_a_url_fragment() {
        assert_eq!(super::encode("Garry's Mod · 2:00"), "Garry%27s%20Mod%20%C2%B7%202%3A00");
    }
}
