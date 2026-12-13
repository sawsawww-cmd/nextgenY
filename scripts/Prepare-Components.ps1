[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'components.json') | ConvertFrom-Json
$cache = Join-Path $project '.cache\components'
$runtime = Join-Path $project 'src-tauri\runtime'
$licenses = Join-Path $runtime 'licenses'
New-Item -ItemType Directory -Path $cache,$licenses -Force | Out-Null

function Get-Sha256([string] $File) {
    $algorithm = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($File)
        try { [BitConverter]::ToString($algorithm.ComputeHash($stream)).Replace('-', '') }
        finally { $stream.Dispose() }
    } finally {
        $algorithm.Dispose()
    }
}

function Get-VerifiedAsset($component) {
    $target = Join-Path $cache $component.file
    if (Test-Path -LiteralPath $target) {
        if ((Get-Sha256 $target) -eq $component.sha256) {
            return $target
        }
    }
    $partial = "$target.download"
    $downloadArgs = @('--proto', '=https', '--proto-redir', '=https', '--fail', '--location',
        '--silent', '--show-error', '--connect-timeout', '15', '--max-time', '300',
        '--speed-limit', '1024', '--speed-time', '20', '--output', $partial)
    try {
        & curl.exe @downloadArgs $component.url
        if ($LASTEXITCODE -ne 0) {
            & curl.exe @downloadArgs -H 'Accept: application/octet-stream' `
                -H 'X-GitHub-Api-Version: 2026-03-10' $component.apiUrl
        }
        if ($LASTEXITCODE -ne 0) { throw "Cannot download $($component.file)" }
        if ((Get-Sha256 $partial) -ne $component.sha256) {
            throw "SHA-256 mismatch for $($component.file)"
        }
        Move-Item -LiteralPath $partial -Destination $target -Force
        return $target
    } finally {
        if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial }
    }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
function Copy-ZipEntries($archive, $entries) {
    $zip = [System.IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($name in $entries.Keys) {
            $entry = $zip.GetEntry($name)
            if ($null -eq $entry) { throw "Missing checked archive entry $name" }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $entries[$name], $true)
        }
    } finally {
        $zip.Dispose()
    }
}

Copy-Item -LiteralPath (Get-VerifiedAsset $manifest.ytDlp) -Destination (Join-Path $runtime 'yt-dlp.exe') -Force
$ffmpeg = Get-VerifiedAsset $manifest.ffmpeg
$prefix = "ffmpeg-$($manifest.ffmpeg.version)-essentials_build"
Copy-ZipEntries $ffmpeg @{
    "$prefix/bin/ffmpeg.exe" = (Join-Path $runtime 'ffmpeg.exe')
    "$prefix/bin/ffprobe.exe" = (Join-Path $runtime 'ffprobe.exe')
    "$prefix/LICENSE" = (Join-Path $licenses 'FFmpeg-GPL.txt')
    "$prefix/README.txt" = (Join-Path $licenses 'FFmpeg-README.txt')
}
Copy-ZipEntries (Get-VerifiedAsset $manifest.deno) @{
    'deno.exe' = (Join-Path $runtime 'deno.exe')
}
$notices = @(
    @('https://raw.githubusercontent.com/yt-dlp/yt-dlp/2026.12.06/LICENSE','yt-dlp.txt'),
    @('https://raw.githubusercontent.com/denoland/deno/v2.9.9/LICENSE.md','Deno.txt')
)
foreach ($notice in $notices) {
    & curl.exe --proto '=https' --proto-redir '=https' --fail --location --silent --show-error --max-time 30 $notice[0] --output (Join-Path $licenses $notice[1])
    if ($LASTEXITCODE -ne 0) { throw "Cannot retrieve $($notice[1])" }
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'components.json') -Destination (Join-Path $runtime 'components.json') -Force
Write-Output "Verified runtime prepared in $runtime"
