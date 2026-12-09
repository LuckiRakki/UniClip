# UniClip Roadmap

**UniClip: self-hosted, cross-platform clipping.** Capture, trim, store and share game clips with no ads, no feed and no social features.

_Drafted 8 Dec 2026. This is a living plan, so change it as decisions get made._

---

## 1. The short version

- **Build Windows first.** Linux and macOS come later. "Cross-platform" should mean "the code is structured so other platforms can be added", not "ship all three at once".
- **The desktop app works on its own.** The server is optional. Someone with no server can still clip, trim, compress and send to Discord. That keeps the core usable from early on and means you can ship something before the server exists.
- **The capture engine is the hard part.** Everything else (library UI, server, uploads, integrations) is ordinary app work. Start with a capture spike before building anything else.
- **Recommended stack:** Tauri 2 (Rust) desktop app with a TypeScript UI, a Rust capture engine built on Windows.Graphics.Capture and hardware encoders, and a Go server with SQLite, FFmpeg and the same TypeScript UI. Details in section 3.
- **UniClip is open source** (decided 8 Dec 2026). The remaining choice is which license; GPL-3.0 for the desktop app and AGPL-3.0 for the server is recommended (section 5).

---

## 1a. Performance goal: under 200 MB RAM in the background

**Goal: UniClip uses less than 200 MB of RAM in total while idle in the background with the replay buffer running.** That counts every UniClip process (app, capture engine, any helpers), as Task Manager shows it.

For comparison, Medal measured on Lucki's PC (8 Dec 2026) used about **707 MB** while idle and not clipping: 582 MB for the app (6 processes) plus 124 MB for its encoder. UniClip aims for less than a third of that.

**Rough budget**

| Part | Target |
|---|---|
| Capture engine (Rust: capture, encoder session, audio, buffer index) | under 80 MB |
| Tauri app core with the window closed (tray, hotkeys, settings, game detection) | under 30 MB |
| Replay buffer in RAM | under 30 MB (only a small write cache; the buffer itself is on disk, see below) |
| Headroom | about 60 MB |

**How the plan supports it**
- **Replay buffer on disk by default.** The capture engine writes encoded video in short segments (about 2 seconds each) to a temp folder and deletes the oldest as new ones arrive. A 2-minute buffer at 20 Mbps is about 300 MB, which on its own would break the goal if held in memory. On disk it costs a small amount of SSD writes and almost no RAM. Saving a clip just joins the last N segments, which is fast and needs no re-encode. An optional RAM mode is also built (see "Two buffer modes" below).
- **Tray-only mode that unloads the UI.** When the window is closed, UniClip destroys the Tauri window and its WebView2 processes completely, instead of just hiding them. Only the small Rust core stays running. Opening the library starts the UI again in about a second. WebView2 is where most of the memory in web-based desktop apps goes, so this is the biggest single win.
- **Hardware encoding on the GPU.** Frames stay in GPU memory from capture to encoder (D3D11 textures passed straight to NVENC/AMF/QSV), so the app never copies full frames into system RAM.
- **No helper processes while idle.** Heavy FFmpeg jobs (compressing, precise trims) run in a short-lived UniClip worker process that exits when done (section 3a). Thumbnails are generated when a clip is saved, not kept in memory.
- **Rust everywhere in the background.** No garbage collector and no bundled JavaScript runtime in the always-on part.
- **Library stays on disk.** Clip metadata lives in SQLite and loads only when the window is open.

**Reference numbers (use these everywhere, including the UX spec)**

| Quality preset | Default | Bitrate | Disk use per minute | 2-min buffer size (RAM mode estimate) |
|---|---|---|---|---|
| Light | 1080p30 | 10 Mbps | about 75 MB | about 165 MB |
| **Balanced (default)** | 1080p60 | **20 Mbps** | about 150 MB | about 330 MB |
| High | 1440p60 | 40 Mbps | about 300 MB | about 660 MB |

- Buffer size estimate = bitrate x length / 8 x 1.1 (10% for container and audio overhead).
- **Disk mode RAM:** under 200 MB total for all UniClip processes is the hard limit; about 120 MB is the expected typical figure. The write queue inside that is capped at 10 seconds of video (about 25 MB at Balanced, 50 MB at High).
- **Disk writes in disk mode:** about 9 GB per hour at Balanced.
- **RAM mode warning:** turns amber when the estimate is over 25% of free memory, or over 4 GB, whichever comes first.

**Two buffer modes**

Both modes are built and benchmarked against each other, starting in the Phase 0 capture test.

| | Disk mode (default) | RAM mode (optional) |
|---|---|---|
| Where the buffer lives | Short segment files in a temp folder | Encoded packets in an in-memory ring |
| RAM use | Small and fixed: under 30 MB for the write queue | Bitrate x buffer length, e.g. about 330 MB for 2 min at Balanced (20 Mbps), about 825 MB for 5 min |
| Disk writes | Constant, at the recording bitrate (about 9 GB per hour at 20 Mbps) | None until you save a clip |
| Best for | Most people, especially on an SSD | Slow HDDs, or anyone who wants no background disk writes |
| 200 MB goal | Must meet it | **Exempt**, because its memory is the buffer itself |

