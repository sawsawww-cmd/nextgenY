# Changelog

## 0.1.2

- Added audio downloads and clips for individual Spotify, Yandex Music and Lane track links on Windows and Android. nextgenY uses public track metadata to find an available recording on SoundCloud or YouTube.
- Added the matched audio source and a link to check it on each downloadable track card. The Windows batch downloader now queues matched tracks and skips tracks without available audio.
- Updated the Android version code to 3 and retained the existing signing certificate.
- Packaged the Windows installer, both signed Android APKs, source archives and SHA-256 checksums.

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
