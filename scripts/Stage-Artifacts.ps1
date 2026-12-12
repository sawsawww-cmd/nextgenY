[CmdletBinding()]
param([switch] $Portable)
$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
$release = Join-Path $project 'src-tauri\target\release'
$artifacts = Join-Path $project 'artifacts'
$bundle = Join-Path $release 'bundle\nsis'
$installer = Get-ChildItem -LiteralPath $bundle -Filter '*-setup.exe' -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $installer) { throw 'Build the NSIS installer before staging artifacts.' }
New-Item -ItemType Directory -Path $artifacts -Force | Out-Null
$setup = Join-Path $artifacts 'nextgenY-Setup.exe'
Copy-Item -LiteralPath $installer.FullName -Destination $setup -Force
$ship = @($setup)
if ($Portable) {
    $archive = Join-Path $artifacts 'nextgenY-Portable-x64.zip'
    $work = Join-Path $artifacts 'nextgenY-Portable-x64'
    New-Item -ItemType Directory -Path $work -Force | Out-Null
    $files = @(
        (Join-Path $release 'nextgeny.exe'),
        (Join-Path $project 'src-tauri\runtime'),
        (Join-Path $project 'LICENSE'),
        (Join-Path $project 'THIRD_PARTY_NOTICES.md')
    )
    foreach ($file in $files) { Copy-Item -LiteralPath $file -Destination $work -Recurse -Force }
    Compress-Archive -LiteralPath $work -DestinationPath $archive -CompressionLevel Optimal -Force
    $ship += $archive
}
$checksums = foreach ($artifact in $ship) {
    $hash = Get-FileHash -LiteralPath $artifact -Algorithm SHA256
    '{0}  {1}' -f $hash.Hash.ToLowerInvariant(), (Split-Path -Leaf $artifact)
}
$checksums | Set-Content -LiteralPath (Join-Path $artifacts 'SHA256SUMS.txt') -Encoding ASCII
Get-Item -LiteralPath $ship | Select-Object FullName,Length
