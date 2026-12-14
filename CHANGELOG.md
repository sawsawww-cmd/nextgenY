# Changelog

## 0.1.4

- Restore audio downloads and clips from matched recordings for Yandex Music and Lane links on Windows and Android. The track card shows the actual audio source.
- Match Cyrillic and romanized artist credits. For Lane shares linked to a matching Spotify entry, use the track duration to distinguish full recordings from edited versions.
- Try a title-only search when a track search with the artist name misses. Recognize Unicode and romanized spelling variants, official lyric videos, and visualizers that match the track metadata.
- Increased the Android version code to 7 and kept the existing signing certificate.

## 0.1.3

- Added **Other versions** to Spotify, Yandex Music and Lane track cards on Windows and Android. Search for up to three other recordings and check each title, source and duration before opening it or choosing it for a full download or clip.
- The app still picks a recording automatically. You can restore that choice after switching to a different version.
- Increased the Android version code to 4 and kept the existing signing certificate.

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
