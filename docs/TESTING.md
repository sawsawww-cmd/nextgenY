# Тестирование

Детерминированные тесты работают с локальными синтетическими файлами. Сначала подготовьте двигатели через scripts/Prepare-Components.ps1.

```powershell
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

Интеграционные тесты создают H.264 + AAC через FFmpeg, обрабатывают этот файл локально и через HTTP, проверяют результаты FFprobe и сохраняют изображение без преобразования. Отдельный тест отменяет реальный долгий процесс. Подключение к общедоступным площадкам проверяется отдельно.

Desktop-тест открывает производственную сборку в WebView2 и использует Playwright через временный локальный CDP. Команда запуска приведена в scripts/Test-Desktop.mjs. Движок, процессы и IPC работают с реальными данными. Проверка на отдельной ОС или другом аппаратном энкодере фиксируется отдельно от локальной.

```powershell
npm run test:desktop
$env:NEXTGENY_TEST_NATIVE_DIALOG = '1'
$env:NEXTGENY_TEST_RECOVERY = '1'
$env:NEXTGENY_TEST_MUSIC = '1'
$env:NEXTGENY_MEASURE_WORKLOAD = '1'
$env:NEXTGENY_PUBLIC_URL = 'https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4'
npm run test:desktop -- "$env:LOCALAPPDATA\Programs\nextgenY\nextgeny.exe"
```

Переменные включают нативный выбор папки, восстановление очереди после остановки приложения, проверки публичных ссылок Spotify и Яндекс Музыки и скачивание открытого тестового ролика. Для Яндекс Музыки проверяются HTML со сведениями о треке и HTML без них. Пользовательская сборка запускается из готового EXE. [Playwright и WebView2](https://playwright.dev/docs/webview2)
