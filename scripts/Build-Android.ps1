[CmdletBinding()]
param(
    [string] $SdkPath,
    [string] $MediaDirectory,
    [string] $Keystore,
    [string] $KeyAlias = 'nextgeny'
)

$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
$android = Join-Path $project 'android'
$artifacts = Join-Path $project 'artifacts'
$staging = Join-Path $project '.cache\android-release'
if (!$SdkPath) {
    $SdkPath = @($env:ANDROID_SDK_ROOT, $env:ANDROID_HOME,
        (Join-Path $env:LOCALAPPDATA 'Android\Sdk'), (Join-Path $env:USERPROFILE 'android-sdk')) |
        Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ 'ndk\28.2.13676358')) } |
        Select-Object -First 1
}
if (!$SdkPath) { throw 'Set ANDROID_HOME or pass -SdkPath to the SDK with Android NDK 28.2.13676358.' }
$env:ANDROID_HOME = (Resolve-Path -LiteralPath $SdkPath).Path
$env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
if (!$env:JAVA_HOME) {
    $env:JAVA_HOME = Split-Path -Parent (Split-Path -Parent (Get-Command javac.exe).Source)
}
$tools = Join-Path $env:ANDROID_HOME 'build-tools\36.0.0'
$apksigner = Join-Path $tools 'apksigner.bat'
$zipalign = Join-Path $tools 'zipalign.exe'
$keytool = Join-Path $env:JAVA_HOME 'bin\keytool.exe'
foreach ($tool in $apksigner, $zipalign, $keytool) {
    if (!(Test-Path -LiteralPath $tool -PathType Leaf)) { throw "Missing build dependency $tool" }
}

& (Join-Path $PSScriptRoot 'Prepare-Android-Engine.ps1') -MediaDirectory $MediaDirectory
& (Join-Path $android 'gradlew.bat') -p $android --no-daemon --console=plain :app:assembleRelease
if ($LASTEXITCODE) { throw 'Android build failed.' }

New-Item -ItemType Directory -Force -Path $artifacts, $staging | Out-Null
$previousPass = $env:NEXTGENY_ANDROID_SIGNING_PASS
try {
    if ($Keystore) {
        $Keystore = (Resolve-Path -LiteralPath $Keystore).Path
        if (!$env:NEXTGENY_ANDROID_SIGNING_PASS) {
            throw 'Set NEXTGENY_ANDROID_SIGNING_PASS to use the supplied signing key.'
        }
    } else {
        $signingDir = Join-Path $env:LOCALAPPDATA 'nextgenY\android-signing'
        $Keystore = Join-Path $signingDir 'nextgenY.p12'
        $credential = Join-Path $signingDir 'nextgenY.dpapi'
        New-Item -ItemType Directory -Force -Path $signingDir | Out-Null
        if (Test-Path -LiteralPath $credential) {
            $secure = Get-Content -LiteralPath $credential -Raw | ConvertTo-SecureString
            $env:NEXTGENY_ANDROID_SIGNING_PASS = [System.Net.NetworkCredential]::new('', $secure).Password
        } else {
            if (Test-Path -LiteralPath $Keystore) { throw "Signing key exists but the Windows credential is missing in $signingDir" }
            $random = New-Object byte[] 24
            $generator = [Security.Cryptography.RandomNumberGenerator]::Create()
            try { $generator.GetBytes($random) } finally { $generator.Dispose() }
            $env:NEXTGENY_ANDROID_SIGNING_PASS = [Convert]::ToBase64String($random)
            $secure = ConvertTo-SecureString -String $env:NEXTGENY_ANDROID_SIGNING_PASS -AsPlainText -Force
            ConvertFrom-SecureString -SecureString $secure | Set-Content -LiteralPath $credential -NoNewline -Encoding ASCII
        }
        $KeyAlias = 'nextgeny'
        if (!(Test-Path -LiteralPath $Keystore)) {
            & $keytool -genkeypair -storetype PKCS12 -keystore $Keystore -alias $KeyAlias `
                -storepass:env NEXTGENY_ANDROID_SIGNING_PASS -keyalg RSA -keysize 3072 -validity 10000 `
                -dname 'CN=nextgenY Android'
            if ($LASTEXITCODE) { throw 'Android signing key generation failed.' }
        }
    }

    $packages = [ordered]@{
        'arm64-v8a' = 'nextgenY-Android.apk'
        'x86_64' = 'nextgenY-Android-x86_64.apk'
    }
    foreach ($abi in $packages.Keys) {
        $unsigned = Join-Path $android "app\build\outputs\apk\release\app-$abi-release-unsigned.apk"
        $signed = Join-Path $staging $packages[$abi]
        & $apksigner sign --ks $Keystore --ks-key-alias $KeyAlias --ks-pass env:NEXTGENY_ANDROID_SIGNING_PASS `
            --v4-signing-enabled false --out $signed $unsigned
        if ($LASTEXITCODE) { throw "APK signing failed for $abi." }
        & $apksigner verify --verbose $signed
        if ($LASTEXITCODE) { throw "APK signature check failed for $abi." }
        & $zipalign -c -P 16 4 $signed
        if ($LASTEXITCODE) { throw "APK alignment check failed for $abi." }
    }

    $checksums = foreach ($name in $packages.Values) {
        $target = Join-Path $artifacts $name
        Move-Item -LiteralPath (Join-Path $staging $name) -Destination $target -Force
        "$((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant())  $name"
        Get-Item -LiteralPath $target | Select-Object FullName, Length | Out-Host
    }
    $checksums | Set-Content -LiteralPath (Join-Path $artifacts 'SHA256SUMS-Android.txt') -Encoding ASCII
} finally {
    $env:NEXTGENY_ANDROID_SIGNING_PASS = $previousPass
}
