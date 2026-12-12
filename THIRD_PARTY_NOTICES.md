# Third-party software

The MIT license covers the nextgenY source and original artwork. The Windows package carries separate executables in its runtime directory. Each is invoked through a documented command-line interface.

| Component | Version | License and corresponding upstream material |
| --- | --- | --- |
| yt-dlp Windows executable | 2026.12.06 | The yt-dlp project uses the Unlicense. The standalone executable includes components with their own terms and upstream describes the resulting executable as GPLv3+. See the [release, checksums and source](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06) and the [upstream license notes](https://github.com/yt-dlp/yt-dlp/tree/2026.12.06#license). |
| FFmpeg and FFprobe, Gyan Essentials build | 9.1 | GPL-3.0-or-later build as configured with GPL and version 3 code. See the [exact binary release](https://github.com/GyanD/codexffmpeg/releases/tag/9.1), [FFmpeg 9.1 source](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), and [Gyan build and external-library information](https://www.gyan.dev/ffmpeg/builds/#libraries). The upstream package license is shipped with the runtime. For redistribution, retain the license, exact build configuration and the complete corresponding sources of the actual binary build and its linked components. |
| Deno | 2.9.9 | MIT and licenses of bundled dependencies. See the [tagged source and dependencies](https://github.com/denoland/deno/tree/v2.9.9). |
| Tauri and Tauri plugins | Cargo.lock | MIT / Apache-2.0. [Tauri source and licenses](https://github.com/tauri-apps/tauri). |
| Svelte, Vite and TypeScript | package-lock.json | Svelte and Vite are MIT. TypeScript is Apache-2.0 and used at build time. |
| SQLite | bundled by libsqlite3-sys | [Public domain](https://sqlite.org/copyright.html). |
| Microsoft Edge WebView2 | system Evergreen runtime | Microsoft terms. The runtime is a Windows system dependency detected by the installer. |
| Segoe UI Variable / Segoe UI | installed by Windows | System fonts. The project distributes no font files. |
