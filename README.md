# nextgenY

nextgenY downloads accessible media, cuts clips, extracts audio and images, and converts local files. Version 0.1.1 is available for Windows 10/11 x64 and Android 10+. Both apps offer Russian and English interfaces.

Follow the project on Telegram at [@adbChanell](https://t.me/adbChanell).

![nextgenY in its dark theme](docs/screenshots/dark.png)

[Light theme](docs/screenshots/light.png) · [Android screenshot](docs/screenshots/android-home.png) · [Русский](README.ru.md)

## What's new in 0.1.1

- Spotify track links show the title returned by Spotify oEmbed. The app also resolves Spotify short links that lead to a track.
- Yandex Music track links show the title and artist when the public page provides them. If the HTML response contains no track details, the app explains that and still lets you open the track in Yandex Music.
- Track results link to their respective services for playback. Saving audio and playing previews inside nextgenY are unavailable for these sources.
- The Android APKs use the same signing key as 0.1.0 and install as updates. The Windows installer downloads and verifies the pinned media engines during setup.

[Full changelog](CHANGELOG.md)

## Install and use

Run **nextgenY-Setup.exe** with an internet connection, then open **nextgenY** from the desktop or Start menu. Setup fetches yt-dlp, FFmpeg, FFprobe, Deno and, if needed, WebView2.

Paste a media URL or press Ctrl+O to open a local file. Select the output type, quality, filename and folder. The Downloads widget shows the current stage, transfer data and actions for the saved file. Use it only for media you have permission to download and process.

On an ARM64 Android phone, install **nextgenY-Android.apk**. Use **nextgenY-Android-x86_64.apk** for x86-64 devices and emulators. Paste or share a link into nextgenY, or use the Android file picker. The app saves to **Downloads/nextgenY** by default. [Android installation and build instructions](docs/ANDROID.md)

The release includes both APKs, the Windows installer, SHA-256 checksums, the app source and media engine source archives for both platforms. [Download v0.1.1](https://github.com/sawsawww-cmd/nextgenY/releases/tag/v0.1.1)

## Build

On Windows x64, install Rust, the MSVC C++ build tools, a Windows SDK, Node.js, npm, and WebView2. Run `powershell -ExecutionPolicy Bypass -File scripts\Build-Windows.ps1 -Online` from the project root to build the release installer. [Build instructions](docs/BUILD.md) · [Verification](docs/TESTING.md)

With JDK 17 and the Android SDK installed, run `powershell -ExecutionPolicy Bypass -File scripts\Build-Android.ps1` to prepare pinned engines and build the signed APKs. [SDK and signing details](docs/ANDROID.md) · [Android third-party notices](android/THIRD_PARTY_NOTICES.md)

## License

The application source and artwork are available under the [MIT License](LICENSE). Thanks to the maintainers of [Tauri](https://tauri.app), Svelte, SQLite, yt-dlp, FFmpeg, and Deno. [Third-party licenses and sources](THIRD_PARTY_NOTICES.md)
