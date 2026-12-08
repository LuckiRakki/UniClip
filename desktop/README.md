# desktop

The UniClip desktop app. One Cargo workspace:

| Folder | What it is |
|---|---|
| `engine/` | Capture engine library: Windows.Graphics.Capture, GPU encode through linked-in FFmpeg (AMF / NVENC), Disk or RAM replay buffer, MP4 on save. |
| `app/` | Tauri 2 app: Svelte UI in `app/src`, Rust shell in `app/src-tauri` (tray, Alt+F10, settings, the engine running in-process). |
| `capture-spike/` | Command-line front end for the engine, kept for benchmarks (`docs/performance.md`). |

## Build

Needs Rust (MSVC), Node.js, the Visual Studio Build Tools, and the dev tools folder (FFmpeg, libclang, PresentMon) described in [capture-spike/README.md](capture-spike/README.md). `tools\dev-tools.ps1` sets everything up, and `-Remove` deletes it.

```powershell
. .\tools\dev-tools.ps1        # from the repo root
cd desktop\app
npm install
npx tauri build --no-bundle    # -> %USERPROFILE%\uniclip-dev-tools\target\release\uniclip.exe
npx tauri dev                  # or: run with live UI reload
```

Use `npx tauri build`, not plain `cargo build`: only the Tauri CLI switches the app to its bundled UI. The FFmpeg DLLs must be on `PATH` (the script does that) or next to the exe.

## How the app runs

- It starts in the tray with no window. Every 2 s it checks the foreground window. When a game is in front, the replay buffer captures that game's window until the game quits. Alt-tabbing away keeps it. Games are recognised from a built-in list of executables and from install folders (`steamapps\common\<Game>`, `Epic Games\<Game>`, `XboxGames\<Game>` and similar).
- With no game running the buffer is off, unless **Desktop clipping** is on in the tray menu. Then it captures the main monitor and switches to a game when one starts.
- The Save clip hotkey (Alt+F10 by default) or the tray's **Save clip** saves the last 30 s to `Videos\UniClip\<Game>\<Game> - date time.mp4` (desktop clips go to `Videos\UniClip\Desktop`), and a Windows notification says it's saved. Switching between desktop and a game starts a fresh buffer.
- Clicking the tray icon opens the window. Closing the window destroys it and its WebView2 processes, so tray-only idle carries no browser engine (about 23 MB in total with the buffer running).
- Clips have separate audio tracks: track 1 is game and system sound (what the default speakers play), track 2 is the default mic. Mic is off by default (turn it on in Settings). Editors like DaVinci Resolve or Premiere show each track on its own; most players only play track 1.
- Hotkeys (rebind them on the **Hotkeys** screen): Save clip Alt+F10, Open UniClip Alt+U, and optional Pause buffer and Desktop clipping toggles. Any key works, alone or with modifiers (bare numpad keys included). A combo another app already owns is refused and flagged.
- Tray menu: Save clip, Pause buffer, Desktop clipping, Start with Windows, Open UniClip, Quit.
- The window has a **Library** (every clip in the clips folder and its game subfolders, with thumbnails, search, a game filter and sort; click a clip to open it in your video player) and a **Settings** screen. Settings save as you change them and restart the buffer when needed.
- Thumbnails are made in the background with FFmpeg (one frame about 1 s in) and cached in `%LOCALAPPDATA%\app.uniclip.desktop\thumbs`.
- Settings live in `%APPDATA%\app.uniclip.desktop\settings.json` (buffer mode, clip length, fps, bitrate, encoder, clips folder, desktop clipping, system_audio, mic).
