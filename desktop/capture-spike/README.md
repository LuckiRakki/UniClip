# Capture spike (Phase 0)

A bare Rust program that answers the Phase 0 questions from the [roadmap](../../docs/ROADMAP.md): can UniClip capture a game with Windows.Graphics.Capture, encode it on the GPU with almost no FPS or memory cost, and save the last 30 seconds on a hotkey?

What it does:

- Captures one window (or the primary monitor) with **Windows.Graphics.Capture**, no injection. The yellow border is turned off where Windows allows it.
- Caps capture at `--fps` (WGC keeps one frame buffer, so extra game frames are dropped at the source) and re-sends the last frame when the screen is static, so the output is constant frame rate.
- **Zero-copy GPU path:** the captured D3D11 texture is copied GPU-to-GPU into an FFmpeg D3D11 frame and encoded by `h264_amf` (AMD) or `h264_nvenc` (NVIDIA) through the linked-in FFmpeg libraries. The encoder converts BGRA to NV12 on the GPU. Nothing touches system RAM except the encoded packets.
- **Replay buffer, two modes behind `--mode`:** the encoder makes a keyframe every 2 s, and each 2 s GOP is one segment.
  - `disk` (default): segments go through a 10 s write queue to `%TEMP%\uniclip-spike-segments` and the oldest are deleted. If the queue fills, the segment is dropped with a "drive can't keep up" warning; capture never waits for the disk.
  - `ram`: segments stay in memory.
- **Alt+F10** forces a keyframe so the clip ends right now, then joins the newest segments into an MP4 in `Videos\UniClip-spike` without re-encoding.

Not in the spike (later phases): audio, minimized windows (refused with an error), window resizing mid-capture, scaling, Quick Sync, game detection.

## Build

Needs Rust (MSVC), the Visual Studio Build Tools, an FFmpeg 8 or 9 **shared** developer build that includes AMF/NVENC and D3D11 (BtbN's `win64-lgpl-shared` builds do), and `libclang.dll` for generating the bindings.

All of these live in one folder, `%USERPROFILE%\uniclip-dev-tools`: FFmpeg n9.1 from BtbN, libclang from the `libclang` pip wheel, PresentMon 2.6.1, and the cargo build output. `tools\dev-tools.ps1` sets the environment for it, and `-Remove` deletes the whole folder.

```powershell
. .\tools\dev-tools.ps1          # from the repo root: sets FFMPEG_DIR, LIBCLANG_PATH, CARGO_TARGET_DIR, PATH
cd desktop\capture-spike
cargo build --release              # exe: %USERPROFILE%\uniclip-dev-tools\target\release\uniclip-spike.exe
.\tools\dev-tools.ps1 -Remove      # later, from the repo root, to clean everything up
```

At run time the FFmpeg DLLs must be on `PATH` (the script does that) or next to the exe.

## Run

```powershell
uniclip-spike --list                                  # window titles
uniclip-spike --window "Counter-Strike" --mode disk   # capture a game window
uniclip-spike --monitor --mode ram --clip-secs 30     # desktop mode, RAM buffer
```

Options: `--fps 60`, `--mbps 20` (Balanced), `--encoder h264_amf|h264_nvenc`, `--out <dir>`, `--save-every <secs>` (saves on a timer, for scripted tests). Every 10 s it prints how much the buffer holds, disk written and dropped segments.

Benchmarks: see [docs/performance.md](../../docs/performance.md).
