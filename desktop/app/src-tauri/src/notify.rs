//! Windows notifications sent as UniClip, not PowerShell.
//!
//! Tauri's notification plugin only uses the app's own id for an installed app, so a build run from
//! anywhere else showed "Windows PowerShell". Registering the id under HKCU is enough for Windows to
//! show our name and icon (no Start menu shortcut needed).

use std::path::Path;

const APP_ID: &str = "app.uniclip.desktop";

/// Registers the id with its display name and icon. Cheap and idempotent: run at every start.
pub fn register(data_dir: &Path) {
    let icon = data_dir.join("notify-icon.png");
    if !icon.exists() {
        let _ = std::fs::create_dir_all(data_dir);
        let _ = std::fs::write(&icon, include_bytes!("../icons/128x128.png"));
    }
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe {
        let mut key = HKEY::default();
        let path = wide(&format!(r"Software\Classes\AppUserModelId\{APP_ID}"));
        if RegCreateKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(path.as_ptr()), None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None).is_err() {
            return;
        }
        for (name, value) in [("DisplayName", "UniClip".to_string()), ("IconUri", icon.display().to_string())] {
            let v = wide(&value);
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            let _ = RegSetValueExW(key, windows::core::PCWSTR(wide(name).as_ptr()), None, REG_SZ, Some(bytes));
        }
        let _ = RegCloseKey(key);
    }
}

pub fn show(title: &str, body: &str) {
    let _ = tauri_winrt_notification::Toast::new(APP_ID).title(title).text1(body).show();
}
