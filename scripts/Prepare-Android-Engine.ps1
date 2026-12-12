[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$env:PATHEXT='.COM;.EXE;.BAT;.CMD'
$project=Split-Path -Parent $PSScriptRoot
$android=Join-Path $project 'android'
$cache=Join-Path $project '.cache\android-artifacts'
$destination=Join-Path $android 'runtime'
$assets=Join-Path $destination 'assets'
$jni=Join-Path $destination 'jniLibs'
$manifest=Get-Content -LiteralPath (Join-Path $android 'components.json') -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $cache,$assets,$jni | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-VerifiedAsset($component) {
    $path = Join-Path $cache $component.file
    if ((Test-Path -LiteralPath $path) -and ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -eq $component.sha256)) {
        return $path
    }
    $partial="$path.download"
    & curl.exe --proto '=https' --proto-redir '=https' -fLSs --retry 2 --connect-timeout 20 --max-time 300 $component.url -o $partial
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $partial -Algorithm SHA256).Hash -ne $component.sha256) {
        throw "Download or checksum failed for $($component.file)"
    }
    Move-Item -LiteralPath $partial -Destination $path -Force
    return $path
}

function Export-NativeFiles($source, [string]$abi, [string]$folder, [string[]]$names) {
    $archive=[System.IO.Compression.ZipFile]::OpenRead($source)
    try {
        foreach($name in $names) {
            $archiveEntry=$archive.GetEntry("jni/$abi/$name")
            if($null -eq $archiveEntry){throw "Missing Android $abi/$name"}
            $target=Join-Path $folder $name
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($archiveEntry,$target,$true)
        }
    } finally { $archive.Dispose() }
}

function Get-ZipLinks($source) {
    $links=@{}
    $archive=[System.IO.Compression.ZipFile]::OpenRead($source)
    try {
        foreach($entry in $archive.Entries) {
            if((($entry.ExternalAttributes -shr 16) -band 61440) -ne 40960){continue}
            $reader=New-Object System.IO.StreamReader($entry.Open())
            try { $links[$entry.FullName]=$reader.ReadToEnd() }
            finally { $reader.Dispose() }
        }
    } finally { $archive.Dispose() }
    return $links
}

$sdk= if($env:ANDROID_SDK_ROOT){$env:ANDROID_SDK_ROOT} elseif($env:ANDROID_HOME){$env:ANDROID_HOME} else {Join-Path $env:LOCALAPPDATA 'Android\Sdk'}
$ndkBin=Join-Path $sdk "ndk\$($manifest.ndkVersion)\toolchains\llvm\prebuilt\windows-x86_64\bin"
$python=Get-VerifiedAsset $manifest.python
$ffmpeg=Get-VerifiedAsset $manifest.ffmpeg
Copy-Item -LiteralPath (Get-VerifiedAsset $manifest.ytDlp) -Destination (Join-Path $assets 'yt-dlp') -Force

foreach($target in @(
    @{Abi='arm64-v8a'; Triple='aarch64-linux-android'},
    @{Abi='x86_64'; Triple='x86_64-linux-android'}
)) {
    $abi=$target.Abi
    $folder=Join-Path $jni $abi
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Export-NativeFiles $python $abi $folder @('libpython.so','libpython.zip.so','libqjs.so')
    Export-NativeFiles $ffmpeg $abi $folder @('libffmpeg.so','libffmpeg.zip.so','libffprobe.so')
    $cxx = Join-Path (Split-Path -Parent $ndkBin) "sysroot\usr\lib\$($target.Triple)\libc++_shared.so"
    Copy-Item -LiteralPath $cxx -Destination (Join-Path $folder 'libc++_shared.so') -Force
    @{
        python=(Get-ZipLinks (Join-Path $folder 'libpython.zip.so'))
        ffmpeg=(Get-ZipLinks (Join-Path $folder 'libffmpeg.zip.so'))
    } | ConvertTo-Json -Depth 4 -Compress | Set-Content -LiteralPath (Join-Path $assets "links-$abi.json") -Encoding ASCII

    $compiler=Join-Path $ndkBin "$($target.Triple)29-clang.cmd"
    if(-not (Test-Path -LiteralPath $compiler)){throw "The Android NDK $($manifest.ndkVersion) is required."}
    $runner=Join-Path $folder 'libnextgeny_runner.so'
    & $compiler -Os -fPIE -pie '-Wl,-z,max-page-size=16384' -Wall -Wextra -Werror (Join-Path $android 'native\runner.c') -o $runner
    if($LASTEXITCODE){throw "Cannot compile the process supervisor for $abi"}
}
Copy-Item -LiteralPath (Join-Path $android 'components.json') -Destination (Join-Path $assets 'components.json') -Force
Copy-Item -LiteralPath (Join-Path $android 'THIRD_PARTY_NOTICES.md') -Destination $assets -Force
Copy-Item -LiteralPath (Join-Path $project 'LICENSE') -Destination $assets -Force
Copy-Item -LiteralPath (Join-Path $sdk "ndk\$($manifest.ndkVersion)\NOTICE") -Destination (Join-Path $assets 'NDK-NOTICE') -Force
"Prepared Android ARM64 and x86-64 multimedia tools."
