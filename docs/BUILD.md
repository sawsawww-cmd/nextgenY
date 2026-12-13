# Сборка Windows x64

Требуются Node.js 22.12+ и npm, Rust с целью x86_64-pc-windows-msvc, Visual Studio C++ Build Tools, Windows SDK и WebView2. Версии среды разработки записаны в [ENVIRONMENT.md](ENVIRONMENT.md).

Из корня проекта соберите сетевой установщик для релиза:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\Build-Windows.ps1 -Online
powershell -ExecutionPolicy Bypass -File scripts\Stage-Windows-Sources.ps1
```

Сетевой установщик получает закреплённые версии движков с сайтов их разработчиков и проверяет SHA-256 перед установкой. Архив `nextgenY-Windows-sources.zip` содержит исходники этих версий, сведения о лицензиях и сценарии подготовки установщика. Полный код nextgenY доступен в архиве исходников релиза.

Для локальной автономной сборки запустите `scripts\Build-Windows.ps1 -Portable`. Сценарий подготовит установщик и переносимый ZIP в `artifacts`. Для разработки после `npm ci` и `Prepare-Components.ps1` запускайте `npm run tauri -- dev`.

Компоненты лежат в src-tauri/runtime внутри рабочего проекта и runtime рядом с exe установленного приложения. Для CI на этой ветке зафиксирован Rust 1.100.0. [Сборка Android](ANDROID.md)
