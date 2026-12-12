# Android third-party software

The nextgenY source, native process supervisor and original artwork use the MIT License. Android starts its media tools as separate processes with individual command-line arguments. `components.json` identifies the exact archives and their SHA-256 checksums.

| Component | Pinned source and licensing information |
| --- | --- |
| yt-dlp 2026.12.06 Unix distribution | Unlicense and the terms of the included components. [Release and source](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06) · [Upstream licensing notes](https://github.com/yt-dlp/yt-dlp/tree/2026.12.06#license) |
| Python 3.12 and QuickJS 2025-04-26 executables and supporting libraries | PSF, MIT, and dependency terms. Exact binary archive is `library-0.18.1.aar`. [Tagged upstream source](https://github.com/yausername/youtubedl-android/tree/0.18.1) · [Upstream Python build recipe](https://github.com/yausername/youtubedl-android/blob/0.18.1/BUILD_PYTHON.md) · [QuickJS](https://bellard.org/quickjs/) |
| FFmpeg and FFprobe with encoders and dependencies | GPL-enabled FFmpeg build. Exact binary archive is `ffmpeg-0.18.1.aar`. [Upstream archive](https://central.sonatype.com/artifact/io.github.junkfood02.youtubedl-android/ffmpeg/0.18.1) · [Upstream FFmpeg build recipe](https://github.com/yausername/youtubedl-android/blob/0.18.1/BUILD_FFMPEG.md) · [FFmpeg source releases](https://ffmpeg.org/releases/) |
| `libc++_shared.so`, Android NDK 28.2.13676358 | Apache-2.0 with LLVM exceptions and other terms in the bundled `NDK-NOTICE`. [LLVM libc++ source and license](https://github.com/llvm/llvm-project/tree/main/libcxx) |

Before public APK redistribution, accompany the actual FFmpeg and Python archives and their linked components with the applicable licenses and complete corresponding source as required by their terms. The upstream build recipes use Termux packages. Match the package revisions, build configuration, and patches to the exact Android binaries. [Termux build recipes and patches](https://github.com/termux/termux-packages)
