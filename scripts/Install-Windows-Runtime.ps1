[CmdletBinding()]
param([Parameter(Mandatory)][string] $InstallDirectory)

$ErrorActionPreference = 'Stop'
$installRoot = (Get-Item -LiteralPath $InstallDirectory).FullName
$prepared = Join-Path $PSScriptRoot 'src-tauri\runtime'
$destination = Join-Path $installRoot 'runtime'
$stageId = [Guid]::NewGuid().ToString('N')
$pending = Join-Path $installRoot "runtime-$stageId.pending"
$previous = Join-Path $installRoot "runtime-$stageId.previous"

function Remove-StagedRuntime([string] $Path) {
    $resolved = [IO.Path]::GetFullPath($Path)
    if ((Split-Path -Parent $resolved) -ne $installRoot -or
        (Split-Path -Leaf $resolved) -notmatch '^runtime-[a-f0-9]{32}\.(pending|previous)$') {
        throw "Invalid runtime staging directory: $resolved"
    }
    if (Test-Path -LiteralPath $resolved -PathType Container) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}

try {
    if (Test-Path -LiteralPath $destination -PathType Container) {
        if (!(Test-Path -LiteralPath (Join-Path $destination 'components.json') -PathType Leaf)) {
            throw "A different runtime directory already exists at $destination."
        }
    }
    Copy-Item -LiteralPath $prepared -Destination $pending -Recurse
    if (Test-Path -LiteralPath $destination -PathType Container) {
        [IO.Directory]::Move($destination, $previous)
    }
    try {
        [IO.Directory]::Move($pending, $destination)
    } catch {
        if (Test-Path -LiteralPath $previous -PathType Container) {
            [IO.Directory]::Move($previous, $destination)
        }
        throw
    }
    Remove-StagedRuntime $previous
} finally {
    Remove-StagedRuntime $pending
}
