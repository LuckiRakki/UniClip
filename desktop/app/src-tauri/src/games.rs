// SPDX-License-Identifier: GPL-3.0-only
//! Game detection: looks at the foreground window's executable every couple of seconds and
//! matches it against known games and the usual game install folders.

use windows::Win32::Foundation::{CloseHandle, HWND, STILL_ACTIVE};
use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsIconic};
use windows::core::PWSTR;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// Display name: the store's name when we can find it ("Garry's Mod"), else `key`.
    pub name: String,
    /// The raw name from the install folder or known exe ("GarrysMod"); user renames are keyed by it.
    pub key: String,
    pub pid: u32,
    pub hwnd: isize,
    pub exe: String,
}

/// Executables whose install folder doesn't give a good name, or that live outside game folders.
const KNOWN: &[(&str, &str)] = &[
    ("fortniteclient-win64-shipping.exe", "Fortnite"),
    ("rdr2.exe", "Red Dead Redemption 2"),
    ("cyberpunk2077.exe", "Cyberpunk 2077"),
    ("valorant-win64-shipping.exe", "VALORANT"),
    ("cs2.exe", "Counter-Strike 2"),
    ("r5apex.exe", "Apex Legends"),
    ("r5apex_dx12.exe", "Apex Legends"),
    ("overwatch.exe", "Overwatch 2"),
    ("rocketleague.exe", "Rocket League"),
    ("minecraft.windows.exe", "Minecraft"),
    ("leagueoflegends.exe", "League of Legends"),
    ("gta5.exe", "Grand Theft Auto V"),
    ("gta5_enhanced.exe", "Grand Theft Auto V"),
    ("eldenring.exe", "ELDEN RING"),
    ("cod.exe", "Call of Duty"),
    ("robloxplayerbeta.exe", "Roblox"),
    ("marvel-win64-shipping.exe", "Marvel Rivals"),
];

/// Folders whose next path part is the game's name.
const GAME_ROOTS: &[&str] = &["\\steamapps\\common\\", "\\epic games\\", "\\xboxgames\\", "\\gog games\\", "\\riot games\\", "\\ubisoft game launcher\\games\\", "\\ea games\\"];

/// Name for a running executable, if it looks like a game.
pub fn game_name(exe_path: &str) -> Option<String> {
    let lower = exe_path.to_lowercase();
    let file = lower.rsplit('\\').next()?;
    if let Some((_, name)) = KNOWN.iter().find(|(exe, _)| *exe == file) {
        return Some(name.to_string());
    }
    for root in GAME_ROOTS {
        if let Some(i) = lower.find(root) {
            let start = i + root.len();
            let folder = exe_path[start..].split('\\').next()?;
            // The launcher itself is not a game.
            if !folder.is_empty() && !folder.eq_ignore_ascii_case("launcher") && !file.contains("launcher") {
                return Some(folder.to_string());
            }
        }
    }
    None
}

/// The name the game's store shows, read from the store's own install records:
/// Steam's appmanifest_*.acf next to steamapps\common, or Epic's launcher manifests.
pub fn store_name(exe_path: &str, folder: &str) -> Option<String> {
    let lower = exe_path.to_lowercase();
    if let Some(i) = lower.find(r"\steamapps\common\") {
        let steamapps = std::path::Path::new(&exe_path[..i + r"\steamapps".len()]);
        for entry in std::fs::read_dir(steamapps).ok()?.flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            if acf_value(&text, "installdir").is_some_and(|d| d.eq_ignore_ascii_case(folder)) {
                return acf_value(&text, "name");
            }
        }
        return None;
    }
    let manifests = std::env::var("ProgramData").ok()? + r"\Epic\EpicGamesLauncher\Data\Manifests";
    for entry in std::fs::read_dir(manifests).ok()?.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let (Some(dir), Some(name)) = (v["InstallLocation"].as_str(), v["DisplayName"].as_str()) else { continue };
        if !dir.is_empty() && lower.starts_with(&(dir.trim_end_matches('\\').to_lowercase() + "\\")) {
            return Some(name.to_string());
        }
    }
    None
}

