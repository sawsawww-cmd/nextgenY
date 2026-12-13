# Android third-party software

The nextgenY source, native process supervisor and original artwork use the MIT License. Android starts its media tools as separate processes with individual command-line arguments. `components.json` identifies the exact archives and their SHA-256 checksums.

| Component | Pinned source and licensing information |
| --- | --- |
| yt-dlp 2026.12.06 Unix distribution | Unlicense and the terms of the included components. [Release and source](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06) · [Upstream licensing notes](https://github.com/yt-dlp/yt-dlp/tree/2026.12.06#license) |
| CPython 3.14.11 | PSF license and dependency notices from the official Android embedding package. Android build scripts are included in CPython's source. [Python packages, checksums and source](https://www.python.org/downloads/release/python-31411/) · [CPython Android dependency builds](https://github.com/beeware/cpython-android-source-deps) |
| QuickJS 2025-04-26 | MIT. Built from the pinned upstream C source. The packaging script disables the interactive console. [QuickJS source](https://bellard.org/quickjs/quickjs-2025-04-26.tar.xz) |
| FFmpeg and FFprobe 7.1.5 | GPL-3.0-or-later as configured. Built by this project with x264, LAME and OpenSSL from the exact sources listed in `native/sources.tsv`. [Build script](native/build-ffmpeg.sh) · [Source URLs and SHA-256](native/sources.tsv) |
| x264, LAME and OpenSSL 3.5.10 | GPL, LGPL and Apache-2.0 respectively. The full accompanying notices are in the APK assets. [Source URLs and SHA-256](native/sources.tsv) |
| Mozilla CA bundle from certifi 2026.11.20 | MPL-2.0. [Certifi release and source](https://pypi.org/project/certifi/2026.11.20/) |
| jsoup 1.24.1 | MIT. [HTML parser source and license](https://jsoup.org/download) |
| Desugared Java library for Android 2.1.5 | GPL with the Classpath Exception and accompanying notices. [Source and license](https://github.com/google/desugar_jdk_libs/tree/73170c345e6a762fc6a1f0301bb15218850023ef) |

The `nextgenY-Android-sources.zip` release asset contains the source archives, compilation scripts, build configuration and checksums for the distributed FFmpeg and FFprobe executables. The release's source code download includes the application source.

The Spotify logo is used for attribution of track details. [Spotify Design & Branding Guidelines](https://developer.spotify.com/documentation/design)
