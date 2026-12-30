# Local Media Service для агентов

Проект состоит из сервера на Rust и клиента Android TV. Для просмотра в браузере достаточно сервера. Для обычной установки Windows x64 используйте готовый ZIP. Для изменения каталога, плеера или транскодера достаточно пересобрать сервер. Сборка APK нужна при изменении нативного приложения.

[Управление и настройки](docs/usage.md) · [Релизы](https://github.com/hutler/LocalMediaService/releases) · [Сборка в CI](.github/workflows/build.yml)

## Установка на Windows из релиза

1. Уточните папку установки и папку с видео. Не открывайте по LAN профиль пользователя, весь диск или каталог исходников. Сервер работает без пароля и даёт доступ к видео во вложенных папках.
2. Скачайте из **одного** релиза `LocalMediaService-windows-x64.zip` и `SHA256SUMS.txt`. Если нужен отдельный APK, скачайте и `LocalMediaTV.apk`. Сверьте SHA-256 перед распаковкой. Пример для PowerShell 7 и авторизованного GitHub CLI создаёт новую папку в профиле пользователя.

```powershell
$ErrorActionPreference = 'Stop'
$repo = 'hutler/LocalMediaService'
$tag = gh release view --repo $repo --json tagName --jq .tagName
if ($LASTEXITCODE -ne 0 -or !$tag) { throw 'Не удалось определить релиз' }
$dir = Join-Path $HOME "LocalMediaService-$tag"
New-Item -ItemType Directory -Path $dir | Out-Null
$zip = 'LocalMediaService-windows-x64.zip'
gh release download $tag --repo $repo --dir $dir --pattern $zip --pattern SHA256SUMS.txt
if ($LASTEXITCODE -ne 0) { throw 'Ошибка загрузки' }
$archive = Join-Path $dir $zip
$hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
$sums = Get-Content -LiteralPath (Join-Path $dir 'SHA256SUMS.txt')
if ($sums -notcontains "$hash  $zip") { throw 'Ошибка проверки SHA-256' }
Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $dir 'app')
```

3. Для превью, глав, звука, субтитров и транскодирования нужен отдельный [FFmpeg](https://ffmpeg.org/download.html). Положите `ffmpeg.exe` рядом с EXE в `app` или укажите абсолютный путь к нему в `ffmpeg.path`. Проверьте выбранный бинарник командой `ffmpeg -version` с полным путём. Для программного кодирования нужна поддержка libx264 и AAC, для текстовых субтитров нужен WebVTT.
4. Запустите `app\LocalMediaService.exe`. В окне выберите папку и включите сервер. Проверьте `http://127.0.0.1:8080/` на ПК и адрес из окна сервера на ТВ. В Windows сворачивание отправляет приложение в трей, закрытие останавливает раздачу.
5. Для Android TV 7.0+ с актуальным System WebView откройте ссылку **Android TV · Скачать APK** в каталоге или перенесите проверенный APK через USB. Подтвердите установку на телевизоре. При обновлении сохраните данные приложения, чтобы не потерять историю.

## Сборка сервера из исходников

В существующем рабочем дереве проверьте `git status -sb`. Для новой копии выполните `git clone https://github.com/hutler/LocalMediaService.git` и перейдите в каталог `LocalMediaService`. Для воспроизведения релиза выберите его тег в новой копии. Все команды сборки выполняются из корня репозитория.

| Цель | Окружение |
| --- | --- |
| Windows x64 | Rust stable MSVC, Visual Studio Build Tools с рабочей нагрузкой «Разработка классических приложений на C++», Windows SDK. Проверьте `rustc -vV`, ожидается `x86_64-pc-windows-msvc`. |
| Ubuntu 24.04 x64 | Rust stable, `sudo apt-get install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-dev` после `sudo apt-get update`. Для графического запуска нужна поддержка индикаторов в панели. |
| macOS | Rust stable и Xcode Command Line Tools (`xcode-select --install`). Для сборки Intel на Apple Silicon добавьте `rustup target add x86_64-apple-darwin` и передайте Cargo `--target x86_64-apple-darwin`. |

```sh
rustup toolchain install stable --profile minimal
rustup component add rustfmt --toolchain stable
cargo +stable fmt --check
cargo +stable test --release --locked
cargo +stable build --release --locked
```

Cargo использует `Cargo.lock`. Добавляйте `--offline` к тестам и сборке, если зависимости уже есть в локальном кеше. При ошибке `--locked` проверьте изменения манифеста и lock-файла. Не обновляйте все зависимости ради пересборки. При первой сборке разрешите Cargo загрузить зависимости.

Исполняемый файл находится в `target/release/LocalMediaService.exe` на Windows и `target/release/LocalMediaService` на Unix. С флагом `--target` между `target` и `release` появляется каталог целевой платформы. CI проверяет Windows при push в main и pull request. Ручной запуск workflow дополнительно собирает Linux и macOS. Упаковка `.app` и локальная подпись описаны в workflow.

### Где менять функциональность

- `src/main.rs` задаёт CLI, настройки и поиск FFmpeg. `src/windows.rs` и `src/unix.rs` отвечают за интерфейс ОС.
- `src/server.rs` проверяет адрес клиента и Host. `src/catalog.rs` разрешает пути внутри медиатеки. `src/sidecar.rs` ищет файлы по имени уже проверенного видео. Не принимайте абсолютный путь к дорожке от клиента.
- `src/media.rs` запускает FFmpeg и кеширует результаты. `src/tracks.rs` разбирает метаданные. `src/monitor.rs` и `src/power.rs` отвечают за статистику и защиту от сна Windows.
- `index.html` и `Modules/` встраиваются в сервер. Зарегистрируйте статическое расширение в `src/extensions.rs`. Пример маршрута, клиентских обработчиков и CSS даёт модуль Tracks. После правок JS, CSS или HTML пересоберите EXE и откройте страницу заново. Node.js для сборки не требуется.
- `android/LocalMediaTV.apk` уже подписан и входит в Git. Сервер встраивает его при компиляции. `build.rs` берёт номер версии из `android/AndroidManifest.xml`.

### Как убрать экспериментальный режим Blades

Пользователь может отключить режим через фиолетовую вкладку **Настройки → Вернуть обычный каталог**. Для сборки без Blades удалите из массива `MODULES` в `src/extensions.rs` только блок `Module` с `name: "Blades"`. После этого файлы `Modules/Blades.js` и `Modules/Blades.css` можно удалить. Пересоберите сервер. Ключ `local-media.blades` и параметры с префиксом `local-media.blades.` на клиенте останутся без действия. Модуль Themes, веб-каталог и APK менять не нужно.

Проверьте, что при ранее включённом режиме открывается обычный каталог, палитра предлагает десять тем и нет кнопки Blades. При возврате модуля зарегистрируйте его после Themes, который передаёт контейнер для дополнительных настроек через событие `appearance` и принимает профиль оформления через `themeProfile`. Если профиль содержит `container`, модуль Themes переносит туда палитру и скрывает кнопку в шапке. При отключении режима верните обычный профиль через `themeProfile` со значением `null`. MonitorModule передаёт доступные варианты качества через `qualityOptions` и запрашивает сохранённую высоту через `defaultQuality`. Через `defaultBuffer` Blades передаёт желаемый размер буфера. В `/pulse` поле `buffer` задаёт секунды только для текущего сеанса через ПК. Ноль означает адаптивный режим. Если поле отсутствует, действует профиль сервера. Без Blades остаётся вариант «Как на сервере». Tracks сообщает список языков через `trackLanguages` и запрашивает предпочтения через `defaultTracks`. Series проверяет `manualAdvance` перед запуском таймера. Общие события `directory`, `catalogFocus` и `catalogKey` оставьте в клиенте.

### Проверка HDR

Модуль `Modules/Hdr.js` должен выполняться после Tracks и MonitorModule. Он учитывает дорожки и качество при выборе режима. Blades передаёт предпочтение через событие `defaultHdr`. Без Blades остаётся автоматический режим. Запустите `node --test tests/tracks.cjs tests/hdr.cjs`. Проверьте `/info` и `/summary` на размеченных PQ, HLG и 10-битном SDR. Для PQ и HLG проверьте `/stream` с FFmpeg, ожидается H.264 BT.709. Для HEVC HDR параметр `copy_hdr=true` должен сохранить кодек и цветовые метки. Проверьте ошибку воспроизведения оригинала и возврат в SDR. Включение HDR на дисплее проверяйте отдельно на телевизоре.

## Изолированная проверка

Запускайте тестовую копию с `--local` на свободном порту. Так сервер слушает только loopback и не участвует в автопоиске. Для синтетического теста ниже нужны PowerShell 7 и FFmpeg. Если FFmpeg отсутствует в PATH или называется иначе, укажите полный путь к нему в переменной окружения `FFMPEG_EXE` для этого примера. Команды создают собственный временный каталог и завершают только запущенный тестовый процесс.

```powershell
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path 'target/release/LocalMediaService.exe').Path
$ff = if ($env:FFMPEG_EXE) { (Resolve-Path -LiteralPath $env:FFMPEG_EXE).Path } else { (Get-Command ffmpeg.exe -ErrorAction Stop).Source }
$work = New-Item -ItemType Directory -Path (Join-Path (Resolve-Path 'target') ([guid]::NewGuid().ToString()))
$oldSettings = $env:LOCAL_MEDIA_SETTINGS
$proc = $null
try {
    $env:LOCAL_MEDIA_SETTINGS = $work.FullName
    $clip = Join-Path $work.FullName 'Show.S01E01.mp4'
    Set-Content -LiteralPath (Join-Path $work.FullName 'ffmpeg.path') -Value $ff -Encoding utf8NoBOM
    & $ff -nostdin -loglevel error -f lavfi -i 'testsrc2=s=320x180:r=15:d=4' -c:v libx264 $clip
    if ($LASTEXITCODE -ne 0) { throw 'Ошибка FFmpeg' }
    @('1','00:00:00,000 --> 00:00:03,000','Тест','') |
        Set-Content -Encoding utf8NoBOM (Join-Path $work.FullName 'Show.S01E01.ru.srt')
    $port = 39761
    if (Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue) { throw 'Порт занят' }
    $proc = Start-Process -FilePath $exe -ArgumentList "--local `"$($work.FullName)`" $port" -WindowStyle Hidden -PassThru
    $base = "http://127.0.0.1:$port"
    for ($i = 0; $i -lt 50; $i++) {
        if ($proc.HasExited) { throw 'Сервер завершился' }
        try { $null = Invoke-WebRequest "$base/" -NoProxy -TimeoutSec 2; break }
        catch { Start-Sleep -Milliseconds 100 }
    }
    $info = Invoke-RestMethod "$base/info?p=Show.S01E01.mp4" -NoProxy
    if ($info.subs.Count -ne 1 -or !$info.subs[0].external) { throw 'Нет внешней дорожки' }
    $text = Invoke-RestMethod "$base/captions?p=Show.S01E01.mp4&s=0" -NoProxy
    if ($text -notmatch 'WEBVTT' -or $text -notmatch 'Тест') { throw 'Ошибка субтитров' }
    (Invoke-WebRequest "$base/LocalMediaTV.apk" -Method Head -NoProxy).Headers['X-LocalMediaTV-Version']
} finally {
    if ($proc -and !$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
    $env:LOCAL_MEDIA_SETTINGS = $oldSettings
    "Тестовые файлы в $($work.FullName)"
}
```

Проверьте содержимое выведенного каталога и удалите созданные тестовые файлы. На Unix запустите `./target/release/LocalMediaService --local "/path/to/fixtures" 39761` и проверьте те же URL. Остановка в терминале выполняется через Ctrl+C.

Для проверки с пультом добавьте вторую серию с теми же метками языка, но другим порядком дорожек. Выберите субтитры до старта, проверьте текст, перемотку, переход к следующей серии и отключение через **Дорожки**. Отдельно проверьте отсутствие нужного языка и соседнюю серию с похожим номером. Подробнее о [схеме имён](docs/usage.md#сериалы-и-история-просмотра).

Проверьте язык по умолчанию в Blades на двух сериях с разным порядком звуковых дорожек. Для проверки приоритета выберите другой язык и отключите субтитры в карточке, запустите видео и откройте следующую серию. В режиме **По кнопке OK** подождите дольше пяти секунд и убедитесь, что следующая серия не началась без подтверждения. Сверьте вид каталога в шапке и в настройках.

Для проверки буфера откройте длинное видео через ПК в двух отдельных профилях браузера. Выберите в Blades 5 и 30 секунд. Проверьте цели обоих сеансов в статистике и изменение фактического запаса. В режиме **Как на сервере** цель должна следовать профилю ПК. Убедитесь, что при прямой передаче в статистике указано «Управляет браузер».

Для проверки качества используйте две серии в 1080p. В Blades сохраните **До 720p**, перезагрузите страницу и запустите первую серию. У обеих серий при автопереходе проверьте высоту 720 в плеере. Выйдите, выберите **До 1080p** в карточке и проверьте высоту 1080. После выхода в карточке снова должно быть **До 720p**, после отключения Blades — **Как на сервере**. Без FFmpeg выбор качества должен быть скрыт.

## Отдельная сборка Android TV

На Windows нужны PowerShell 7, JDK 17, Gradle 8.11.1, Android SDK Platform 35, Platform-Tools и Build Tools 35.0.0. Проверьте `JAVA_HOME`, `ANDROID_HOME` и `gradle.bat --version`. Если Gradle вне PATH, передайте `-Gradle C:\Gradle\bin\gradle.bat`. Сценарий `android/build.ps1` запускает `tests/UpdateSourceTest.java`, собирает релиз с R8 через Gradle, подписывает его через apksigner и проверяет подпись и лимит 8 МиБ. Для первой сборки нужен доступ к Google Maven, Maven Central и Gradle Plugin Portal. Сборка сервера использует готовый APK и не требует Gradle.

Код приложения расположен в `android/src/main/java`. Для проверки без ключа выполните `gradle.bat -p android assembleRelease` и `node --test tests/hdr.cjs tests/native.cjs tests/tracks.cjs`. Неподписанный APK из `android/build/outputs/apk/release` не встраивайте в сервер.

В Android TV 0.2.9+ приложение передаёт странице порт WebMessage с возможностями HDR. `Modules/NativePlayer.js` связывает команды веб-плеера с `NativePlayer.java`, а `LanSource.java` читает только `/file` и `/stream` с адреса выбранного сервера. Для прямого файла позиция задаётся в миллисекундах. Для потока через ПК смещение уже есть в параметре `t`, поэтому ExoPlayer начинает с нуля. Проверьте в статистике пометку ExoPlayer, оба режима, паузу, перемотку, переход между сериями и возврат после сворачивания. Для HDR дополнительно проверьте индикатор физического телевизора.

1. Для обновления увеличьте `versionCode` и измените `versionName` в `android/AndroidManifest.xml`. Сервер и клиент могут иметь разные версии.
2. Передайте через окружение `TV_STORE_PASS` из хранилища секретов. Сценарий ожидает одинаковый пароль для ключа и хранилища. Не печатайте пароль и не помещайте ключ в репозиторий. Для обновления существующего приложения нужен исходный ключ подписи.
3. Для пробной сборки укажите отдельный выходной файл. Пример предполагает, что `TV_KEYSTORE` и `TV_ALIAS` заданы для вашей подписи.

```powershell
./android/build.ps1 -KeyStore $env:TV_KEYSTORE -Alias $env:TV_ALIAS -Output ./target/LocalMediaTV-test.apk
```

4. Для выпуска используйте проверенный ключ и стандартный выходной путь `android/LocalMediaTV.apk`, опустив `-Output`. Проверьте версию APK командой `aapt2 dump badging android/LocalMediaTV.apk` из Build Tools. Пересоберите сервер, сравните SHA-256 скачанного `/LocalMediaTV.apk` с исходным APK и проверьте заголовки `X-LocalMediaTV-Code` и `X-LocalMediaTV-Version`. Не публикуйте сервер с манифестом, отличающимся от встроенного APK.

## Обновление установленного сервера

Сначала определите путь и PID запущенного экземпляра, порт и наличие просмотров. `GET /monitor` с самого ПК возвращает массив зрителей. Если обновление согласовано на паузе, дождитесь пустого массива или `state.paused == true` у **каждого** зрителя. Проверьте ещё раз перед остановкой. Ошибка запроса к работающему серверу не подтверждает паузу.

Сохраните предыдущий EXE для отката и замените его после штатного выхода из приложения. Не меняйте `folders.json`, `folder.txt`, `ffmpeg.path` и `playback.json`. В Windows `--start` включает раздачу сохранённых папок с окном, `--start-tray` запускает сервер в трее. Флажок автозапуска регистрирует EXE для текущего пользователя. При обновлении сохраняйте путь к EXE. Для запуска по LAN из терминала служит `LocalMediaService --serve "/path/to/videos" 8080`. Проверяйте доступность по loopback и по адресу из окна. При неудаче верните предыдущий бинарник. После успешной проверки удалите временную копию.

До первого изменения списка Windows читает прежний `folder.txt`. Затем `src/library.rs` хранит список в `folders.json`. Основная папка сохраняет маршруты, дополнительные используют первый сегмент `:lib:имя`. Разрешайте пути только через `catalog::resolve`. Для проверки окна с тестовыми папками задайте отдельный `LOCAL_MEDIA_SETTINGS` и свободный `LOCAL_MEDIA_LOOPBACK_PORT`. Флаг `--local` продолжает раздавать одну явно указанную папку.

| Симптом | Что проверить |
| --- | --- |
| На ПК работает, ТВ не видит сервер | Проверьте выбор адаптера, одну подсеть, доступ по TCP 8080 и автопоиск по UDP 40771. Режим `--local` доступен только на ПК. Попробуйте ручной ввод IPv4. |
| Нет превью или дорожек | Сервер ищет FFmpeg рядом с EXE, затем в `ffmpeg.path` и PATH. В macOS дополнительно проверяются каталоги Homebrew. Перезапустите сервер после смены пути. |
| Пропали настройки | Проверьте `LOCAL_MEDIA_SETTINGS`. По умолчанию каталог LocalMediaService находится в `%LOCALAPPDATA%`, `$XDG_CONFIG_HOME` или `~/.config` на Linux и `~/Library/Application Support` на macOS. Прогресс хранится на клиенте для адреса и порта. |
| Не работает аппаратное кодирование | Проверьте драйвер, `ffmpeg -encoders` и наличие NVENC или VideoToolbox для выбранной ОС. Сервер также поддерживает libx264. |

## Подготовка выпуска

Перед выпуском сверяйте версию пакета в `Cargo.toml` и `Cargo.lock` и значения `CFBundleVersion` и `CFBundleShortVersionString` в `packaging/Info.plist`. Для Windows упакуйте EXE, README и LICENSE по образцу CI. Приложите к релизу тот же APK, который встроен в EXE. Для `SHA256SUMS.txt` используйте строки из SHA-256, двух пробелов и имени файла без пути. Сравните хеши и размеры загруженных файлов, тег и SHA проверенного коммита. Сборка и публикация выполняются отдельно.
