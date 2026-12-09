# UniClip feature list

_Started 8 Dec 2026 from ROADMAP.md and design/UniClip-UX-spec.md. This file is the running list of what UniClip does and what Lucki wants added. ROADMAP.md (phases, stack) and design/ (UI) are kept separately; changes they need are listed at the bottom._

**Phase key:** P0 capture spike · P1 desktop MVP (v0.1) · P2 editor and Discord (v0.2) · P3 server (v0.3) · P4 integrations (v0.4) · P5 web editing, sharing, polish (v1.0) · P6 Linux and macOS · _(spec)_ = detail that comes from the UX spec.

## Ground rules (apply to every phase)
- Under 200 MB RAM total while idle in the background with the replay buffer on (disk mode). Checked by a memory benchmark at the end of every phase.
- Average FPS and 1% lows within about 3% of no capture, and better than Medal. Checked with PresentMon from P0.
- Everything in-house: FFmpeg linked in, WebView2 playback, Discord and OpenXBL compiled in. Nothing extra to install.
- Open source. No ads, no feed, no social features. Desktop works fully without a server.
- Windows first (P0 to P5), Linux and macOS in P6.

## 1. Capture and replay buffer
| Feature | Phase |
|---|---|
| Window capture with Windows.Graphics.Capture (no injection, anti-cheat friendly), monitor capture fallback | P0 |
| Hardware encoding (NVENC, AMF, Quick Sync), zero-copy GPU path, capture FPS capped to clip FPS | P0 |
| Replay buffer, Disk mode (default): 2 s segments on disk, small RAM write queue, "drive can't keep up" warning | P0 build, P1 setting |
| Replay buffer, RAM mode (optional): in-memory ring, memory estimate and live usage shown, warning if too big | P0 build, P1 setting |
| Buffer length, resolution, FPS, bitrate, encoder settings; Light (1080p30, 10 Mbps, the default) / Balanced (1080p60, 20 Mbps) / High (1440p60, 40 Mbps) presets | P1 |
| Audio: game and mic on separate tracks (per-app audio optional) | P1 |
| Game detection and auto-naming (`Game - date time.mp4`), saved into a folder per game (see Lucki's additions) | P1 |
| Clip-saved notification and sound (no in-game overlay by default) | P1 |
| When no game is running: capture the desktop or pause the buffer (Desktop clipping toggle, see Lucki's additions) | P1 |
| Screenshot hotkey (Alt+F11) | P1 |
| Start/stop full recording hotkey (Alt+F9) | P2 |
| Marker hotkey (Alt+M), markers shown on the timeline | P2 |
| Mute mic hotkey (Alt+N) | P1 |

## 2. Desktop app shell
| Feature | Phase |
|---|---|
| Tray icon, global hotkeys, start with Windows, settings | P1 |
| Tray-only mode that fully unloads the window and WebView2 | P1 |
| Hotkey rebinding with inline conflict warnings | P1 (spec) |
| Tray menu: Save clip, Screenshot, Pause buffer, Open, Quit | P1 |
| First-run wizard: GPU and encoder, clips folder, buffer mode, quality, hotkeys | P1 |
| First-run wizard: connect your server step | P3 |
| Clip-saved popup (toast with Open / Compress, quick trim) | P2 |
| Auto-update, opt-in crash reporting, installer polish | P5 |

## 3. Library
| Feature | Phase |
|---|---|
| Grid view with thumbnails, play, delete, open folder | P1 |
| Rename, favorites, tags, search (Ctrl K) | P2 |
| Filter chips (All, Clips, Screenshots, Not on server, From Xbox, From Medal), game filter, sort | P2 (spec), Xbox chip P4 |
| Multi-select with bulk actions: compress, upload, add to collection, delete | P2 |
| Collections (user folders) | P2 |
| Collections synced to the server | P3 |
| Hover preview that scrubs through the clip (see Lucki's additions) | P2 (suggested) |
| Local storage folder, size cap and warning | P1 |
| Local cleanup rule (only deletes clips already on the server) | P3 |

## 4. Editor and trim
| Feature | Phase |
|---|---|
| Trim with timeline scrubbing: fast lossless cut and precise cut | P2 |
| Trim presets: Last 15 s, Last 30 s, Around marker, Whole clip; I/O keys, nudge buttons | P2 |
| Per-track mute and volume, crop, simple speed change | P2 |
| Non-destructive editing: save trim as a new clip by default, overwrite optional | P2 |
| Export file, show in folder | P2 |

## 5. Discord
| Feature | Phase |
|---|---|
| One-click compressor: Free 20 MB, Nitro Basic 50 MB, Nitro 500 MB, custom size; presets editable | P2 |
| Auto drop to 720p and/or 30 fps when the bitrate gets too low; H.264 + AAC MP4 | P2 |
| Result copied to the clipboard as a file, ready to paste into Discord | P2 |
| Drop zone: compress any video, not just UniClip clips | P2 (spec) |
| Rich Presence ("Clipping in <game>", clip count, hide while streaming) with live preview | P4 |

## 6. Server and web UI
| Feature | Phase |
|---|---|
| Self-hosted Go + SQLite server in Docker, local storage | P3 |
| Single admin account (extra users later) | P3 |
| Desktop pairing with a revocable token | P3 |
| Resumable uploads, auto-upload (Manual / Favorites / Everything), upload queue | P3 |
| Pause uploads while a game runs, speed limit | P3 |
| Web UI: library, player, download original or compressed | P3 |
| Server thumbnails and metadata | P3 |
| Server status, test connection, storage breakdown in the desktop app | P3 (spec) |
| Trim and compress from the web UI | P5 |
| Share links: unlisted, expiring, password, Discord embeds | P5 |
| Storage dashboard and retention rules | P5 |
| Two-way sync of renames and deletes | P5 |
| S3-compatible storage, Postgres | Later (no phase) |

## 7. Xbox import (OpenXBL)
| Feature | Phase |
|---|---|
| User's own OpenXBL key stored encrypted on the server | P4 |
| Scheduled import of clips and screenshots, downloaded right away, tagged Xbox | P4 |
| Never re-downloads; Import now button with progress | P4 |

## 8. Platforms
| Feature | Phase |
|---|---|
| Windows desktop | P0 to P5 |
| Linux (PipeWire), then macOS (ScreenCaptureKit) | P6 |
| Server and web UI anywhere Docker runs | P3 |

## Lucki's additions
_New items go here with a suggested phase and any knock-on effects. "Suggested" means the roadmap hasn't confirmed it yet._

| Feature | Added | Suggested phase | Affects roadmap? | Affects UI? | Notes |
|---|---|---|---|---|---|
| Themes: Midnight (default), Galaxy, Light, with a theme picker | 8 Dec | Midnight P1; picker, Galaxy and Light P2 | Yes, new P1/P2 items | Yes, approved in design | Themes are token swaps, so no runtime cost. |
| Hover preview that scrubs through the clip as you move the mouse | 8 Dec | P2 | Yes, replaces "hover preview, later" | Yes, approved | Use a sprite strip made when the clip saves, not live video decoding, so a big library stays light. |
| "Clip saved" toast with a ring-arrow spin | 8 Dec | P2, with the clip-saved popup | Small | Yes, approved | While a game is running it must stay a Windows notification or sit outside the game, to keep the no-overlay FPS rule. |
| Animated logo for launch, saving and uploading | 8 Dec | P1 (launch, saving), P3 (uploading) | Small | Yes, approved | Plays only while the window is open; the tray-only mode has no WebView, so idle RAM is unaffected. A tray icon animation could cover saving when the window is closed. |
| Hollow-planet loading spinner with the arrow circling it | 8 Dec | P1 (details to design later) | Small | Yes, design pending | Lucki wants to work on the look later. |
| Game-tinted backgrounds on the clip viewer | 8 Dec | P2 | Yes, new P2 item | Yes, approved | Pick the tint from the thumbnail at save time and store it with the clip, so nothing is computed while browsing. |
| Weekly stats strip with sparklines (e.g. clips saved, time, storage) | 8 Dec | P2 | Yes, new P2 item | Yes, approved | Built from the local library database; the server version could follow in P3. |
| **Import from Medal**: one click to bring an existing Medal library into UniClip | 8 Dec | P1 (basic import + wizard step); P2 (titles, favorites if readable) | Yes, new P1 item and wizard step | Yes, new wizard step and a button in Library / Settings | See "Medal import" below. |
| **Desktop clipping toggle**: clip your desktop and non-game apps, not just games | 8 Dec | P1 | Yes, new P1 item; replaces the separate "pause buffer when no game is running" option | Yes, new switch in Capture & hotkeys and the tray menu | See "Desktop clipping" below. |
| **Game folders and game view**: clips saved in a folder per game, library sorted and filtered by game with its icon | 8 Dec | P1 (folders, game filter with icons); P2 (Games view, rename/merge, custom icons) | Yes, extends P1 game detection | Yes, game list with icons in the sidebar or Library, game icon on cards | See "Game folders" below. |
| **Game name fixer**: show the real game title, not the exe or folder name ("GarrysMod" becomes "Garry's Mod") | 8 Dec | P1 (local lookups, rename); P2 (rename/merge in the Games view) | Yes, extends P1 game detection | Small: a Rename option on the game filter and clip | See "Game name fixer" below. |
| **Audio source toggles**: turn game, system sound, Discord and mic on or off, and choose combined or separate tracks | 8 Dec | P1 | Yes, extends the P1 audio item; needs per-app capture for game and Discord | Yes, Audio section in Settings | See "Audio sources" below. |
| **"Clipping is on" overlay** when a game starts, with the game name and save hotkey | 8 Dec | P1 | Small, new P1 item; an exception to the no-overlay rule | Yes, overlay banner, and a switch in Settings > Notifications (overlay, Windows notification, or off) | Lucki chose a true in-game overlay. A transparent, click-through, always-on-top window shown for about 3 s, no injection into the game (anti-cheat safe). Works over borderless and windowed games; exclusive fullscreen falls back to a Windows notification. Shows once per game launch. |
| **Volume per audio source** (game, Discord, system, mic), 0 to 200% | 8 Dec | P1 | Small, extends P1 audio | Yes, a slider per source in Settings > Audio | Lucki's mic records too quietly. Gain is applied before encoding, so it is in the mixed and separate tracks. |
| **Orbit**: a new first tab above Library, a 3D space "clip galaxy" you fly around; hover a clip to expand and play it | 8 Dec | P2 (after the hover-preview sprites); polish and more shapes in P5 | Yes, new P2 item | Yes, new start tab, sidebar entry above Library, settings toggle | See "Orbit" below. |
| **Clip Carousel** at the top of Library: featured clips of the week or month, each plays its highlight then moves on | 8 Dec | P2 (with markers and hover previews) | Yes, new P2 item | Yes, new Library header component, settings | See "Clip Carousel" below. |
| **Custom tray menu** like the Tray menu board: UniClip's own styled popup with status, hotkeys and switches, instead of the plain Windows menu | 9 Dec | P2, second half (with the theme picker) | Yes, new P2 item | Yes, Tray menu board | Built natively or as a small window that exists only while the menu is open, so tray-only RAM doesn't grow. |
| **Idea: voice recognition ("who's talking")**: name each voice once, then their face shows whenever they talk in a clip | 8 Dec | Idea, after v1.0 (P5+). Prep in P1: voice chat on its own audio track. Discord login (`identify`) could land with Rich Presence in P4 | Not yet; one small P1 prep item | Yes, later: faces on the timeline and player, a People page, Discord bot setup in Server settings, a member picker | See "Voice recognition" below. |

### Orbit (added 8 Dec 2026; was "Galaxy view")
Goal: the first thing you see when UniClip opens is a fun, space-themed way to browse clips: a constellation of clips you move around in, inspired by panospace's orbit-gallery (inspiration only; UniClip builds its own).

- **Where:** a new "Orbit" tab at the top of the sidebar, above Library, and the start screen by default. (Named Orbit because "Galaxy" is a theme and one of its shapes.)
- **Moving around:** drag to orbit, scroll or pinch to zoom in and out, double-click to fly to a clip, keyboard arrows too. Click a clip to open it in the clip viewer.
- **Hover:** the clip grows out of the galaxy and plays, muted by default. Only one clip plays at a time.
- **Shapes:** Galaxy (spiral), Ring, **Constellations** (one per game, labeled with its icon, using the game folders feature), Sphere and Helix. Filters and search from the Library apply here too.
- **Highly animated:** slow drift and rotation, a faint starfield and nebula glow in the Midnight colors, smooth fly-to transitions, new clips arriving as a shooting star.
- **Settings (for low-powered PCs too):** **Animate Orbit** (on/off; off keeps a still Orbit with no drift or glow), **Pause on battery or in a game**, and **Open UniClip to: Orbit or Library**. Respects Windows "reduce motion". If a weak GPU is detected, UniClip can suggest turning animation off or opening to Library.
- **Performance rules:**
  - WebGL runs only while the window is open. In tray-only mode the WebView is gone, so idle RAM and the 200 MB goal are unchanged.
  - It stops rendering when the window is minimized, hidden or unfocused, and whenever a game is running in the foreground, so it never costs in-game FPS.
  - Built for big libraries: clips are drawn as small thumbnails packed into texture atlases with GPU instancing, sharper images load only when you zoom close, and hover playback uses the preview sprites (or the one real video) rather than many videos.
  - Frame rate capped to the display's refresh rate.
- **Web UI (P5, optional):** the same view could come to the server's web library later, off by default on phones.

### Clip Carousel (added 8 Dec 2026)
Goal: a highlight reel at the top of Library showing your best clips from this week (or month).

- **Which clips are featured:** favorites first, then clips with markers, then most-watched and most-shared, from the chosen period (This week / This month toggle on the carousel). You can pin a clip to the carousel or hide it. If there aren't enough, it falls back to the newest clips. Around 5 to 10 clips.
- **What plays:** the highlighted section of each clip: the marked moment (a few seconds around the marker), the saved trim, or the middle of the clip if neither exists. Then it slides to the next clip, and loops.
- **Sound:** muted by default. If you unmute, the carousel remembers that and starts unmuted next time (and vice versa).
- **Controls:** previous and next arrows, dots, click to open the clip, hover pauses. An **auto-scroll** switch on the carousel turns automatic advancing off.
- **Settings:** Settings > Appearance > "Clip Carousel" on/off, which removes it from Library completely. Respects reduce-motion (no auto-scroll).
- **Performance:** only one video plays at a time, the next one preloads just before it's needed, and playback stops when the window is hidden, unfocused or a game is in the foreground (same rules as Orbit). Nothing runs in tray-only mode.
- Needs view and share counts tracked in the library database (P2).

### Idea: voice recognition (added 8 Dec 2026)
Status: **idea, not scheduled.** Suggested for after v1.0, once the editor and server are solid.

What it does: after a clip is saved, UniClip finds the different voices in it. You name each voice once and give it a picture. From then on, whenever that person talks in a clip, their face shows on the timeline (as segments) and in the player (a small avatar while they speak).

- **Runs locally, on demand.** Done after recording in the short-lived worker process, using a small speaker-recognition model (voice activity detection, then speaker embeddings, through ONNX Runtime, compiled in). It never runs while idle or in game, so the 200 MB and FPS goals hold. Options: run on each new clip in the background when the PC is idle, or only when you press "Find voices".
- **Your mic is you.** The mic track is labeled as you automatically. Friends' voices are split apart from the game / voice chat track.
- **Prep worth doing early (P1):** offer voice chat (e.g. Discord) as its own audio track using per-app audio capture (already planned as optional). Separating voices from game sound is much easier and more accurate when they aren't mixed together.
- **People page:** list of named voices with their pictures, number of clips each appears in, and "show clips with this person" as a library filter.
- **On the server too (Lucki, 8 Dec):** people, their pictures and voiceprints are stored on the self-hosted server as part of the feature, so names and faces show in the web UI and on every PC paired to it. Sync is still opt-in, chosen per person when you name them. Voice matching can then also run on the server for clips that arrive there (e.g. from another PC), as a background job.
- **Privacy (voiceprints are biometric data):** opt-in and off by default. Delete a person and their voiceprint is erased everywhere, on the PC and the server. Voiceprints are encrypted at rest on the server. Recording and identifying other people's voices can need their consent in some places, so the setup screen says that plainly.
- **Pick people from Discord (Lucki, 8 Dec):** instead of uploading a picture, naming a voice means choosing that person's Discord profile (display name and avatar). What Discord actually allows (checked 8 Dec 2026 against Discord's OAuth2 docs):
  - **Friends list: not realistic.** Reading your friends needs the `relationships.read` scope, which is part of Discord's Social SDK and requires applying to Discord for access under its Social SDK terms. That's aimed at games, and every self-hoster would need their own approval. Not planned.
  - **Who's in your voice call, from the Discord app: not available.** Local RPC voice scopes (`rpc`, `rpc.voice.read`) are limited to approved Discord partners.
  - **Recommended: a UniClip bot that you run yourself.** In Server settings you paste a bot token from your own Discord application (setup guide included) and add the bot to your Discord server(s). The UniClip server then lists those servers' members with names and avatars, and you pick from that list. Bonus: the bot can see who was in which voice channel and when, so UniClip can suggest "these 4 people were in the call when this clip was recorded". It never joins calls or listens to audio. Needs the Server Members intent, which a bot in fewer than 100 servers can simply switch on. The token is stored encrypted on the server.
  - **Also works with the bot: paste a Discord user ID** (or right-click > Copy User ID) to add someone who isn't in a shared server. The bot looks up their name and avatar.
  - **Sign in with Discord (`identify`)** links your own account, so "you" gets your Discord name and avatar automatically. No approval needed.
  - Avatars are cached on the server and refreshed now and then, so the web UI never loads them from Discord. The plain picture upload stays as a fallback for people without Discord.
- **Limits to expect:** overlapping speech, heavy game noise and low-quality mics reduce accuracy. Unknown voices show as "Speaker 1, 2…" until named, and wrong matches can be fixed by hand (which also teaches the model).
- **Not included:** transcription or captions. That could be a separate idea later, using the same on-device approach.

### Game folders and game view (added 8 Dec 2026)
Goal: like Medal, every clip lands in a folder named after its game, and the app can show one game at a time, cleanly, with that game's icon.

- **Folders on disk:** `Clips\<Game name>\<Game> - date time.mp4`. Screenshots go in the same game folder. Desktop clips go in `Clips\Desktop`, and unknown apps go in `Clips\Other`. Names are cleaned up for Windows (no illegal characters, consistent spelling).
- **Game detection** (already P1) supplies the name. Unknown games can be added in one click from the clip ("This is <Game>"), and the clip moves to that folder.
- **Game icons, all local:** take the icon from the game's .exe when it's detected and cache it as a small PNG. If the game is in Steam, use Steam's own locally cached library art when it's there. Users can set a custom image. No online lookups by default.
- **In the app (P1):** a game dropdown and sort in the Library showing icon, name and clip count. Game icon on each clip card next to the game name.
- **Games view (P2):** a grid or list of games with their icons and clip counts, most recent first. Click a game to see only its clips. Optionally pin favorite games to the sidebar.
- **Tidy-up (P2):** rename a game or merge two (e.g. "VALORANT" and "Valorant"), which moves the files. Change a clip's game.
- **Works with imports:** Medal imports keep their game folder name, and Xbox imports use the game name from OpenXBL, so everything lands under the same game.
- **Server (P3):** the server uses the same game names and icons (uploaded with the clip) so the web library groups the same way.

### Game name fixer (added 8 Dec 2026)
Lucki's test showed Garry's Mod clips filed as "GarrysMod", because the name came from the install folder.

- **Local lookups first, in this order:** Steam's `appmanifest_*.acf` files (the `name` for the game's install folder), Epic's launcher manifests (`DisplayName`), Xbox/Microsoft Store package display names, the exe's own product name, then the built-in list. No online lookups by default.
- **Manual rename** as the fallback: rename a game from the Library's game filter or from a clip ("This is <Game>"). The fix is remembered per exe, so later clips land in the right folder, and existing clips move to the renamed folder.
- **Existing folders:** when a better name is found for a game that already has a folder, move its clips to the new folder once (same as a rename).
- Feeds the folder name, the clip file name, the Library filter and, later, the server and Discord status.

### Audio sources (added 8 Dec 2026)
Lucki wants to pick exactly what ends up in a clip and how it's laid out.

- **Sources, each with its own switch:**
  - **Game:** only the captured game's sound, using per-app capture (Windows 10 2004 or later).
  - **Discord:** only Discord's output, so friends can be muted or turned down in an editor. Per-app capture of Discord's process.
  - **System sound:** everything else the speakers play (music, browser, notifications). Today's "Game and system" track, minus game and Discord once those are split out.
  - **Microphone:** the default mic, or a chosen one.
- **Track layout** (one setting):
  - **Combined:** one track with every enabled source mixed. Smallest files, plays everywhere.
  - **Separate:** one track per source, for editing.
  - **Both** (default, current behavior): the mixed track first so players hear everything, then each source on its own named track.
- **Volume per source** (0 to 200%) is a P1 slider next to each switch, applied before encoding.
- Settings shows what each layout means for file size (each extra AAC track is about 1.2 MB per minute).
- Falls back cleanly: if per-app capture isn't available, Game and Discord are merged into System sound and the switches say so.

### Desktop clipping (added 8 Dec 2026)
Goal: clip anything on screen, not only games, with one switch to turn it on or off.

- **Toggle:** "Desktop clipping" in Capture & hotkeys, also in the tray menu. **Off by default**, so out of the box the buffer runs only while a game is open.
- **When it's on:** with no game detected, the buffer captures the whole monitor. When a game starts, it switches to that game's window, and when the game closes it switches back. Save clip (Alt+F10) works the same either way.
- **When it's off:** the buffer pauses when no game is running, so the GPU and disk sit idle on the desktop.
- **Monitor choice:** a dropdown for which monitor to capture (default: the main one; "the one the mouse is on" as an option).
- **Naming and library:** desktop clips are named `Desktop - date time.mp4`, or the app's name if a known app has focus, and get a "Desktop" filter chip.
- **Uses what's already planned:** monitor capture is the P0 fallback path, so this is mostly settings and switching logic. The 200 MB and FPS rules still apply, and the benchmark should include a desktop-mode run.
- **Privacy:** desktop capture can catch passwords, messages and notifications. Show a short note when it's switched on, and add an optional list of apps that pause capture while focused (e.g. password managers, banking).
- **Disk:** in disk mode the buffer now writes all the time, not just while gaming (about 9 GB/hour at 20 Mbps written and deleted). Show that next to the toggle.

### Medal import (added 8 Dec 2026)
Goal: someone switching from Medal gets their clips into UniClip in one step.

- **Find the clips.** Medal saves clips by default to a `Medal` folder inside Windows' Videos folder, with a subfolder per game. Users can change that path in Medal (Settings > PC Storage > Capture Folder Location), so UniClip checks the default spot first and falls back to a folder picker.
- **Bring them in.** Three choices: **Copy** (default, safest), **Move** (frees space), or **Leave in place** (UniClip indexes the files where they are, which uses no extra disk).
- **Keep what we can.** Game from the per-game folder name, date from the file's timestamp or name, duration and resolution read from the file. Imported clips get a "Medal" source tag and their own Library filter chip, like the Xbox ones.
- **Skip duplicates.** Matching file size plus a quick hash, so running it twice imports nothing new.
- **Runs in the background worker** with a progress bar, so a big library doesn't spike the app's RAM.
- **First-run wizard:** if a Medal folder is found, offer "Import your Medal clips" as an optional step.
- **Titles and favorites (P2, done):** read best-effort from a copy of Medal's `%APPDATA%\Medal\medal-<id>.db` (SQLite, with an undocumented per-clip blob; only the title and favorite flag are decoded). Titles the user gave a clip become the copied file's name (Medal's automatic "Game date time" titles are skipped, and in-place imports aren't renamed); favorites become UniClip favorites. The same database gives Medal's configured clips folder, so a library outside Videos\Medal is found without the picker.
- **Out of scope:** clips that exist only on Medal's cloud. Medal has no bulk export (only one-at-a-time downloads), and UniClip won't use Medal's private API. The importer says this and points people to download those clips from Medal first.
- Branding note: say "Import from Medal" as a plain description; no Medal logo.

Discord scope rules: [Discord OAuth2 docs](https://docs.discord.com/developers/topics/oauth2).

Sources: [Medal backup guide](https://support.medal.tv/support/solutions/articles/48001227747-how-to-backup-clips-before-formatting-your-system-os), [Medal clip locations overview](https://insights.gg/blog/medal-clips-record-find-download).

## Changes needed elsewhere
_Things ROADMAP.md or the design files should pick up. Owned by other threads; listed here so they can be passed on._

- Done 8 Dec 2026: ROADMAP.md now gives every spec-only feature a phase, and Balanced is 20 Mbps there.
- **UX spec still out of date:** the Capture section says Balanced is 30 Mbps (example "≈ 500 MB") and that disk mode keeps RAM "around 150 MB". It should say 20 Mbps (2 min ≈ 330 MB) and match the roadmap's 200 MB total budget.
