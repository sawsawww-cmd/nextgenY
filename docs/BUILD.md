# Сборка Windows x64

Требуются Node.js 22.12+ и npm, Rust с целью x86_64-pc-windows-msvc, Visual Studio C++ Build Tools, Windows SDK и WebView2. Версии среды разработки записаны в [ENVIRONMENT.md](ENVIRONMENT.md).

Из корня проекта:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\Build-Windows.ps1 -Portable
```

Сценарий проверяет SHA-256 архивов мультимедийных компонентов, устанавливает зависимости по lock-файлам, собирает frontend и Rust, запускает упаковку NSIS и записывает артефакты в artifacts. Для разработки после npm ci и Prepare-Components.ps1 запускайте npm run tauri -- dev.

Компоненты лежат в src-tauri/runtime внутри рабочего проекта и runtime рядом с exe установленного приложения. Для CI на этой ветке зафиксирован Rust 1.100.0. [Сборка Android](ANDROID.md)
