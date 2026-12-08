# SPDX-License-Identifier: GPL-3.0-only
# Memory / CPU / disk benchmark (ROADMAP 1a). Samples every process whose name matches -Processes
# and records total private working set (Task Manager's "Memory" column), CPU %, cumulative disk
# writes and GPU video-encode engine use. Prints a summary row for docs/performance.md.
#
#   .\memory.ps1 -Label "UniClip disk" -Processes uniclip-spike -Minutes 30
#   .\memory.ps1 -Label "Medal" -Processes Medal,MedalEncoder -Minutes 30
param(
    [Parameter(Mandatory)] [string] $Label,
    [Parameter(Mandatory)] [string[]] $Processes,
    [double] $Minutes = 30,
    [int] $IntervalSec = 60,
    [string] $OutDir = (Join-Path $PSScriptRoot 'results')
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$csv = Join-Path $OutDir ("memory-{0}-{1}.csv" -f ($Label -replace '[^\w-]', '_'), (Get-Date -Format 'yyyyMMdd-HHmmss'))

function Get-Pids { (Get-Process -Name $Processes -ErrorAction SilentlyContinue).Id }

function Get-Sample {
    $ids = @(Get-Pids)
    if (-not $ids) { return $null }
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess }
    $procs = Get-CimInstance Win32_Process | Where-Object { $ids -contains [int]$_.ProcessId }
    $enc = 0
    try {
        $enc = ((Get-Counter '\GPU Engine(*engtype_VideoEncode)\Utilization Percentage' -ErrorAction Stop).CounterSamples |
            Measure-Object CookedValue -Sum).Sum
    } catch { }
    [pscustomobject]@{
        Time        = Get-Date -Format 's'
        Processes   = $ids.Count
        PrivateMB   = [math]::Round(($perf | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB, 1)
        CpuPct      = [math]::Round(($perf | Measure-Object PercentProcessorTime -Sum).Sum / [Environment]::ProcessorCount, 1)
        WritesMB    = [math]::Round(($procs | Measure-Object WriteTransferCount -Sum).Sum / 1MB, 1)
        GpuEncodePct = [math]::Round($enc, 1)
    }
}

Write-Host "Sampling '$($Processes -join ', ')' every $IntervalSec s for $Minutes min -> $csv"
$first = Get-Sample
if (-not $first) { throw "No running process matches: $($Processes -join ', ')" }
$samples = @($first)
$first | Export-Csv $csv -NoTypeInformation
$end = (Get-Date).AddMinutes($Minutes)
while ((Get-Date) -lt $end) {
    Start-Sleep -Seconds $IntervalSec
    $s = Get-Sample
    if (-not $s) { Write-Warning 'Process exited; stopping.'; break }
    $s | Export-Csv $csv -NoTypeInformation -Append
    $s | Format-Table -HideTableHeaders | Out-String | ForEach-Object { $_.Trim() } | Write-Host
    $samples += $s
}

$hours = ([datetime]$samples[-1].Time - [datetime]$samples[0].Time).TotalHours
$writes = $samples[-1].WritesMB - $samples[0].WritesMB
$avg = [math]::Round(($samples.PrivateMB | Measure-Object -Average).Average, 0)
$max = [math]::Round(($samples.PrivateMB | Measure-Object -Maximum).Maximum, 0)
$cpu = [math]::Round(($samples.CpuPct | Measure-Object -Average).Average, 1)
$encPct = [math]::Round(($samples.GpuEncodePct | Measure-Object -Average).Average, 1)
$gbh = if ($hours -gt 0) { [math]::Round($writes / 1024 / $hours, 1) } else { 'n/a' }
Write-Host ''
Write-Host '| Date | Setup | Avg private MB | Max private MB | CPU % | GPU encode % | Disk writes GB/h |'
Write-Host ("| {0} | {1} | {2} | {3} | {4} | {5} | {6} |" -f (Get-Date -Format 'yyyy-MM-dd'), $Label, $avg, $max, $cpu, $encPct, $gbh)