- **Disk mode write queue.** Segments pass through a small RAM queue (about 10 seconds of video, roughly 25 MB at 20 Mbps) before hitting the disk, so short drive stalls on an HDD don't drop anything. If the queue stays full, the app shows a warning ("Your drive can't keep up with the replay buffer") and suggests RAM mode, a faster drive or a lower bitrate. Capture never pauses to wait for the disk; if the queue overflows, the buffer gets a gap, and the warning says so.
- **RAM mode shows its cost.** Settings shows the estimated memory for the chosen length and quality before you turn it on, and the live amount while it runs. If the estimate is over 25% of free memory or over 4 GB, the app warns and suggests a shorter buffer or Light quality.
- Saving a clip works the same way in both modes, so the rest of the app doesn't care which one is on.

**How it's checked**
- A repeatable **memory benchmark**: start UniClip, close the window, let the replay buffer run for 30 minutes with a game open, and record total private working set across all UniClip processes every minute (a small PowerShell script in `tools/bench/`). Also record CPU %, GPU encoder %, disk write rate, and FPS change in-game.
- Run it in **both buffer modes**, on an SSD and on an HDD if one is available, and record how often the disk-mode write queue fills.
- Also run it with **Desktop clipping on** and no game open, since the buffer then runs all the time.
- From Phase 2, add an **"Orbit open"** check: memory with the Orbit view open and idle (reported separately, since the 200 MB goal covers tray-only), and confirm memory returns to the tray-only figure after the window closes.
- Run it at the end of every phase. A phase isn't done if idle memory goes over 200 MB.
- Track the results in a table in `docs/performance.md` so regressions show up.

---

## 1b. Performance goal: lighter than Medal on the GPU

**Goal: with the replay buffer running, average FPS and 1% low FPS stay within about 3% of playing with no capture at all, and UniClip does better than Medal on the same games.**

**Where the GPU cost comes from.** Hardware encoders (NVENC, AMF, Quick Sync) run on dedicated encoder chips, separate from the shader cores the game uses, so encoding itself is nearly free. The real cost is everything around it: copying frames, converting colors, scaling, and any preview or overlay. That's what UniClip keeps small.

**Techniques**
- **Zero-copy GPU path.** The captured frame stays a GPU texture from Windows.Graphics.Capture to the encoder. It's never copied to system memory and back.
- **One GPU pass for color conversion and scaling.** Converting from the screen's RGB format to the encoder's NV12 format and scaling (e.g. 1440p to 1080p) happen together in one pass using the D3D11 video processor, not several separate passes.
- **No preview or overlay while in game.** Nothing extra is drawn on the GPU while you play. The "clip saved" confirmation is a Windows notification by default, and any in-game overlay is opt-in.
- **Fast encoder preset.** Use the encoder's fast/low-latency presets (e.g. NVENC P1 to P3). The quality difference at clip bitrates is small and the cost is lower.
- **Capture FPS capped to the clip setting.** If clips are 60 fps, UniClip takes at most 60 frames per second even if the game runs at 240, using Windows' minimum capture interval where supported and dropping extra frames early otherwise.
- **Capture the game window, not the whole desktop,** at the game's own size, so no work is spent on unused pixels.
- **Buffer runs only while a game is open by default.** With the Desktop clipping toggle off (the default), the buffer pauses when no game is running, so the GPU and disk sit idle on the desktop.

