// SPDX-License-Identifier: GPL-3.0-only
//! User settings, stored as JSON in %APPDATA%\app.uniclip.desktop\settings.json.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "disk" or "ram".
    pub buffer_mode: String,
    pub clip_secs: u32,
    pub fps: u32,
    pub mbps: u32,
    /// Recorded height limit (720, 1080, 1440); 0 = the game's own resolution.
    pub max_height: u32,
    /// Desktop clipping records "main" (primary) or "mouse" (the monitor under the mouse).
    pub desktop_monitor: String,
    /// FFmpeg encoder name, or "auto" to try AMF, then NVENC.
    pub encoder: String,
    pub clips_dir: PathBuf,
    /// Warn when clips take more than this many GB; 0 means no limit. Clips are never deleted for it.
    pub storage_cap_gb: u32,
    /// Folders indexed where they are (Medal "Leave in place"), shown in the Library too.
    pub library_dirs: Vec<PathBuf>,
    /// Capture the main monitor when no game is running (off: the buffer waits for a game).
    pub desktop_clipping: bool,
    /// Game and system sound (everything the default speakers play), on its own track.
    pub system_audio: bool,
    /// Default microphone on its own track. Off by default: nobody expects their voice in a clip.
    pub mic: bool,
    /// Discord on its own track (and out of the system track) when it's running.
    pub discord_audio: bool,
    /// Volumes in percent, 0 to 200. They change live, without restarting the buffer.
    pub system_volume: u32,
    pub mic_volume: u32,
    pub discord_volume: u32,
    pub hotkeys: Hotkeys,
    /// Play a short chime when a clip is saved.
    pub save_sound: bool,
    /// Show "Clipping is on" over a game when its buffer starts.
    pub game_overlay: bool,
    /// "midnight", "galaxy" or "light".
    pub theme: String,
    /// Clip Carousel at the top of the Library, its auto-scroll, and whether it was last muted.
    pub carousel: bool,
    pub carousel_auto: bool,
    pub carousel_muted: bool,
    /// Paused with its pause button; stays paused across tabs and restarts.
    pub carousel_paused: bool,
    /// Orbit: drift and glow, pausing on battery, and whether the window opens to "orbit" or "library".
    pub orbit_animate: bool,
    pub orbit_pause_battery: bool,
    pub start_page: String,
    /// Setup was finished or skipped. Settings files from before the wizard count as done.
    #[serde(default = "done")]
    pub first_run_done: bool,
    /// User renames: detected game name (or its folder name) to the name the user picked.
    pub game_names: BTreeMap<String, String>,
    /// Games shown under Pinned Games in the sidebar, by folder name.
    pub pinned_games: Vec<String>,
    /// Programs (exe file names) that blank Desktop clipping while they're in front.
    pub privacy_apps: Vec<String>,
    /// Look-alike game pairs ("a|b", sorted) the user chose to keep separate.
    pub keep_separate: Vec<String>,
}

/// Global hotkeys in the global-shortcut plugin's format ("alt+F10", "ctrl+shift+KeyM"); "" is unbound.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub save_clip: String,
    pub open_app: String,
    pub pause: String,
    pub desktop_clipping: String,
    pub mute_mic: String,
    pub screenshot: String,
    /// Start or stop a full recording.
    pub record: String,
    /// Drop a marker on the buffer timeline.
    pub marker: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        // Defaults from the UX spec; pause and desktop clipping start unbound.
        Self { save_clip: "alt+F10".into(), open_app: "alt+KeyU".into(), pause: String::new(), desktop_clipping: String::new(), mute_mic: String::new(), screenshot: String::new(), record: "alt+F9".into(), marker: "alt+KeyM".into() }
    }
}

