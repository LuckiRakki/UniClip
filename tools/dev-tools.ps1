# SPDX-License-Identifier: GPL-3.0-only
# Everything the capture spike needs that isn't Rust lives in ONE folder, so it's easy to remove.
#   . .\tools\dev-tools.ps1            # dot-source: sets FFMPEG_DIR, LIBCLANG_PATH, CARGO_TARGET_DIR, PATH
#   .\tools\dev-tools.ps1 -Remove      # deletes the folder (FFmpeg, libclang, PresentMon, build output)
# Contents: ffmpeg\ (BtbN n9.1 win64-lgpl-shared), libclang\libclang.dll (from the libclang pip wheel),
# presentmon\PresentMon-2.6.1-x64.exe, target\ (cargo build output), downloads\ (original archives).
param([switch] $Remove)
$Root = "$env:USERPROFILE\uniclip-dev-tools"

if ($Remove) {
    if (Test-Path $Root) { Remove-Item -Recurse -Force $Root; Write-Host "Removed $Root" } else { Write-Host "Nothing to remove." }
    return
}
if (-not (Test-Path "$Root\ffmpeg\include")) { Write-Warning "$Root\ffmpeg is missing; see desktop\capture-spike\README.md" }
$env:FFMPEG_DIR = "$Root\ffmpeg"
$env:LIBCLANG_PATH = "$Root\libclang"
$env:CARGO_TARGET_DIR = "$Root\target"
if ($env:PATH -notlike "*$Root\ffmpeg\bin*") { $env:PATH = "$Root\ffmpeg\bin;$Root\presentmon;$env:PATH" }
Write-Host "UniClip dev tools from $Root"
