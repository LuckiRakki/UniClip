# Performance results

Goals (ROADMAP 1a and 1b): **under 200 MB total private memory** while idle in the background with the replay buffer running in Disk mode, and **average FPS and 1% lows within about 3%** of no capture, better than Medal.

Scripts are in [`tools/bench/`](../tools/bench/). Raw CSVs go to `tools/bench/results/`.

## How to run

**Memory** (30 min, buffer running, game open, UniClip window closed):

```powershell
.\tools\bench\memory.ps1 -Label "UniClip disk" -Processes uniclip-spike -Minutes 30
.\tools\bench\memory.ps1 -Label "Medal" -Processes Medal,MedalEncoder -Minutes 30
```

"Private MB" is the sum of private working set over all matching processes, the same number as Task Manager's Memory column. "GPU encode %" is the whole system's video-encode engine use, so run one capture app at a time.

**FPS** (same scene, 60 s, 3 runs per setup):

```powershell
.\tools\bench\fps.ps1 -Game cs2.exe -Label "No capture" -PresentMon C:\Tools\PresentMon.exe
```

1% low = average FPS over the slowest 1% of frames. Setups: No capture, Medal, UniClip disk, UniClip RAM, UniClip desktop mode (`--monitor`, then launch the game).

## Machine

| Date | CPU | GPU | RAM | Clip drive |
|---|---|---|---|---|
| 2026-12-08 | Ryzen 7 5700G | Radeon RX 5700 XT (AMF) | 28 GB | (fill in) |

## Memory

| Date | Setup | Avg private MB | Max private MB | CPU % | GPU encode % | Disk writes GB/h |
|---|---|---|---|---|---|---|
| 2026-12-08 | Medal (Lucki's earlier measurement, idle) | 707 | | | | |
| 2026-12-08 | Spike, Disk mode, desktop 1440p60, 90 s quick check (not the 30 min run) | 23 | 25 | | | |
| 2026-12-08 | Spike, RAM mode, desktop 1440p60, 55 s quick check (mostly static screen, so a small buffer) | 35 | 39 | | | |
| 2026-12-08 | App (Tauri shell), tray-only, Disk mode, desktop 1440p60, 15 to 40 s | 23 to 28 | 28 | | | |
| 2026-12-08 | App, tray-only, no game and Desktop clipping off (buffer off) | 3.5 | 3.5 | | | |
| 2026-12-08 | App, tray-only, capturing a detected game window | 21.5 | 21.5 | | | |
| 2026-12-08 | App with the window open (1 uniclip + 6 WebView2 processes) | 104 to 108 | 108 | | | |
| 2026-12-08 | App with the Library open (3 clips with thumbnails; 1 uniclip + 6 WebView2 processes) | 102 | 102 | | | |
| 2026-12-08 | App after closing the window (WebView2 processes gone) | 28 | 28 | | | |
| 2026-12-08 | Spike, Disk mode, Fortnite window 1440p60, 3 min in a match (10 s samples) | 28 | 44 | 0.3 | (counter read 0 on AMD) | 8.3 |
| 2026-12-08 | Spike, Disk mode, desktop 1440p60 + system audio and mic tracks (AAC 160 kb/s each), 1 min | 25 | 28 | 0.4 | | 2.1 |
| 2026-12-09 | **v0.1 check**, app idle in the tray, no game | 4 | 4 | | | |
| 2026-12-09 | v0.1 check, buffer running on a game window (Disk, 30 s, system + mic + mixed tracks), tray only | 31 | 31 | | | |
| 2026-12-09 | v0.1 check, same with the window open (1 uniclip + 6 WebView2 processes) | 137 | 137 | | | |
| 2026-12-09 | v0.1 check, window closed again after the game quit | 26 | 26 | | | |

Result of the v0.1 check: every state stays under the 200 MB goal (roughly 63 MB to spare in the worst case, with the window open while clipping). The window is the expensive part, which is why UniClip lives in the tray and the overlay window is destroyed after it shows.

## FPS

Games (picked by Lucki, 8 Dec 2026): **Fortnite** (fast shooter, Easy Anti-Cheat), **Red Dead Redemption 2**, **Cyberpunk 2077**.

| Date | Game | Setup | Frames | Avg FPS | 1% low FPS |
|---|---|---|---|---|---|
| 2026-12-08 | Fortnite (real match, 3 min) | No capture | 9237 | 51.3 | 26.2 |
| 2026-12-08 | Fortnite (different match, 3 min) | UniClip Disk, 1440p60 | 9484 | 52.7 | 9.9 |
| 2026-12-08 | Fortnite, same runs, first 140 s only | No capture | 7420 | 53.0 | 25.6 |
| 2026-12-08 | Fortnite, same runs, first 140 s only | UniClip Disk, 1440p60 | 7775 | 55.5 | 27.3 |

Notes on the first Fortnite check: two different real matches, so this is rough. Median frame time was the same (17.8 vs 17.9 ms). The UniClip run's bad 1% low comes from hitches bunched at 142 to 175 s, including one 3.2 s freeze, not from a steady pattern every 2 s (which is what a segment write or forced keyframe would look like). Lucki died in that match around then, so the hitches line up with the death and spectate transition. Without that stretch the two runs match. Repeatable scenes (Cyberpunk and RDR2 built-in benchmarks) are still to do.