**How it's checked**
- An **FPS benchmark** using PresentMon (Intel's open-source frame-time tool, which can be scripted): the same game scene, 3 runs each, recording average FPS, 1% lows and GPU usage under: **no capture, Medal, UniClip disk mode, UniClip RAM mode**. Add a desktop-mode run (Desktop clipping on, then a game launched) to check the switch to the game window costs nothing extra.
- Run it in Phase 0 on 2 or 3 games you actually play, including one fast shooter, and again at the end of every phase. Record the results next to the memory numbers in `docs/performance.md`.

---

## 2. The three parts

| Part | Role | Main jobs |
|---|---|---|
| **Desktop app** (primary) | Where clips are made | Replay buffer and hotkey clipping, local library, trim/edit, compress for Discord, upload to server, Discord Rich Presence |
| **Server + web UI** (secondary) | Your own cloud | Receives uploads, stores clips, browse/watch/download, light editing, share links, runs the Xbox (OpenXBL) import |
| **Integrations** | Connections out | Discord Rich Presence and one-click compression to fit upload limits; OpenXBL import of Xbox clips and screenshots |

---

## 3. Recommended tech stack

### Desktop app: Tauri 2 + TypeScript UI (React or Svelte)

- Tauri uses the OS's built-in WebView (WebView2 on Windows), so installers are a few MB and idle RAM is far lower than Electron. That matches "clean and lightweight".
- The backend is Rust, which suits the capture engine: it needs low-level Windows APIs and steady, low-overhead performance.
- The UI is plain web tech, so **the same components can be reused in the server's web UI**. That's the main reason to pick a web-based UI over something like Qt or WinUI.
- Tauri gives you the tray icon, global hotkeys, auto-update, and installers.
- Alternative: Electron if you'd rather write everything in TypeScript. It's heavier, and you'd still need a native capture module.

### Capture engine (Windows): Rust, running inside the Tauri backend or as a sidecar process

| Piece | Recommendation | Why |
|---|---|---|
| Video capture | **Windows.Graphics.Capture (WGC)**, with DXGI Desktop Duplication as a fallback for full-screen monitors | Supported Microsoft API. Captures a window or monitor **without injecting into the game**, so it's much less likely to upset anti-cheat than OBS-style hooking. The `windows-capture` Rust crate (MIT) is a good starting point. |
| Encoding | **Hardware encoders**: NVENC (NVIDIA), AMF (AMD), Quick Sync (Intel), through FFmpeg's libavcodec or Media Foundation | Software encoding while gaming costs frame rate. Hardware encode is close to free. |
| Replay buffer | **Disk mode (default):** write **encoded** video to disk in short segments (about 2 s each) through a small RAM write queue, deleting the oldest as new ones arrive. **RAM mode (optional):** keep encoded packets in an in-memory ring. On hotkey, either mode writes the last N seconds to an MP4 starting at a keyframe. | Disk mode keeps RAM under the 200 MB goal (section 1a); RAM mode suits HDDs. Raw frames would need GBs of RAM, and even encoded H.264 at 20 Mbps is about 150 MB per minute. |
| Audio | WASAPI loopback for system audio plus mic capture as **separate tracks**. Optional per-app audio with process loopback (Windows 10 2004+). | Separate tracks let you mute your mic or the game later in the editor. |
| Game detection | Watch foreground processes and match against a list of known game executables | Used for auto-naming clips, folders per game, and Rich Presence. |

**The fallback plan:** if WGC plus a custom encoder pipeline turns into a time sink, embed **libobs** (OBS's engine) headless. It already handles capture, replay buffers and every encoder. The cost is the GPL-2.0 license (section 5) and a harder build. Decide this after the capture spike in Phase 0.

**Later platforms:** Linux via PipeWire with xdg-desktop-portal plus VAAPI/NVENC; macOS via ScreenCaptureKit plus VideoToolbox. Keep capture behind one Rust trait or interface so these drop in.

### Editing and compression: FFmpeg

- **Trim:** offer a fast "lossless" cut (copy streams, snaps to keyframes) and a precise cut (re-encodes only the edges or the whole clip).
- **Thumbnails, preview sprites and waveforms:** FFmpeg.
- **Compressor:** see section 4, Phase 2.
- FFmpeg's libraries are linked into UniClip (section 3a), so behavior is the same on every machine and nothing needs installing.

### Server: Go + SQLite + FFmpeg, shipped as a Docker image

- **Go** builds to a single binary with no runtime, which is ideal for self-hosters. It is also strong at file streaming and background jobs.
- **SQLite** by default (zero setup), with Postgres optional later.
- **Storage:** local disk by default, behind an interface so S3-compatible storage (MinIO, Backblaze B2, etc.) can be added.
- **Uploads:** the **tus** resumable-upload protocol (`tusd` is a Go library), so big clips survive flaky connections.
- **Playback:** serve MP4 directly with HTTP range requests. Add HLS only if you need adaptive streaming later.
- **Background jobs:** thumbnails, transcodes, web-side trims and the OpenXBL sync, all in a simple job queue in the same process.
- **Web UI:** the same TypeScript components as the desktop app, built and embedded into the Go binary.
- **Deploy:** `docker compose up` behind a reverse proxy like Caddy for automatic HTTPS.
- Alternative: Node/TypeScript (Fastify or Hono) if you want one language everywhere except Rust. It's a fine choice, though a little harder for self-hosters to run than a single binary.

### Repo layout (one monorepo)

```
uniclip/
  apps/desktop/      Tauri app (Rust backend + UI)
  apps/server/       Go server
  crates/capture/    Rust capture engine
  packages/ui/       Shared TypeScript UI components
  packages/api/      Shared API types (OpenAPI spec -> generated TS + Go)
  docs/
```

Define the desktop-to-server API as an **OpenAPI spec** early and generate clients from it, so the desktop app, web UI and server never drift.

---

## 3a. Modules: everything inside the app

**Decision (8 Dec 2026): UniClip ships as one self-contained app, with no external players or tools for the user to install.** Unlike Rakki Music Player's separate MPV module, every library is compiled into UniClip or ships inside its installer.

### Desktop app

| Job | Module | How it's included | License |
|---|---|---|---|
| App shell, tray, window | Tauri 2 | Compiled in | MIT / Apache-2.0 |
| Global hotkeys, autostart, single instance, notifications, auto-update | Official Tauri plugins | Compiled in | MIT / Apache-2.0 |
| UI rendering and **video playback** | WebView2 (Edge engine) | Part of Windows 11. Bundled in the installer for Windows 10 (Tauri's embedded bootstrapper or offline installer option). | Microsoft runtime, free to redistribute |
| Screen capture, D3D11, audio (WASAPI) | `windows` crate (Microsoft's Rust bindings) and `windows-capture` | Compiled in | MIT / Apache-2.0 |
| Encoding, muxing, trim, compressor, thumbnails, waveforms | **FFmpeg libraries** (libavcodec, libavformat, libavfilter, libswscale, libswresample) through Rust bindings such as `ffmpeg-next` or `rsmpeg` | **Linked into UniClip**, not a separate `ffmpeg.exe`. A minimal custom build with only what UniClip uses keeps it to roughly 10 to 20 MB. | LGPL or GPL depending on build; fine with UniClip's open-source license |
| Hardware encoders | NVENC, AMF, Quick Sync, reached through FFmpeg | Use the drivers already on the PC; the headers are compiled into FFmpeg | MIT-style headers |
| Library database | SQLite through `rusqlite` with its "bundled" option | SQLite compiled in | Public domain |
| Discord Rich Presence | Small Rust IPC client (e.g. `discord-rich-presence` crate, or about 200 lines in-house) | Compiled in | MIT |
| Server uploads | `reqwest` HTTP client plus a small in-house tus upload client (the protocol is simple) | Compiled in | MIT / Apache-2.0 |

**Video playback without MPV.** WebView2 plays H.264 and AAC MP4 files natively with the normal `<video>` element, which covers everything UniClip records. Frame-accurate scrubbing in the trim editor uses thumbnail strips made at save time, plus WebCodecs (built into WebView2) for exact-frame previews. HEVC playback needs a Windows codec add-on on many PCs, which is one more reason to record in H.264 by default. AV1 plays natively.

**Keeping FFmpeg off the main process.** Since FFmpeg is linked in, heavy jobs (compressing, precise trims) run in a short-lived **UniClip worker process**, which is the same UniClip executable started in a worker mode and closed when the job is done. Memory from a big job goes back to Windows straight away and can't push the background app over 200 MB. The always-on capture engine uses only the encoder and muxer parts.

### Server
- Go standard library for HTTP, `tusd` for resumable uploads, and `modernc.org/sqlite` (pure Go, no C toolchain needed).
- OpenXBL: plain HTTPS and JSON calls from Go. No SDK is needed.
- FFmpeg ships **inside the Docker image** as a binary called by the server. Self-hosters still install nothing separately. Linking FFmpeg into Go is possible but makes builds much harder for little gain on a server.

### Web UI
- The same TypeScript components as the desktop app. Playback uses the browser's `<video>` element, with no extra player library.

---

## 4. Phased roadmap

Rough sizes assume one developer working part-time. Treat them as relative effort, not deadlines.

### Phase 0: Foundations and capture spike (1 to 2 weeks)
- Make the early decisions in section 6.
- Set up the monorepo, CI (GitHub Actions on Windows), and code signing plan.
- **Spike:** a bare Rust program that captures a game window with WGC, encodes with NVENC/AMF/QSV, and saves the last 30 seconds on a hotkey.
- Build **both buffer modes** in the spike (disk segments with a write queue, and RAM ring) behind one switch, and benchmark them against each other.
- Run the FPS benchmark (section 1b) on 2 or 3 real games, including one with kernel anti-cheat: no capture vs Medal vs UniClip disk mode vs UniClip RAM mode.
- Write the memory benchmark script (section 1a) and run it against the spike.
- **Milestone:** a working clip file from a real game, with numbers on performance and memory cost. The spike should idle well under 80 MB. Decide WGC vs libobs here.

### Phase 1: Desktop capture MVP (4 to 6 weeks)
- Tauri shell: tray icon, settings, global hotkey, start with Windows.
- Tray-only mode that fully unloads the window and WebView2 when closed.
- Tray menu: Save clip, Screenshot, Pause buffer, Desktop clipping on/off, Open UniClip, Quit.
- **Desktop clipping toggle** (off by default; details in FEATURES.md):
  - When it's on and no game is detected, the buffer captures the monitor. When a game starts it switches to the game window, and switches back when the game closes. Save clip works the same either way.
  - When it's off, the buffer pauses when no game is running.
  - Monitor picker (main monitor by default, or the one the mouse is on).
  - Desktop clips are named `Desktop - date time.mp4` (or the focused app's name when known) and get a "Desktop" filter chip.
  - Show a short privacy note when it's turned on, and the disk-write cost next to the toggle (about 9 GB per hour at Balanced in disk mode).
  - Optional privacy list of apps that pause capture while focused (e.g. password managers, banking). Planned for Phase 1, and can slip to Phase 2 without blocking v0.1.
  - Reuses the monitor-capture fallback from Phase 0, so it's mostly settings and switching logic.
- First-run wizard: detect GPU and pick the encoder, choose clips folder, buffer mode and quality preset, confirm hotkeys, and optionally import Medal clips. (A "connect your server" step is added in Phase 3.)
- Replay buffer with configurable length, resolution, FPS, bitrate and encoder.
- Buffer mode setting: Disk (default) or RAM, with the memory estimate, live usage, and the "drive can't keep up" warning.
- Audio: system + mic on separate tracks.
- **Volume per audio source** in Settings (game, Discord, system, mic), 0 to 200%, applied before encoding so it is baked into every track. Fixes a quiet mic without changing Windows settings.
- **Audio source toggles** (details in FEATURES.md): switch each source on or off (game, system sound, Discord, mic), and choose one combined track, separate tracks, or both (mixed track first, then each source).
- Optional per-app audio capture so voice chat (e.g. Discord) gets its own track, separate from game sound. Useful on its own for muting friends in the editor, and the groundwork for the voice recognition idea below.
- Hotkeys beyond Save clip: Screenshot (PNG of the game window, saved to the same library), Mute mic, Open UniClip.
- Storage: clips folder choice, size cap, and a "disk nearly full" warning.
- **Import from Medal** (for people switching over; details in FEATURES.md):
  - Auto-detect the default `Videos\Medal` folder, with a folder picker as fallback (Medal lets users move it).
  - Choose **Copy** (default), **Move**, or **Leave in place** (index the files where they are, no extra disk).
  - Game from the per-game folder name, date from the file's timestamp or name, duration and resolution read from the file. Imported clips get a "Medal" source tag and Library filter.
  - Skip duplicates (file size plus a quick hash), so running it twice imports nothing new.
  - Runs in the background worker process with a progress bar, so a big library doesn't push RAM up.
  - Optional first-run wizard step when a Medal folder is found, plus a button in Library / Settings.
  - Out of scope: clips that exist only on Medal's cloud. UniClip doesn't use Medal's private API; the importer tells people to download those from Medal first. Say "Import from Medal" in plain text, with no Medal logo.
- Game detection and auto-naming (`Game - 2026-12-08 15-30-12.mp4`).
- **Game folders** (details in FEATURES.md): clips and screenshots save to `Clips\<Game>\`, desktop clips to `Clips\Desktop`, unknown apps to `Clips\Other`. Names are cleaned up for Windows. Unknown games can be named in one click from the clip ("This is <Game>"), which moves it.
- **Game name fixer** (details in FEATURES.md): proper titles instead of exe or folder names ("GarrysMod" becomes "Garry's Mod"). Looked up locally from Steam, Epic and Xbox install data and a built-in list, with a manual rename as the fallback.
- **Game icons, all local:** taken from the game's .exe when it's detected, or from Steam's locally cached library art, and cached as small PNGs. Custom image override. No online lookups by default.
- Local library: grid view, thumbnails, play, delete, open folder.
- Game filter and sort in the Library showing icon, name and clip count, and a game icon next to the game name on each clip card.
- Clip-saved notification and sound.
- **"Clipping is on" overlay** when a game starts (Lucki's call: a true in-game overlay, not a Windows notification): a small banner such as "Clipping Fortnite · Alt+F10 saves" for about 3 seconds, then gone. Switch in Settings (on by default), with the Windows notification as the alternative. Built as a transparent, click-through, always-on-top window, with no injection into the game, so it is anti-cheat safe and costs nothing once it closes. It shows over borderless and windowed games; exclusive fullscreen falls back to the notification. This is the one allowed exception to the no-overlay rule in section 1b, because it only shows briefly at game start.
- Look and feel: Midnight theme as the default, the animated UniClip logo on launch and when a clip is saved, and the hollow-planet loading spinner.
- **UI rules for every phase:** animations live only in the open window, so tray-only idle RAM is unchanged when the window is closed. Nothing draws over a running game (see section 1b).
- **Milestone (v0.1):** you can use UniClip daily instead of another clipper, without a server. **Memory benchmark passes: under 200 MB idle with the replay buffer running.**

### Phase 2: Editor and Discord compressor (3 to 4 weeks)
- Trim with timeline scrubbing, lossless and precise modes.
- Audio track mute/volume per track, crop, and simple speed change.
- Rename, favorites, tags, search, and collections (folders of clips you pick).
- **Games view:** a grid or list of games with icons and clip counts, most recent first. Clicking a game shows only its clips. Optionally pin favorite games to the sidebar.
- **Game tidy-up:** rename a game or merge two (e.g. "VALORANT" and "Valorant"), and change a clip's game. These move the files on disk.
- Multi-select bulk actions in the library: delete, favorite, tag, add to collection, compress.
- Markers: a hotkey drops a marker on the buffer timeline; saved clips keep them, and the trim panel has an "Around marker" preset.
- Full recording: start/stop hotkey for long recordings, using the same encoder path as the replay buffer, written straight to disk.
- Medal import, part 2 (best effort, read-only): bring over titles and favorites from Medal's local library database if its undocumented format can be read cleanly. If not, skip it.
- Clip-saved toast with the ring-arrow animation and Open and Compress buttons. It must not draw over a running game: while a fullscreen or focused game is running, use a Windows notification instead, and show the animated toast only when no game is in front.
- Theme picker: Midnight (default), Galaxy, Light.
- **Custom tray menu** (Tray menu board): replaces the plain Windows tray menu with UniClip's own dark popup. A header with the icon and buffer status ("Buffer running · games only"), Save clip and Screenshot with their hotkeys, Pause buffer and Desktop clipping as switches, then Open UniClip and Quit. It follows the theme. It must stay light: drawn natively or in a small window that is created only while the menu is open, so tray-only idle RAM stays under the 200 MB goal.
- Scrubbing hover previews on clip cards and the timeline, using a sprite strip of small frames made when the clip is saved.
- Game-tinted viewer backgrounds, using a tint color picked from the clip and stored when it's saved.
- Weekly stats strip in the library (clips saved, time captured, top game).
- **Clip Carousel** at the top of the Library (details in FEATURES.md):
  - This week / This month toggle, showing 5 to 10 featured clips. Picked from favorites first, then clips with markers, then the most-watched and most-shared, with pin and hide controls. Falls back to the newest clips.
  - Each clip plays its highlight (a few seconds around a marker, else the saved trim, else the middle of the clip), then slides to the next and loops. Arrows, dots, hover to pause, click to open.
  - Muted by default, then remembers whether you last had it muted or not.
  - Auto-scroll switch on the carousel, an off switch in Settings > Appearance, and respects Windows "reduce motion".
  - Performance: one video plays at a time, the next is preloaded just before it's needed, and it stops when the window is hidden or unfocused or a game is in front.
  - New dependency: the library database records view and share counts per clip (added with the Phase 2 library work).
- **Orbit view** (details in FEATURES.md; inspired by panospace's orbit-gallery, but UniClip builds its own):
  - A new "Orbit" tab above Library, and the start screen by default: a WebGL constellation of clips you can orbit, zoom, and fly to.
  - Hovering a clip expands it and plays it, muted, using the hover-preview sprites. Only one clip plays at a time.
  - Shapes you can switch between: Galaxy, Ring, **Constellations** (one cluster per game, labeled with game icons), Sphere and Helix. Library filters and search apply here too.
  - Settings > Appearance: turn it off (Library becomes the start screen) or use a lighter mode with fewer clips and no glow or drift. Respects Windows "reduce motion", and suggests turning it off if a weak GPU is detected.
  - Never renders while a game is focused, while minimized or unfocused, on battery power, or in tray-only mode, so it costs nothing in game and doesn't touch idle RAM. Thumbnails are packed into texture atlases and drawn with GPU instancing so large libraries stay smooth; frame rate capped to the display's refresh rate.
- **One-click compressor:** presets for Discord free (under 20 MB in practice, more below), Nitro Basic (50 MB) and Nitro (500 MB), plus a custom size.
  - Target bitrate = (target size in bits / duration) minus audio bitrate, with about a 5% safety margin.
  - Use two-pass encoding, or hardware encode with constrained bitrate for speed.
  - If the bitrate gets too low for the resolution, drop to 720p and/or 30 fps automatically.
  - Output H.264 + AAC in MP4, which plays inline in Discord everywhere.
  - Result is copied to the clipboard as a file and/or the folder opens, ready to drag into Discord.
- **Milestone (v0.2):** clip, trim and send to Discord in a few clicks. Memory benchmark still under 200 MB once the editor is closed. Also benchmark the Orbit view while open (GPU %, RAM, frame rate with 1,000+ clips) in normal and light mode, and confirm it drops to zero GPU use when a game is focused.

### Phase 3: Self-hosted server MVP (5 to 7 weeks)
- Go server, SQLite, local storage, Docker image, setup docs.
- Accounts: a single admin user first, with optional extra users later.
- Desktop pairing: log in once, desktop gets a revocable API token.
- Resumable uploads (tus), auto-upload toggle, upload queue in the desktop app.
- Pause uploads while a game is running (on by default), so uploads don't compete with the game for bandwidth.
- Local cleanup rule: optionally delete local copies after a set time, but only clips already confirmed on the server.
- First-run wizard gains a "connect your server" step.
- The logo's uploading animation shows upload progress in the window.
- Collections, tags and favorites sync to the server.
- The server uses the same game names and icons (icons uploaded with the clip), so the web library groups clips by game the same way.
- Web UI: library, player, download original, download compressed.
- Server-side thumbnails and metadata extraction.
- **Milestone (v0.3):** clips from your PC show up on your server and can be watched from any browser. Background uploading must not push the desktop app over 200 MB (stream files from disk, never load them whole).

### Phase 4: Integrations (3 to 4 weeks)
- **Discord Rich Presence** in the desktop app ("Clipping in <game>", clip counts, etc.).
- Optional: "Sign in with Discord" (identify scope only) to show your own Discord name and avatar in UniClip. Groundwork for the voice recognition idea.
- **OpenXBL import** running on the server as a scheduled job:
  - Store the user's OpenXBL API key on the server.
  - Poll for new clips and screenshots, download them **promptly** (Xbox media links are time-limited), and file them in the same library with an "Xbox" source tag, under the game name OpenXBL gives so they group with PC clips of the same game.
  - Track what's been imported so it never re-downloads.
- **Milestone (v0.4):** Xbox captures and PC clips live in one library. Memory benchmark rerun with Rich Presence on.

### Phase 5: Web editing, sharing and polish (ongoing)
- Trim and compress from the web UI (server-side FFmpeg jobs).
- Orbit view polish and more shapes, plus an optional version in the web UI (off by default on phones).
- Share links: unlisted, expiring, optional password, with Open Graph tags so links embed nicely in Discord.
- Storage dashboard and retention rules (e.g. auto-delete un-favorited clips after 30 days).
- Two-way sync, so clips deleted or renamed on one side update on the other.
- Auto-update, crash reporting (opt-in, self-hosted friendly), installer polish.
- **Milestone (v1.0).**

### Phase 6: Other platforms
- Linux desktop (PipeWire), then macOS (ScreenCaptureKit).
- The server and web UI already run everywhere through Docker.

### Ideas (not scheduled, after v1.0)

**Voice recognition ("who's talking").** After a clip is saved, UniClip finds the different voices in it. You name each voice once and give it a picture, and from then on that person's face shows on the timeline and in the player whenever they talk. Full details in FEATURES.md.
- Runs locally and on demand in the short-lived worker process: voice activity detection, then speaker embeddings, using a small model through ONNX Runtime (compiled in, in line with section 3a). It never runs while idle or in game, so the 200 MB and FPS goals hold.
- Your mic track is labeled as you automatically. Other voices come from the voice chat track, which is why per-app audio capture is a Phase 1 prep item.
- **Also on the server.** People, their pictures and voiceprints can be stored on the server too, so the web library shows faces as well. Matching can run as a server job instead of on the PC.
- Voiceprints are biometric data: opt-in and off by default, synced to the server only when switched on for that person, encrypted at rest, and deleted everywhere (PC and server) when a person is removed. The setup screen notes that identifying other people's voices can need their consent in some places.
- **Link Discord to pick people.** Discord doesn't let apps read your friends list or voice calls through the normal sign-in or local RPC, so the route is a **UniClip bot that you run yourself**:
  - The self-hoster creates a Discord bot in the Developer Portal, pastes its token into the server, and adds the bot to their own Discord servers. The bot needs the Server Members intent (turned on in the portal) and voice-state events.
  - The server then lists members and their avatars from those Discord servers, so you pick a person's profile instead of uploading a picture.
  - It also suggests who was in your voice channel at the time of the clip, from voice-state events. The bot never joins calls or hears audio.
  - Uploading a picture by hand stays as the fallback, for people not in any shared server.
- **Sign in with Discord** (the basic identify scope) labels you, the user, with your own Discord name and avatar. This part is small and could ship earlier, alongside Rich Presence in Phase 4.
- Expect lower accuracy with overlapping speech, loud game audio or poor mics. Unknown voices show as "Speaker 1, 2…" until named.

---

## 5. Things to know now

### Discord upload limits (checked Dec 2026)
- **Free: 20 MB** per file (raised from 10 MB on 13 Aug 2026). **Nitro Basic: 50 MB. Nitro: 500 MB.**
- Discord has changed this limit several times, so put the presets in config rather than code.
- Aim a little under the limit (around 19 MB for free) since MP4 container overhead varies.
- Rough quality guide at 19 MB: 30 s clip is about 5 Mbps (good 1080p), 60 s about 2.5 Mbps (720p is better), 2 min about 1.2 Mbps (720p30 or lower).
- Share links from your server (Phase 5) avoid the limit entirely for longer clips.

### Discord Rich Presence
- You need to create an application in the Discord Developer Portal to get an app ID.
- The classic local RPC/IPC method still works for basic presence and has good Rust crates. Discord's newer Social SDK replaced the old Game SDK. Check which one fits when you reach Phase 4, since Discord changes these.
- Rich Presence only shows when the Discord desktop client is running on the same PC.

### OpenXBL
- OpenXBL (xbl.io) is a **third-party, unofficial** API in front of Xbox Live, not a Microsoft product. It can change or break if Microsoft changes things.
- **Free tier: 150 requests per hour.** Paid tiers raise this. For one person's imports, polling every 15 to 30 minutes is plenty.
- It does support game clips and screenshots with metadata.
- Each user brings their own OpenXBL key. Don't ship a shared key in the app.
- Xbox media download links expire, so download right away rather than storing links.

### Licensing (the big one)
- **FFmpeg** is LGPL by default, but becomes **GPL** if built with GPL parts like libx264 or libx265. Builds with `--enable-nonfree` (e.g. fdk-aac) **can't be redistributed at all**.
  - UniClip links FFmpeg's libraries directly into the app (section 3a). Because UniClip is open source under a GPL-compatible license, either an LGPL or a GPL FFmpeg build can be linked in, statically or as DLLs.
  - Recommended: a minimal build using **hardware encoders** (NVENC, AMF, QSV) plus FFmpeg's built-in AAC. No x264 needed, which keeps the build small. Never enable `--enable-nonfree`.
  - Include FFmpeg's license text and say where its source can be found.
- **libobs** (if you use the fallback) is **GPL-2.0**, which would make the whole desktop app GPL.
- **Your own license (decided: open source).** Which open-source license still needs choosing:
  - **Recommended: GPL-3.0 for the desktop app and AGPL-3.0 for the server.** GPL lets you bundle GPL FFmpeg builds (with x264/x265) and use libobs if the capture fallback is needed. AGPL means anyone who runs a modified UniClip server for other people must share their changes too.
  - **Permissive (MIT or Apache-2.0)** is also possible, but then stay with the LGPL FFmpeg build and don't use libobs, because GPL parts would force the whole app to GPL anyway.
  - Note: libobs is GPL-2.0-or-later, which is compatible with GPL-3.0.
  - Practical setup: a `LICENSE` file in the repo root (or one per app if they differ), a `THIRD_PARTY_NOTICES` file listing FFmpeg and other dependencies with their licenses, and SPDX headers in source files. Before the first public release, check every dependency's license (for Rust, `cargo-deny` does this automatically).
  - If you might ever accept outside contributions and want to relicense later, decide whether to use a DCO sign-off or a CLA. A DCO is simpler and common for solo projects.
- **Codec patents:** H.264 and HEVC are patent-encumbered. For a free, personal project this is low practical risk, and GPU hardware encoders are the common route. AV1 is royalty-free and worth offering as an option for storage on the server; keep H.264 for Discord.
- **Trademarks:** don't use Medal, Xbox, or Discord names or logos in UniClip's branding. Saying "works with Discord" and "imports from Xbox via OpenXBL" is fine.

### Capture and anti-cheat
- OBS-style **game capture hooks inject a DLL into the game**. Some kernel anti-cheat games (Vanguard, some EAC/BattlEye titles) block or flag this. WGC doesn't inject, which is why it's the recommendation.
- WGC can show a yellow border on some Windows versions; it can be turned off on Windows 11 and recent Windows 10.
- Some protected or exclusive-fullscreen games still give black frames. Monitor capture is the usual fallback.
- Test with the games you actually play during Phase 0.

### Storage and performance math
- 1080p60 at 20 Mbps is about 150 MB per minute. A 2-minute replay buffer is about 300 MB, which is why it lives on disk rather than in RAM (section 1a).
- 100 two-minute clips at that bitrate is about 30 GB. Plan retention rules and a storage dashboard.
- Targets: under 200 MB RAM total while idle in the background with the buffer running (section 1a), and average FPS and 1% lows within about 3% of no capture, beating Medal (section 1b).

### Security for the server
- It will likely be exposed to the internet, so: HTTPS only (Caddy makes this easy), hashed passwords (argon2), revocable API tokens for desktops, rate limits on login, and signed, expiring share links.
- Never pass user input straight into FFmpeg command lines. Validate and use argument lists.
- Encrypt stored secrets like the OpenXBL key at rest.

### Code signing and distribution
- Unsigned Windows installers trigger SmartScreen warnings. A code-signing certificate costs money; Azure Trusted Signing is a cheaper option. Not needed for personal use, but plan for it before sharing publicly.

---

## 6. Decisions to make early

| # | Decision | My recommendation |
|---|---|---|
| 1 | Open source or closed? Which license? | **Decided: open source** (8 Dec 2026). License still to pick; recommended GPL-3.0 for the desktop app and AGPL-3.0 for the server. |
| 2 | Platforms for v1 | Windows only, with capture behind an interface for later. |
| 3 | Capture approach | WGC + hardware encode, with libobs as fallback after the spike. |
| 4 | Desktop framework | Tauri 2 (Rust) + React or Svelte. |
| 5 | Server language | Go (single binary). Node/TS if you'd rather. |
| 6 | Default recording format | H.264 MP4 (or MKV while recording, remuxed to MP4) with separate audio tracks. |
| 7 | Is the server required? | No. Desktop works fully offline; server is an add-on. |
| 8 | Single user or multi-user server | Single user first, schema ready for multiple. |
| 9 | Clip metadata model | Decide now: id, game, source (PC/Xbox), created time, duration, tracks, tags, favorite, original vs edited versions. Editing should be **non-destructive** (keep the original, store edits as a recipe or a new version). |
| 10 | Sync direction | Desktop to server upload first; two-way sync later. |
| 11 | External tools or all in-house? | **Decided: all in-house** (8 Dec 2026). FFmpeg linked in, WebView2 playback (no MPV), Discord RPC and OpenXBL compiled in. See section 3a. |

---

## 7. Next steps

1. Pick the license (decision 1) and answers for decisions 2 to 5.
2. Run the Phase 0 capture spike.
3. Write a one-page clip metadata schema and the first OpenAPI spec draft.
4. Start Phase 1.

---

### Sources
- Discord free upload raised to 20 MB: [Dexerto](https://www.dexerto.com/entertainment/discord-raises-free-upload-limit-to-20mb-after-lowering-it-two-years-ago-3398251/), [Neowin](https://neowin.net/news/discord-raises-file-size-upload-limit-for-its-non-subscribers/)
- Discord attachments FAQ: [support.discord.com](https://support.discord.com/hc/da/articles/25444343291031-Vedh%C3%A6ftede-filer-FAQ)
- OpenXBL features and free tier: [xbl.io](https://xbl.io/)
- OBS game capture and anti-cheat: [OBS Knowledge Base](https://obsproject.com/kb/game-capture-source)
