# UniClip UX/UI spec (v0.1)

Clickable mockups: https://claude.ai/artifact/TxVsAyqY6ciH7hKfw4ZfWf (open it and press Play on any artboard).
Mockup source files are in `mockup-source/` next to this file. They are design files, not app code, and they assume no framework.

## Direction

Dark by default, clean, modern, and dynamic. Thumbnails carry the color; the chrome stays quiet.

- Default theme **Midnight**: near-black space `#05070d` with deep indigo panels, a faint starfield and soft galaxy glow at the top of each screen. Palette from Lucki's Milky Way reference: one dusty peach-rose accent `#e2b4a6` (the galaxy core) for capture state, the primary action, selection and focus, lavender `#b9a0dc` for in-progress, markers and favorites, and a soft teal `#86c2b0` for synced. Kept muted so thumbnails stay the most colorful thing on screen.
- Motion is small and useful: cards lift on hover, the selection bar rises in, toggles slide, trim window glides, progress bars fill. Everything turns off under "reduce motion".
- Every screen shows live state: buffer running, sync status, upload progress, import progress.
- No ads, no feed, no social. The library is yours.

## Information architecture

```
Sidebar (always visible)
├── Buffer status card  → Capture & hotkeys
├── Library             (home)  → Clip
├── Favorites           (Library filtered)
├── Collections         (Library filtered by user folders)
├── Xbox imports        (Library filtered by source)
├── Setup
│   ├── Capture & hotkeys
│   ├── Server
│   └── Integrations  (Discord status, Discord compressor, Xbox via OpenXBL)
└── Footer: local disk usage, server sync dot

Web viewer (self-hosted server)
Top nav: Library · Collections · Shared links · Server settings
Library → Clip (same viewer and trim as desktop; no capture settings)
```

Rule of thumb: library things live in the main area, setup things live under "Setup". Nothing important hides in a menu.

## Screens

