# nextgenY

nextgenY downloads accessible media, cuts clips, extracts audio and images, and converts local files. Version 0.1.0 includes a Windows 10/11 x64 application and a native Android 10+ application. Both offer Russian and English interfaces.

Follow the project on Telegram at [@adbChanell](https://t.me/adbChanell).

![nextgenY in its dark theme](docs/screenshots/dark.png)

[Light theme](docs/screenshots/light.png) · [Android screenshot](docs/screenshots/android-home.png) · [Русский](README.ru.md)

## Install and use

Run **nextgenY-Setup.exe** and open **nextgenY** from the desktop or Start menu. The installer includes yt-dlp, FFmpeg, FFprobe, and Deno. It installs the WebView2 runtime if Windows needs it. To use the portable package, extract the whole archive before launching **nextgeny.exe**.

Paste a media URL or press Ctrl+O to open a local file. Select the output type, quality, filename and folder. The Downloads widget shows the current stage, transfer data and actions for the saved file. Use it only for media you have permission to download and process.

On an ARM64 Android phone, install **nextgenY-Android.apk**. Paste or share a link into nextgenY, or use the Android file picker. The app saves to **Downloads/nextgenY** by default. [Releases](https://github.com/sawsawww-cmd/nextgenY/releases) · [Android installation and build instructions](docs/ANDROID.md)

## Build

On Windows x64, install Rust, the MSVC C++ build tools, a Windows SDK, Node.js, npm, and WebView2. Run `powershell -ExecutionPolicy Bypass -File scripts\Build-Windows.ps1 -Portable` from the project root. See [build instructions](docs/BUILD.md) and [verification](docs/TESTING.md).

With JDK 17 and the Android SDK installed, run `powershell -ExecutionPolicy Bypass -File scripts\Build-Android.ps1` to prepare pinned engines and build the signed APKs. [SDK and signing details](docs/ANDROID.md) · [Android third-party notices](android/THIRD_PARTY_NOTICES.md)

## License

The application source and artwork are available under the [MIT License](LICENSE). Thanks to the maintainers of [Tauri](https://tauri.app), Svelte, SQLite, yt-dlp, FFmpeg, and Deno. [Third-party licenses and sources](THIRD_PARTY_NOTICES.md)
