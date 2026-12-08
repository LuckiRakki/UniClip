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

- It starts in the tray with no window. The replay buffer runs from launch (for now it captures the primary monitor; game detection comes next).
- Alt+F10 or the tray's **Save clip** saves the last 30 s to `Videos\UniClip`.
- Clicking the tray icon opens the window. Closing the window destroys it and its WebView2 processes, so tray-only idle carries no browser engine (about 23 MB in total with the buffer running).
- Tray menu: Save clip, Pause buffer, Start with Windows, Open UniClip, Quit.
- Settings live in `%APPDATA%\app.uniclip.desktop\settings.json` (buffer mode, clip length, fps, bitrate, encoder, clips folder). Restart the app after editing; a Settings screen comes later.