### Orbit (home, the first tab)
The first thing you see when the app opens: your clips floating in space like a constellation. It's built for fun browsing. The Library is still there for search and bulk work. The interaction idea is inspired by orbit-style 3D galleries; the design and code are UniClip's own.
- **Shapes:** Constellations (default and first; one star cluster per game, joined by dotted lines and labelled with the game's icon), Galaxy (two spiral arms with a glowing core), Ring (a tilted orbit), Sphere, and Helix. Switching shapes morphs the clips smoothly into the new arrangement (about 1.3 s, eased).
- **Moving around:** drag to orbit (left and right spins, up and down tilts), scroll or use the +/− buttons to zoom (50% to 260%), and Recenter resets the view. When idle the galaxy slowly drifts ("Drifting", toggle to "Paused"), and each clip bobs gently. Clips farther away are smaller and dimmer.
- **Hover a clip:** it pops out into a large card that plays muted, with a progress line, its game icon, title, date and duration. The drift stops while you're hovering, and the space around the clip takes on its colors, like the ambient clip viewer. Click to open the clip.
- **Background:** two layers of stars and soft indigo and rose nebula glows, which shift with the camera for depth.
- **Low-power PCs (Settings > Orbit view):** turn off "Animate Orbit" to get a still star map with thumbnails (no drift, morphs or playback, and almost no GPU use). "Pause on battery or in a game" (on by default) stops the animation while a game is running, so it never costs FPS. "Open UniClip to" picks Orbit or Library as the start page.
- Uses real thumbnails and short preview clips, with only the hovered clip playing. Cards are drawn with GPU transforms; the WebGL version is a build decision.

### Library
- **Clip Carousel** (top of the Library, above the stats strip):
  - Shows your featured clips of **This week** or **This month**. Featured means favorites, most watched, most shared, clips with markers, and new Xbox imports.
  - Each slide plays only its highlight (the marker moment, or the trimmed part, 6 to 10 s), then slides to the next. The current slide is large and centered, with the neighbours shrunk and dimmed at the sides, and the background glows with the clip's colors.
  - Controls: a reason chip ("Favorite", "Shared 3 times"), a progress line, dots, ‹ › buttons, and an Auto-scroll on/off button that pauses on the current clip.
  - Sound is muted by default. The mute button remembers your last choice the next time the carousel plays.
  - Settings > Library: "Show Clip Carousel" removes it completely, and "Auto-scroll" sets the default.
  - Clicking a slide opens the clip.
- Search (Ctrl K) across title, game, tags.
- Filter chips with live counts: All, Clips, Screenshots, Not on server, Desktop, From Xbox, From Medal. Game dropdown (icon, name, count) and sort.
- 4-column grid on a 1440 window (auto-fills narrower). Card: 16:9 thumbnail, duration, sync badge (Synced / Local / Uploading %), title, game · date · size · source.
- Hover a card to preview (muted autoplay, later). Click the box in the corner to multi-select.
- Selection bar floats at the bottom: Compress for Discord, Upload to server, Add to collection, Delete.
- Empty state: "Press Alt + F10 in a game to save your first clip" with the current buffer status.

### Games (FEATURES.md "Game folders and game view")
- On disk, clips are saved as `Clips\<Game>\<Game> - date time.mp4`, with screenshots in the same folder. Desktop clips go in `Clips\Desktop` and unknown apps in `Clips\Other`.
- Library (P1):
  - A game dropdown next to the sort shows each game's icon, name and clip count, plus "Manage games".
  - Sort cycles through Newest first, Oldest first, Largest first and Game A to Z.
  - Each clip card shows a small game icon before "game · date · size".
- Games view (P2, Games board):
  - A grid (or list) of games with their icons, clip counts, size and last clip date, most recent first.
  - Click a game to see its details: a "Show N clips" button, the folder path, Pin to sidebar, Rename (renames the folder too), Merge into another game, Change icon (shows where the icon came from: .exe, Steam art, Xbox, Medal), and Open folder.
  - When two names look like the same game (e.g. "VALORANT" from Medal and "Valorant"), a banner suggests merging them, with a "Keep separate" option.
- Sidebar: a Games item under Library, and a "Pinned games" group.
- Clip viewer details: a Game row with a Change button, plus the clip's folder.
- Game icons in the mockups are colored monogram tiles standing in for the real icons. Real icons come from the .exe or Steam's local art, cached as PNGs, and nothing is looked up online.

### Import from Medal
Shown as an optional first-run step when a Medal clips folder is found (default `Videos\Medal`, one subfolder per game), and reachable later from the Library's Import button and from Capture & hotkeys > Storage. Details in FEATURES.md, "Medal import".
- Found folder card: path, clip count, games, size, and Choose another folder.
- Three choices: **Copy** (default; shows the extra disk it needs), **Move** (frees space), **Leave in place** (indexes the files where they are).
- One honest line: clips that only live in Medal's cloud can't be imported; download them from Medal first.
- Skip for now, or start. Progress view: bar, "n of 214", current file, counts for imported, already in library (duplicates skipped by size and quick hash) and mode. Runs in the background worker; the window can be closed.
- Imported clips get a Medal source tag and the From Medal chip. Wording is plain "Import from Medal", no Medal logo.

### Clip viewer and trim
- Big player, marker callouts (hotkey markers show as dots on the timeline).
- Trim panel under the player: presets (Last 15 s, Last 30 s, Around marker, Whole clip), filmstrip with a draggable red window, nudge buttons, I/O keys, Space to play.
- Right panel: Send to Discord (20 / 50 / 500 MB targets, editable, with a plain-language note on what the compressor will do), Details (server, encoder, audio tracks, collection, tags), Export file, Show in folder.
- Header: favorite, Copy share link (server link), Save trim (saves as new clip by default; overwrite is an option).

### Capture & hotkeys
- Replay buffer: on/off switch and length (30 s to 10 min).
- Keep the buffer in: **Disk** (default; about 2-second segments in a temp folder, oldest deleted as new ones arrive; RAM for all UniClip processes about 120 MB typical, under 200 MB hard limit; write queue capped at 10 s, about 25 MB at Balanced) or **RAM** (for slow HDDs; no disk writes until a clip is saved). Under the choice, a live estimate: bitrate × length ÷ 8 × 1.1. Balanced at 2 min is about 330 MB (Light about 165 MB, High about 660 MB). In RAM mode the estimate turns amber when it is over 25% of free memory or over 4 GB, whichever comes first. The status pill at the top repeats where the buffer lives and what it costs. Numbers follow ROADMAP.md section 1a.
- Both modes stay in the product so they can be tested against each other.
- Video quality presets (ROADMAP.md 1a): Light 1080p30 at 10 Mbps, **Balanced (default) 1080p60 at 20 Mbps**, High 1440p60 at 40 Mbps. Resolution, frame rate and encoder can override the preset. Shows the size of one saved clip at the current buffer length.
- Audio: game and mic on separate tracks.
- Hotkeys: click a binding, it pulses red, press the new combo. Defaults: Save clip Alt+F10, Screenshot Alt+F11, Start/stop recording Alt+F9, Marker Alt+M, Mute mic Alt+N, Open UniClip Alt+U.
- Storage: folder, local cleanup rule (only deletes clips already on the server), size cap.
- Desktop clipping (FEATURES.md, P1): a switch, **off by default**. When it's off, the buffer pauses when no game is running. When it's on, the buffer records the whole monitor while no game is running, switches to the game when one starts, and goes back to the desktop when it closes.
  - Turning it on shows a short privacy note, a monitor picker (main monitor by default, or "the one the mouse is on"), and the disk cost next to it: in Disk mode the buffer writes all the time, about 9 GB/hour at 20 Mbps (in RAM mode there are no disk writes).
  - There's an optional list of apps that pause capture while they're in focus (password managers, banking).
  - Desktop clips are named after the app in focus, or "Desktop - date time", and get a Desktop filter chip.
  - The same toggle is in the tray menu (Tray menu board), next to Pause buffer.

### Server
- Status hero: address, Test connection, version, latency, Open web viewer, Disconnect. Storage breakdown (clips, Xbox imports, compressed copies).
- What gets uploaded: Manual only / Favorites / Everything, with one-line explanation of each.
- Pause uploads while a game runs, speed limit, two-way edit sync.
- Upload queue with progress.

### Integrations
- Discord status (Rich Presence): switch, live preview of what friends see, options (show game, show clip count, hide while streaming).
- Discord compressor: default size target (Free 20 MB, Nitro Basic 50 MB, Nitro 500 MB, Custom). Presets are editable. Drop zone for any video; result goes to the clipboard.
- Xbox captures via OpenXBL: API key, gamertag, last import, schedule, Import now with progress. Imports land in the Library tagged Xbox.
- Discord limits change; keep the presets editable and check them before release.

### Web viewer
- Same tokens, cards and clip viewer. Sidebar becomes a top nav; grid uses auto-fill so it works down to phone width.
- Scope: browse, watch, trim, download, share links, server settings. Capture settings stay desktop-only.

## Key flows

1. **Save and share**: hotkey → small toast "Clip saved · Open / Compress" → Clip → trim preset → Compress and copy → paste into Discord. Target: under 15 seconds, 3 clicks.
2. **Bulk tidy**: Library → select → Upload to server or Compress for Discord.
3. **Connect a server (first run)**: Server → address → Test connection → choose what uploads → done. First-run wizard reuses these exact panels: Capture defaults → Hotkeys → Import from Medal (only if a Medal folder is found; skippable) → Server (skippable) → Integrations (skippable).
6. **Switch from Medal**: first run finds the Medal folder → pick Copy, Move or Leave in place → import runs in the background → From Medal chip in Library.
4. **Import Xbox captures**: Integrations → paste OpenXBL key → Import now → Library "From Xbox" chip.
5. **Rebind a hotkey**: Capture → click binding → press keys → saved (conflicts shown inline).

## States to design next
- Toast after a save (in-game overlay vs. system notification).
- Errors: server unreachable (sidebar dot turns amber, uploads queue locally), OpenXBL key invalid, hotkey conflict, disk nearly full.
- Tray menu: Save clip, Screenshot, Pause buffer, Open UniClip, Quit.
- Mini-player / quick trim popup from the toast.
- Sidebar lock (Lucki's note, later): a pin button that keeps the sidebar open. When unpinned, it collapses to a slim icon rail and slides open on hover.

## Design tokens

| Token | Value | Use |
|---|---|---|
| bg | `#05070d` | app background |
| surface | `#0b0f1a` | panels, cards |
| surface-2 | `#13182a` | inputs, inset rows |
| sidebar | `#080b14` | sidebar |
| line | `#1b2238` / `#29304c` | borders, dividers |
| text | `#eceaf2` | primary text |
| text-muted | `#a3a8bd` | secondary text |
| text-dim | `#878ca3` | counts, hints |
| accent | `#e2b4a6`; primary buttons use a `#c47fa0` to `#ffc9a3` gradient | record, primary, selection, focus |
| ok | `#86c2b0` | synced, connected |
| warn | `#b9a0dc` | uploading, markers, favorites |
| icon only | OG1: `#d6d9ff` `#7f8de0` `#3a46a8` `#1a1f5a` moon, `#c47fa0` to `#ffc9a3` arrow. OG2: `#fff0e4` `#ffc9a3` `#c47fa0` moon, `#3a46a8` to `#7f8de0` arrow | icon gradients |
| radius | 8 / 10 / 14 px | controls / cards / panels |
| font | Space Grotesk 600 (titles), Inter 400–600 (UI) | |
| type sizes | 32 title, 16 section, 14 body, 13 meta, 12 badge | |
| motion | 150–220 ms ease; off with reduced motion | |

Themes: Midnight (default), Galaxy (the lighter indigo set: bg `#0b111c`, surface `#121a28`) and Light. The theme picker lives only in Settings (Settings board: Theme with previews, Reduce motion, Start with Windows, Close to tray, Free memory when hidden, Tray icon Color or One color), not in the sidebar. All three themes swap the same tokens, and the app icon follows the theme.

## App icons
Files in `icons/`.
- `uniclip-icon.svg` (OG1): the desktop app icon and the light-mode icon. An indigo crescent moon with a rewind arrow for a ring, in dusty rose to peach. The arrow's tail fades out behind the moon, and the arrow sits on top of the moon in front with no gap. Transparent background, no tile. Use it at 48 px and up (installer, Start menu, taskbar, About, `uniclip.ico`, web app manifest).
- `uniclip-icon-dark.svg` (OG2): the same shape with a peach moon and an indigo arrow. Use it in the app and web UI when the theme is dark (Midnight, Galaxy). Use OG1 for the Light theme.
- `uniclip-icon-small.svg` (OG1) and `uniclip-icon-small-dark.svg` (OG2): versions for 16 to 32 px (favicon, small list rows, notifications). They have a thicker arrow, a bigger arrowhead and a tighter crop.
- Tray: color by default. On a dark taskbar use OG2 small (`png/uniclip-tray-color-dark-*`), and on a light taskbar use OG1 small (`png/uniclip-tray-color-light-*`). A one-color option is also available: `uniclip-tray-white.svg` and `uniclip-tray-black.svg`, or `uniclip-icon-mono.svg` with `currentColor`. In it the moon is at 50% opacity so the arrow stays readable. PNGs come in 16, 20, 24 and 32 px.
- `uniclip.ico` (16 to 256) and `png/` (16 to 1024, plus tray PNGs) are exported from the SVGs.

## Motion and delight
- **Hover previews**: hovering a clip card plays it muted and shows a thin rose-to-peach progress line; moving across the card scrubs.
- **Save toast**: after the save hotkey, a toast drops in at the top right: "Clip saved", game, length, size, with Open and trim, and Compress for Discord. The mini icon's ring draws itself as it appears.
- **Animated icon**: the ring arrow sweeps once on launch and loops while saving, uploading or compressing.
- **Loading state (to design later)**: a hollow planet outline with the ring arrow circling it, used for page and library loads.
- **Ambient clip viewer** (like the music video view in Lucki's Rakki player): the colors at the video's left, top, right and bottom edges are sampled a few times a second, heavily blurred and spread behind the player so the video seems to extend into the page. A dark gradient keeps text readable, and colors cross-fade over about a second as scenes change. It can be turned off from the clip screen and in settings. Sampling a tiny downscaled frame (for example 16×9 px) keeps it cheap.
- **Stats strip**: top of the Library: clips this week, space saved, top game, shares to Discord, each with a 7-day mini bar chart.
- Every animation is off under the system's reduce-motion setting.

## Components (shared by desktop and web)
Sidebar nav item, clipping status card ("Clipping" with a pulsing dot, the buffer length and current game, and the save hotkey; hidden completely when clipping is off), search field, filter chip, clip card, sync badge, duration badge, selection bar, segmented control, switch, option card (size targets, quality presets), hotkey button, progress row, panel, toast.
