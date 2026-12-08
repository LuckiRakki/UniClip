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

## FPS

Games (picked by Lucki, 8 Dec 2026): **Fortnite** (fast shooter, Easy Anti-Cheat), **Red Dead Redemption 2**, **Cyberpunk 2077**.

| Date | Game | Setup | Frames | Avg FPS | 1% low FPS |
|---|---|---|---|---|---|
