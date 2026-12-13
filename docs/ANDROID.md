# nextgenY для Android

Версия 0.1.3 рассчитана на Android 10 и новее. `nextgenY-Android.apk` предназначен для телефонов ARM64. Для x86-64 используется `nextgenY-Android-x86_64.apk`. Оба APK подписаны ключом от 0.1.0. В релизе есть SHA-256 для проверки файлов.

Вставьте ссылку, откройте медиафайл телефона или отправьте ссылку в nextgenY через «Поделиться». После анализа можно выбрать видео MP4 или MKV, аудио MP3, M4A или FLAC, превью, кадр или точный фрагмент. Набор режимов зависит от источника. Готовые файлы доступны во вкладке «Файлы». Папка по умолчанию — **Загрузки / nextgenY**. Через настройки можно выбрать другую папку системным диалогом. [Android MediaStore](https://developer.android.com/training/data-storage/shared/media)

По ссылкам на отдельные треки Spotify, Яндекс Музыки и Lane приложение ищет подходящую запись на SoundCloud и YouTube. Нажмите **Другие версии**, чтобы увидеть до трёх дополнительных записей с названием, источником и длительностью. Кнопка **Открыть** ведёт к записи в сервисе, а **Выбрать** меняет источник для скачивания. Если запись доступна, можно сохранить весь трек или фрагмент в MP3, M4A или FLAC.

В приложении одновременно выполняется одна операция. Её можно отменить во время скачивания или преобразования. Обработку стоит держать открытой до сохранения файла. Очередь, возобновление после закрытия процесса, плейлисты и субтитры доступны в настольной версии. Поддержка iOS в эту сборку не входит.

## Проверка на телефоне

ARM64-сборка установлена на физический телефон с Android 17. Через интерфейс проверены системное действие «Поделиться», обе темы и подпись `@adbChanell` на главном экране и внизу настроек. Сгенерированный тестовый ролик скачан в MP4, из исходника извлечён MP3. Оба результата проверены через FFprobe и отображаются во вкладке «Файлы».

У старого адреса примера MDN возникла ошибка DNS. Движок на том же телефоне получил MP4 по новому адресу с проверкой сертификата. [Действующий пример MDN](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/video#try_it)

[Главный экран](screenshots/android-home.png) · [Настройки](screenshots/android-settings.png)

## Сборка на Windows

Установите JDK 17, Python 3.12 или новее, Android SDK Platform 36, Build-Tools 36.0.0, Platform-Tools и NDK 28.2.13676358. Укажите путь к SDK в `ANDROID_HOME` или передайте `-SdkPath`.

Сначала соберите FFmpeg для нужных ABI на Linux или в GitHub Actions через workflow **Android native media**. Для локальной сборки задайте путь к Linux NDK 28.2.13676358 в `ANDROID_NDK_ROOT`.

```bash
bash android/native/build-ffmpeg.sh arm64-v8a .cache/android-media/arm64-v8a
bash android/native/build-ffmpeg.sh x86_64 .cache/android-media/x86_64
```

Если использовали GitHub Actions, распакуйте артефакты двух задач в соответствующие каталоги ABI. На Windows из корня проекта запустите сборку APK.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\Build-Android.ps1
```

Сценарий проверяет архивы движков по SHA-256, собирает два APK и проверяет подпись и выравнивание обоих файлов. По умолчанию он сохраняет ключ и пароль, защищённый Windows DPAPI, в `%LOCALAPPDATA%\nextgenY\android-signing`. Для обновлений используйте тот же ключ. Для своего хранилища передайте `-Keystore` и `-KeyAlias`, установив пароль в `NEXTGENY_ANDROID_SIGNING_PASS` для процесса сборки. [Android apksigner](https://developer.android.com/tools/apksigner)

Для проверок чистого Java-кода после подготовки компонентов запустите `android\gradlew.bat -p android :app:testDebugUnitTest`. Четыре теста покрывают допустимые URL, селекторы качества, Unicode-имена, таймкоды и классификацию сетевых ошибок. На Windows с кириллицей в пути к пользовательскому кэшу Gradle может не найти класс запуска тестов. В этой среде все четыре теста прошли при прямом запуске JUnit с собранными классами.

В APK включены yt-dlp, FFmpeg, FFprobe, CPython и QuickJS. Сборка проверяет SHA-256 архивов. Для выпуска создайте комплект исходников командой `python scripts/Stage-Android-Sources.py --media-dir .cache/android-media`. [Сторонние компоненты Android](../android/THIRD_PARTY_NOTICES.md) · [Выпуск](RELEASE.md)
