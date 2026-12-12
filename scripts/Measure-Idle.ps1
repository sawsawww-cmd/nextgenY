[CmdletBinding()]
param(
    [string] $Shortcut = (Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'nextgenY.lnk'),
    [ValidateRange(5, 30)] [int] $Seconds = 8,
    [switch] $LeaveOpen
)

$ErrorActionPreference = 'Stop'
if (Get-Process -Name nextgeny -ErrorAction SilentlyContinue) {
    throw 'Close existing nextgenY windows before measuring a launch.'
}
$Shortcut = (Resolve-Path -LiteralPath $Shortcut).Path
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut).TargetPath

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class NextgenMetricsWindow {
    public delegate bool Visit(IntPtr window, IntPtr state);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Visit callback, IntPtr state);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr window, StringBuilder text, int max);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint msg, IntPtr wParam, IntPtr lParam);
    public static IntPtr Find(int process) {
        IntPtr result = IntPtr.Zero;
        EnumWindows(delegate(IntPtr window, IntPtr state) {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            if (pid != process || !IsWindowVisible(window)) return true;
            var title = new StringBuilder(256);
            GetWindowText(window, title, title.Capacity);
            if (title.ToString() != "nextgenY") return true;
            result = window;
            return false;
        }, IntPtr.Zero);
        return result;
    }
}
'@

function Get-ProcessTree([int] $RootProcess) {
    $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId
    $tree = @($RootProcess)
    while ($true) {
        $children = @($all | Where-Object { $tree -contains $_.ParentProcessId -and $tree -notcontains $_.ProcessId } | ForEach-Object ProcessId)
        if ($children.Count -eq 0) { break }
        $tree += $children
    }
    return $tree
}

function Get-TreeSample([int] $RootProcess) {
    $ids = @(Get-ProcessTree $RootProcess)
    $tree = @(Get-Process -Id $ids -ErrorAction SilentlyContinue)
    $counter = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess })
    [pscustomobject]@{
        Time = [System.Diagnostics.Stopwatch]::GetTimestamp()
        Count = $tree.Count
        Names = @($tree.ProcessName)
        CPU = [double]($tree | Measure-Object CPU -Sum).Sum
        WS = [double]($tree | Measure-Object WorkingSet64 -Sum).Sum
        PrivateWS = if ($counter.Count) { [double]($counter | Measure-Object WorkingSetPrivate -Sum).Sum } else { $null }
        Commit = [double]($tree | Measure-Object PrivateMemorySize64 -Sum).Sum
    }
}

function Measure-Interval([int] $RootProcess) {
    $first = Get-TreeSample $RootProcess
    Start-Sleep -Seconds $Seconds
    $last = Get-TreeSample $RootProcess
    $span = ($last.Time - $first.Time) / [double][Diagnostics.Stopwatch]::Frequency
    [ordered]@{
        seconds = [math]::Round($span, 2)
        processCount = $last.Count
        workingSetMiB = [math]::Round($last.WS / 1MB, 1)
        privateWorkingSetMiB = if ($null -ne $last.PrivateWS) { [math]::Round($last.PrivateWS / 1MB, 1) } else { $null }
        privateCommitMiB = [math]::Round($last.Commit / 1MB, 1)
        machineCpuPercent = [math]::Round(100 * [math]::Max(0, $last.CPU - $first.CPU) / ($span * [Environment]::ProcessorCount), 3)
    }
}

$start = [Diagnostics.Stopwatch]::StartNew()
Start-Process -FilePath $Shortcut
$process = $null
$window = [IntPtr]::Zero
for ($attempt = 0; $attempt -lt 120 -and $window -eq [IntPtr]::Zero; $attempt++) {
    $process = Get-Process -Name nextgeny -ErrorAction SilentlyContinue | Where-Object Path -EQ $target | Select-Object -First 1
    if ($process) { $window = [NextgenMetricsWindow]::Find($process.Id) }
    if ($window -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 80 }
}
if ($window -eq [IntPtr]::Zero) { throw 'The shortcut did not create a visible nextgenY window.' }
$windowTime = $start.ElapsedMilliseconds
Start-Sleep -Seconds 4
$idle = Measure-Interval $process.Id
[void][NextgenMetricsWindow]::ShowWindow($window, 6)
Start-Sleep -Seconds 2
$minimized = Measure-Interval $process.Id
[void][NextgenMetricsWindow]::ShowWindow($window, 9)

$result = [ordered]@{
    executable = $target
    shortcut = $Shortcut
    visibleWindowMs = $windowTime
    idle = $idle
    minimized = $minimized
}
$folder = Join-Path (Split-Path -Parent $PSScriptRoot) 'test-results'
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$json = $result | ConvertTo-Json -Depth 4
$json | Set-Content -LiteralPath (Join-Path $folder 'idle.json') -Encoding UTF8
$json
if (-not $LeaveOpen) {
    [void][NextgenMetricsWindow]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    if (-not $process.WaitForExit(10000)) { throw 'nextgenY remained open after WM_CLOSE.' }
}
