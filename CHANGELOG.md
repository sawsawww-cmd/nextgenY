# Changelog

## 0.1.1

- Added Spotify track details through the official oEmbed API, including short links to tracks, on Windows and Android.
- Added track titles and artists from Yandex Music’s public HTML metadata. The app now shows a link to the service even if the page has no track details.
- Added a track details card and service link in both languages. Music catalog links have no download controls and are skipped in Windows batch downloads.
- Increased the Android version code to 2 and kept the 0.1.0 signing certificate. The release check installs the new signed APK over 0.1.0 on an Android emulator.
- Added a Windows release build option for the installer that fetches and verifies pinned engines from their publishers. The release includes SHA-256 checksums and upstream engine source archives for Windows and Android.

## 0.1.0 — initial Windows build

- Added URL analysis, local probing and video, audio, image, clip and subtitle jobs.
- Added native folder and file dialogs, queue, history, presets, settings, language selection and three theme modes.
- Added a Windows x64 installer pipeline with pinned media executables and checksums.
