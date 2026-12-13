[CmdletBinding()]
param([switch] $Portable, [switch] $Online)
$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
if (-not [Environment]::Is64BitOperatingSystem) { throw 'The Windows bundle requires an x64 host.' }
Push-Location -LiteralPath $project
try {
    & npm.cmd ci --no-fund
    if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }
    & (Join-Path $PSScriptRoot 'Prepare-Components.ps1')
    $tauriArgs = @('build', '--bundles', 'nsis', '--ci')
    if ($Online) {
        $tauriArgs += @('--config', (Join-Path $project 'src-tauri\tauri.online.conf.json'))
    }
    & npm.cmd run tauri -- @tauriArgs -- --locked
    if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed.' }
    & (Join-Path $PSScriptRoot 'Stage-Artifacts.ps1') -Portable:$Portable
} finally {
    Pop-Location
}
