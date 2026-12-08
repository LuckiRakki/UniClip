# SPDX-License-Identifier: GPL-3.0-only
# FPS benchmark (ROADMAP 1b). Records one game with PresentMon for -Seconds and reports average
# FPS and 1% low FPS (average of the slowest 1% of frames). Run 3 times per setup.
#
#   .\fps.ps1 -Game cs2.exe -Label "UniClip disk" -PresentMon C:\Tools\PresentMon.exe
#   -Hotkey "ALT+SHIFT+F11" waits for that key in game instead of a fixed delay (good with built-in benchmarks).
param(
    [Parameter(Mandatory)] [string] $Game,
    [Parameter(Mandatory)] [string] $Label,
    [Parameter(Mandatory)] [string] $PresentMon,
    [int] $Seconds = 60,
    [int] $DelaySec = 5,
    [string] $Hotkey,
    [string] $OutDir = (Join-Path $PSScriptRoot 'results')
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$csv = Join-Path $OutDir ("fps-{0}-{1}-{2}.csv" -f ($Game -replace '\.exe$', ''), ($Label -replace '[^\w-]', '_'), (Get-Date -Format 'yyyyMMdd-HHmmss'))

$start = if ($Hotkey) { @('--hotkey', $Hotkey) } else { @('--delay', $DelaySec) }
Write-Host ("Recording $Game for $Seconds s " + $(if ($Hotkey) { "after $Hotkey is pressed..." } else { "in $DelaySec s..." }))
& $PresentMon --process_name $Game --output_file $csv @start --timed $Seconds `
    --terminate_after_timed --stop_existing_session --no_console_stats --v1_metrics | Out-Host
# PresentMon may add a recording index to the name in hotkey mode.
$found = Get-ChildItem (Split-Path $csv) -Filter ([IO.Path]::GetFileNameWithoutExtension($csv) + '*.csv') | Sort-Object LastWriteTime | Select-Object -Last 1
if ($found) { $csv = $found.FullName }
if (-not (Test-Path $csv)) { throw "PresentMon wrote no CSV. Is $Game running? (PresentMon needs an admin shell or the Performance Log Users group.)" }

$rows = Import-Csv $csv
# --v1_metrics gives MsBetweenPresents; FrameTime is the 2.x name, kept as a fallback.
$col = @('MsBetweenPresents', 'FrameTime') | Where-Object { $rows[0].PSObject.Properties.Name -contains $_ } | Select-Object -First 1
if (-not $col) { throw "No frame-time column in $csv" }
$ms = $rows | ForEach-Object { $_.$col } | Where-Object { $_ -ne 'NA' } | ForEach-Object { [double]$_ } | Where-Object { $_ -gt 0 }
$sorted = $ms | Sort-Object -Descending
$worst = $sorted[0..([math]::Max(0, [int][math]::Floor($sorted.Count / 100) - 1))]
$avgFps = [math]::Round(1000 * $ms.Count / ($ms | Measure-Object -Sum).Sum, 1)
$lowFps = [math]::Round(1000 / ($worst | Measure-Object -Average).Average, 1)

Write-Host ''
Write-Host '| Date | Game | Setup | Frames | Avg FPS | 1% low FPS |'
Write-Host ("| {0} | {1} | {2} | {3} | {4} | {5} |" -f (Get-Date -Format 'yyyy-MM-dd'), $Game, $Label, $ms.Count, $avgFps, $lowFps)
