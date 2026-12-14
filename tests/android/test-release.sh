#!/usr/bin/env bash
set -euo pipefail

sdk="${ANDROID_HOME:?Set ANDROID_HOME}"
export PATH="$sdk/platform-tools:$PATH"
tools="$sdk/build-tools/36.0.0"
platform="$sdk/platforms/android-36/android.jar"
android_code="android/app/src/main/java/io/nextgeny/android"
work=$(mktemp -d)
server=
cleanup() {
  if [[ -n "$server" ]]; then kill "$server" 2>/dev/null || true; fi
  adb reverse --remove tcp:18742 >/dev/null 2>&1 || true
  rm -rf -- "$work"
}
trap cleanup EXIT
mkdir -p "$work/classes" "$work/dex" "$work/fixtures"

curl --fail --silent --show-error --location --retry 2 --max-time 60 --proto '=https' --proto-redir '=https' \
  https://jsoup.org/packages/jsoup-1.24.1.jar -o "$work/jsoup.jar"
printf '%s  %s\n' fabbb4aaf7fb5340aed0613826ecd110427999d765d8e0367cedde2950d7097c "$work/jsoup.jar" | sha256sum --check
javac --release 17 -cp "$platform:$work/jsoup.jar" -d "$work/classes" tests/android/ReleaseSmoke.java \
  "$android_code"/{EngineRuntime,MediaEngine,MediaFailure,MediaRules,MusicTrack,OutputStore,ProcessRunner}.java
"$tools/d8" --min-api 29 --lib "$platform" --classpath "$work/classes" --output "$work/dex" \
  "$work/classes/io/nextgeny/android/ReleaseSmoke.class"
"$tools/aapt2" link -I "$platform" --manifest tests/android/AndroidManifest.xml -o "$work/test-unsigned.apk"
zip -q -j "$work/test-unsigned.apk" "$work/dex/classes.dex"
"$tools/zipalign" -f 4 "$work/test-unsigned.apk" "$work/test-aligned.apk"

# Use an ephemeral test key so the shipping APK private key stays on the release computer.
export NEXTGENY_TEST_KEY_PASS='disposable-test-only'
keytool -genkeypair -alias test -storetype PKCS12 -keystore "$work/test.p12" \
  -storepass:env NEXTGENY_TEST_KEY_PASS -keyalg RSA -validity 1 -dname 'CN=nextgenY emulator test'
"$tools/apksigner" verify "$1"
if [[ -n "${2:-}" ]]; then
  "$tools/apksigner" verify "$2"
  adb install "$2"
  before=$(adb shell dumpsys package io.nextgeny.android)
  adb install -r "$1"
  after=$(adb shell dumpsys package io.nextgeny.android)
  first_install=$(grep -m 1 -F 'firstInstallTime=' <<< "$before")
  grep -Fxq "$first_install" <<< "$after"
  before_version=$(grep -m 1 -F 'versionName=' <<< "$before")
  after_version=$(grep -m 1 -F 'versionName=' <<< "$after")
  before_code=$(grep -m 1 -oE 'versionCode=[0-9]+' <<< "$before")
  after_code=$(grep -m 1 -oE 'versionCode=[0-9]+' <<< "$after")
  (( ${after_code#versionCode=} > ${before_code#versionCode=} ))
  printf 'PASS signed APK upgrade\n%s %s\n%s %s\n' "$before_version" "$before_code" "$after_version" "$after_code"
  adb uninstall io.nextgeny.android
fi
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass env:NEXTGENY_TEST_KEY_PASS \
  --v4-signing-enabled false --out "$work/app.apk" "$1"
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass env:NEXTGENY_TEST_KEY_PASS \
  --v4-signing-enabled false --out "$work/test.apk" "$work/test-aligned.apk"

ffmpeg -v error -nostdin -f lavfi -i testsrc2=size=320x180:rate=24 \
  -f lavfi -i sine=frequency=880 -t 3 -c:v libx264 -c:a aac -movflags +faststart "$work/fixtures/video.mp4"
python3 -m http.server 18742 --bind 127.0.0.1 --directory "$work/fixtures" >"$work/server.log" 2>&1 &
server=$!
adb reverse tcp:18742 tcp:18742
adb install "$work/app.apk"
adb install "$work/test.apk"
output=$(adb shell am instrument -w -e source http://127.0.0.1:18742/video.mp4 \
  io.nextgeny.android.releasecheck/io.nextgeny.android.ReleaseSmoke)
printf '%s\n' "$output"
grep -Fxq 'PASS installed APK metadata, MP4, MP3, precise clip, JPEG, Android Downloads, catalog audio' <<< "$output"