/// A top-level `"key" "value"` from a Steam .acf file.
fn acf_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let parts: Vec<&str> = line.split('"').collect();
        // "key", tabs, "value" splits into ["", key, tabs, value, ""]
        (parts.len() >= 5 && parts[1].eq_ignore_ascii_case(key)).then(|| parts[3].to_string())
    })
}

fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// File name of the foreground window's program ("KeePassXC.exe"), if any.
pub fn foreground_exe() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let exe = exe_path(pid)?;
        Some(exe.rsplit(['\\', '/']).next().unwrap_or(&exe).to_string())
    }
}

/// The game in the foreground right now, if any (minimized windows don't count).
pub fn foreground_game() -> Option<Game> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let exe = exe_path(pid)?;
        let key = game_name(&exe)?;
        let name = store_name(&exe, &key).unwrap_or_else(|| key.clone());
        Some(Game { name, key, pid, hwnd: hwnd.0 as isize, exe })
    }
}

pub fn is_running(pid: u32) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == STILL_ACTIVE.0 as u32
    }
}

pub fn window_alive(hwnd: isize) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(HWND(hwnd as _))).as_bool() }
}

/// Makes a game name safe as a Windows folder and file name.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "LPT1", "LPT2", "LPT3"];
    if cleaned.is_empty() || reserved.contains(&cleaned.to_uppercase().as_str()) { "Other".into() } else { cleaned }
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn saves_exe_icon() {
        let out = std::env::temp_dir().join("uniclip-icon-test.png");
        super::save_icon(r"C:\Windows\explorer.exe", &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_known_exes_and_folders() {
        assert_eq!(game_name(r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe").as_deref(), Some("Fortnite"));
        assert_eq!(game_name(r"D:\SteamLibrary\steamapps\common\Hades II\Ship\Hades2.exe").as_deref(), Some("Hades II"));
        assert_eq!(game_name(r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"), None);
        assert_eq!(game_name(r"C:\Windows\explorer.exe"), None);
    }

    #[test]
    fn reads_acf_values() {
        let acf = "\"AppState\"
{
	\"appid\"		\"4000\"
	\"name\"		\"Garry's Mod\"
	\"installdir\"		\"GarrysMod\"
}";
        assert_eq!(acf_value(acf, "name").as_deref(), Some("Garry's Mod"));
        assert_eq!(acf_value(acf, "installdir").as_deref(), Some("GarrysMod"));
        assert_eq!(acf_value(acf, "missing"), None);
    }

    #[test]
    fn folder_names_are_windows_safe() {
        assert_eq!(folder_name("Tom Clancy's: Rainbow Six?"), "Tom Clancy's Rainbow Six");
        assert_eq!(folder_name("con"), "Other");
        assert_eq!(folder_name("  ...  "), "Other");
    }
}

/// Saves the exe's main icon as a 64x64 PNG with transparency.
pub fn save_icon(exe: &str, out: &std::path::Path) -> Result<(), String> {
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW};
    const S: u32 = 64;
    let mut path = [0u16; 260];
    for (d, c) in path.iter_mut().zip(exe.encode_utf16().take(259)) {
        *d = c;
    }
    let mut pixels = vec![0u8; (S * S * 4) as usize];
    unsafe {
        let mut icon = [HICON::default()];
        if PrivateExtractIconsW(&path, 0, S as i32, S as i32, Some(&mut icon), None, 0) != 1 || icon[0].is_invalid() {
            return Err("no icon".into());
        }
        let mut info = ICONINFO::default();
        let got = GetIconInfo(icon[0], &mut info);
        let _ = DestroyIcon(icon[0]);
        got.map_err(|e| e.to_string())?;
        let dc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: S as i32, biHeight: -(S as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let rows = GetDIBits(dc, info.hbmColor, 0, S, Some(pixels.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        if rows != S as i32 {
            return Err("icon has no color bitmap".into());
        }
    }
    // BGRA to RGBA. shortcut: old icons without alpha come out opaque (their mask is ignored).
    let has_alpha = pixels.chunks(4).any(|p| p[3] != 0);
    for p in pixels.chunks_mut(4) {
        p.swap(0, 2);
        if !has_alpha {
            p[3] = 255;
        }
    }
    let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), S, S);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut w| w.write_image_data(&pixels)).map_err(|e| e.to_string())
}
