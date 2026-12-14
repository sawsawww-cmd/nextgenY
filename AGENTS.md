# nextgenY

Use Context7 MCP for current library, framework, SDK, API and CLI documentation. Resolve the official library ID first, then query separately for each concept. Use the exact ID supplied by the user when present. Cross-check multimedia flags against the pinned upstream release.

Tauri 2 hosts the Svelte 5 frontend. The frontend uses the typed commands and event adapters under src/lib. Rust modules in src-tauri/src own source validation, process management, probing, processing, storage and queue state.

- Run component preparation with `./scripts/Prepare-Components.ps1`.
- Run `npm ci`, `npm run lint`, `npm test` and `npm run build` for the frontend.
- Run `cargo fmt --manifest-path src-tauri/Cargo.toml --check`, `cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings` and `cargo test --manifest-path src-tauri/Cargo.toml --locked` for Rust.
- Build Windows with `./scripts/Build-Windows.ps1`; specify `-Portable` to build the ZIP too.
- Update both language dictionaries for visible UI text. Keep native window behavior and keyboard focus. Use the existing design tokens and test the actual WebView2 rendering.
- Display engine-reported metadata and progress. A new control must reach its actual application code path.
- Pass allowlisted arguments as separate values. Keep engine binaries versioned, verified and isolated from user data. Review changes to IPC permissions, source validation and output publication.
- Keep child work outside the UI thread. Bound parsing, network retries, cache sizes and concurrent encoder counts. Stop the process tree on cancellation.
- Test media processing using generated or appropriately licensed fixtures. Include the build and installation steps in release verification.
- Support audio downloads and clips from individual Spotify, Yandex Music, and Lane share links when a full public recording matches. Verify the title, artist, and available duration, accounting for Cyrillic and romanized credits. Show the actual audio host and keep the original service link available.
- Before publishing a GitHub release, reproduce reported issues with the supplied links and verify the fix in the release builds. Publish a Windows x64 installer, signed Android APKs for ARM64 phones and x86-64 emulators, the application source archive, both platforms' bundled-component source archives, and SHA-256 checksums. Verify the APK upgrade from the previous release.