impl Hotkeys {
    pub const ACTIONS: [&'static str; 8] = ["save_clip", "screenshot", "record", "marker", "open_app", "pause", "desktop_clipping", "mute_mic"];

    pub fn get(&self, action: &str) -> Option<&String> {
        match action {
            "save_clip" => Some(&self.save_clip),
            "open_app" => Some(&self.open_app),
            "pause" => Some(&self.pause),
            "desktop_clipping" => Some(&self.desktop_clipping),
            "mute_mic" => Some(&self.mute_mic),
            "screenshot" => Some(&self.screenshot),
            "record" => Some(&self.record),
            "marker" => Some(&self.marker),
            _ => None,
        }
    }

    pub fn set(&mut self, action: &str, combo: String) -> Result<(), String> {
        let slot = match action {
            "save_clip" => &mut self.save_clip,
            "open_app" => &mut self.open_app,
            "pause" => &mut self.pause,
            "desktop_clipping" => &mut self.desktop_clipping,
            "mute_mic" => &mut self.mute_mic,
            "screenshot" => &mut self.screenshot,
            "record" => &mut self.record,
            "marker" => &mut self.marker,
            _ => return Err(format!("unknown action {action}")),
        };
        *slot = combo;
        Ok(())
    }
}

fn done() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            buffer_mode: "disk".into(),
            clip_secs: 30,
            // Light preset (Lucki's call): 1080p, 30 fps, 10 Mbps.
            fps: 30,
            mbps: 10,
            max_height: 1080,
            desktop_monitor: "main".into(),
            encoder: "auto".into(),
            clips_dir: PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Videos").join("UniClip"),
            storage_cap_gb: 0,
            library_dirs: Vec::new(),
            desktop_clipping: false,
            system_audio: true,
            mic: false,
            discord_audio: true,
            system_volume: 100,
            mic_volume: 100,
            discord_volume: 100,
            hotkeys: Hotkeys::default(),
            save_sound: true,
            game_overlay: true,
            theme: "midnight".into(),
            carousel: true,
            carousel_auto: true,
            // A new install's Carousel plays with sound on.
            carousel_muted: false,
            carousel_paused: false,
            orbit_animate: true,
            orbit_pause_battery: true,
            start_page: "orbit".into(),
            game_names: BTreeMap::new(),
            pinned_games: Vec::new(),
            // Common password managers; the list is the user's to change.
            privacy_apps: ["1Password.exe", "Bitwarden.exe", "KeePass.exe", "KeePassXC.exe", "Dashlane.exe", "NordPass.exe"].map(String::from).to_vec(),
            keep_separate: Vec::new(),
            first_run_done: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).unwrap())
    }

    /// Rejects values the engine can't use (the UI only offers valid ones; settings.json may not).
    pub fn validated(mut self) -> Result<Self, String> {
        if !["orbit", "library"].contains(&self.start_page.as_str()) {
            self.start_page = "orbit".into();
        }
        if !["midnight", "galaxy", "light"].contains(&self.theme.as_str()) {
            self.theme = "midnight".into();
        }
        if !["disk", "ram"].contains(&self.buffer_mode.as_str()) {
            return Err(format!("unknown buffer mode {}", self.buffer_mode));
        }
        self.clip_secs = self.clip_secs.clamp(10, 600);
        self.fps = self.fps.clamp(15, 120);
        self.mbps = self.mbps.clamp(2, 150);
        if ![0, 720, 1080, 1440].contains(&self.max_height) {
            self.max_height = 0;
        }
        self.system_volume = self.system_volume.min(200);
        self.mic_volume = self.mic_volume.min(200);
        self.discord_volume = self.discord_volume.min(200);
        if self.clips_dir.as_os_str().is_empty() {
            return Err("clips folder is empty".into());
        }
        Ok(self)
    }

    /// True if the running buffer has to restart to pick up `other`'s values.
    pub fn capture_differs(&self, other: &Settings) -> bool {
        (&self.buffer_mode, self.clip_secs, self.fps, self.mbps, self.max_height, &self.encoder, &self.clips_dir, self.system_audio, self.mic, self.discord_audio, &self.desktop_monitor)
            != (&other.buffer_mode, other.clip_secs, other.fps, other.mbps, other.max_height, &other.encoder, &other.clips_dir, other.system_audio, other.mic, other.discord_audio, &other.desktop_monitor)
    }

    pub fn encoders(&self) -> Vec<String> {
        if self.encoder == "auto" {
            // shortcut: no Quick Sync yet (needs QSV frames, not D3D11), add before Intel-only PCs are supported.
            ["h264_amf", "h264_nvenc"].map(String::from).to_vec()
        } else {
            vec![self.encoder.clone()]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn first_run_only_for_new_installs() {
        assert!(!Settings::default().first_run_done);
        let old: Settings = serde_json::from_str(r#"{"mic": true}"#).unwrap();
        assert!(old.first_run_done);
    }
}
