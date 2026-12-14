[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $project '.cache\release-source'
$artifacts = Join-Path $project 'artifacts'
New-Item -ItemType Directory -Path $cache, $artifacts -Force | Out-Null

$components = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'components.json') | ConvertFrom-Json
$sources = @(
    @{
        file = "yt-dlp-$($components.ytDlp.version).tar.gz"
        url = "https://codeload.github.com/yt-dlp/yt-dlp/tar.gz/refs/tags/$($components.ytDlp.version)"
        sha256 = '65825784796e262e1d9e00b84918808df0d0df9653db62164856b634a0cf66e5'
    }
    @{
        file = 'ffmpeg-74e4393595.tar.gz'
        url = 'https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/74e4393595cf2b5857f0da925c4e0dd74ea306e5'
        sha256 = '4ae3618b0d38a14bb8f86a6b90de63c4b6b55d4de8e812a4900d07d2188b54de'
    }
    @{
        file = "deno-$($components.deno.version).tar.gz"
        url = "https://codeload.github.com/denoland/deno/tar.gz/refs/tags/v$($components.deno.version)"
        sha256 = 'c3793cf27de3963a7b27c1163bcea481bb74de83791cf367f69930f3cc4433af'
    }
    @{
        file = 'scraper-0.29.0.crate'
        url = 'https://static.crates.io/crates/scraper/scraper-0.29.0.crate'
        sha256 = '6844b5f49a5579f12ba4f89d9f7eec6d71889e4aa0bc7181821040ce66f08fff'
    }
    @{
        file = 'unicode-normalization-0.1.26.crate'
        url = 'https://static.crates.io/crates/unicode-normalization/unicode-normalization-0.1.26.crate'
        sha256 = '75cd3fb03d5288b3ba9a1ee103ac7e9cbb59f0b03d64f8ddfcc04dd42758a85d'
    }
)

Add-Type -AssemblyName System.IO.Compression,System.IO.Compression.FileSystem
$archive = Join-Path $artifacts 'nextgenY-Windows-sources.zip'
$partial = "$archive.partial"
if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial }
$zip = [System.IO.Compression.ZipFile]::Open($partial, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($source in $sources) {
        $file = Join-Path $cache $source.file
        if (!(Test-Path -LiteralPath $file) -or (Get-FileHash -LiteralPath $file).Hash -ne $source.sha256) {
            & curl.exe --fail --silent --show-error --location --retry 2 --connect-timeout 15 `
                --max-time 180 --proto '=https' --proto-redir '=https' $source.url --output $file
            if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $file).Hash -ne $source.sha256) {
                throw "Could not verify $($source.file)."
            }
        }
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, $file, "sources/$($source.file)", [System.IO.Compression.CompressionLevel]::NoCompression) | Out-Null
    }
    $files = @('LICENSE', 'THIRD_PARTY_NOTICES.md', 'docs/BUILD.md', 'package-lock.json', 'src-tauri/Cargo.lock',
        'src-tauri/tauri.online.conf.json', 'src-tauri/windows/online-runtime.nsh', 'scripts/components.json',
        'scripts/Prepare-Components.ps1', 'scripts/Install-Windows-Runtime.ps1', 'scripts/Build-Windows.ps1',
        'scripts/Stage-Artifacts.ps1', 'scripts/Stage-Windows-Sources.ps1')
    foreach ($name in $files) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $project $name), $name) | Out-Null
    }
    foreach ($license in Get-ChildItem -LiteralPath (Join-Path $project 'src-tauri\runtime\licenses') -File) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, $license.FullName, "engine-notices/$($license.Name)") | Out-Null
    }
} finally {
    $zip.Dispose()
}
Move-Item -LiteralPath $partial -Destination $archive -Force
Get-FileHash -LiteralPath $archive -Algorithm SHA256
