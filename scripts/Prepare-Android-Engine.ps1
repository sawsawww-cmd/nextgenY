[CmdletBinding()]
param([string] $MediaDirectory)

$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
if (!$MediaDirectory) { $MediaDirectory = Join-Path $project '.cache\android-media' }
$sdk = if ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { $env:ANDROID_HOME }
if (!$sdk) { throw 'Set ANDROID_HOME to the Android SDK directory.' }
& python.exe (Join-Path $PSScriptRoot 'package-android-engines.py') --sdk $sdk --media-dir $MediaDirectory
if ($LASTEXITCODE) { throw 'Android engine preparation failed.' }
'Prepared the Android media engines for ARM64 and x86-64.'
