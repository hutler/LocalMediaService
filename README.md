<p align="center">
  <img src="https://raw.githubusercontent.com/hutler/LocalMediaService/main/.github/art/banner.webp" width="100%" alt="Local Media Service — пиксельная героиня с пультом и котом в домашнем кинотеатре">
</p>

<p align="center">
  <strong>Local Media Service</strong> — компактный медиасервер на Rust.<br>
  Выберите папку на ПК и смотрите видео по домашней сети в браузере или на Android TV.
</p>

<p align="center">
  <a href="https://github.com/hutler/LocalMediaService/releases/latest/download/LocalMediaService-windows-x64.zip"><img src="https://raw.githubusercontent.com/hutler/LocalMediaService/main/.github/art/windows.svg" alt="Скачать сервер для Windows x64 в ZIP"></a>
  <a href="https://github.com/hutler/LocalMediaService/releases/latest/download/LocalMediaTV.apk"><img src="https://raw.githubusercontent.com/hutler/LocalMediaService/main/.github/art/android.svg" alt="Скачать клиент Android TV в APK"></a>
</p>

<p align="center">
  <a href="https://github.com/hutler/LocalMediaService/releases/latest">Что нового</a> ·
  <a href="https://github.com/hutler/LocalMediaService/releases/latest/download/SHA256SUMS.txt">SHA-256</a> ·
  <a href="https://github.com/hutler/LocalMediaService/releases/tag/v0.2.0">Linux и macOS · v0.2.0</a>
</p>

## Возможности

- Дерево папок, плитки и список. Названия и обложки из метаданных, кадр из видео вместо отсутствующей обложки.
- Десять цветовых тем и экспериментальный режим Blades с боковыми вкладками. Включите Blades через палитру в верхней панели. На фиолетовой вкладке «Настройки» доступны качество видео, буфер при просмотре через ПК, языки озвучки и субтитров, переход между сериями, вид каталога и темы.
- [Плейлисты из папок](docs/usage.md#плейлисты-из-папок) для всех телевизоров или одного устройства. Семь вариантов порядка, повтор, кроссфейд звука и видео, редактирование очереди и продолжение просмотра.
- Управление пультом, главы, продолжение просмотра и отметки просмотренных серий.
- Автопереход к следующей серии с сохранением озвучки и субтитров.
- Встроенные и внешние дорожки. Для `Шоу.S01E01.mkv` положите рядом `Шоу.S01E01.ru.srt` или `Шоу.S01E01.ru.ac3`. Субтитры SRT, ASS, SSA и VTT также можно хранить в `Subs` или `Subtitles`. При разных именах озвучка и субтитры подбираются по номеру серии.
- Прямое воспроизведение или транскодирование на ПК до 720p, 1080p и 4K. Аппаратное ускорение, настройка буфера и статистика.
- Нативный ExoPlayer на Android TV с управлением через Blades. [HDR на телевизоре](docs/usage.md#hdr-на-телевизоре), распознавание PQ и HLG, передача оригинала и преобразование в SDR на ПК.
- Android TV находит сервер, предлагает обновления и [будит ПК по сети](docs/usage.md#пробуждение-пк-с-телевизора). В Windows доступны [несколько папок и автозапуск в трее](docs/usage.md#папки-и-автозапуск-в-windows), защита от сна при выборе и просмотре видео.

## Первый запуск

1. Распакуйте ZIP для Windows. Для превью, дорожек и транскодирования положите [ffmpeg.exe](https://ffmpeg.org/download.html) рядом с `LocalMediaService.exe`. Без FFmpeg доступно прямое воспроизведение совместимых видео.
2. Запустите `LocalMediaService.exe`, нажмите **Добавить…**, выберите одну или несколько папок и нажмите **Запустить сервер**.
3. Откройте адрес из окна сервера в браузере телевизора или установите **Local Media TV** со страницы медиатеки. При первом запуске приложения сверьте адрес с окном на ПК и выберите сервер. Выберите видео и нажмите **OK**.

> Сервер работает без пароля. Устройства в выбранной подсети могут смотреть и скачивать видео из открытой папки и её подпапок. Используйте доверенную домашнюю сеть и не открывайте порт в интернет.

[Руководство пользователя](https://github.com/hutler/LocalMediaService/blob/main/docs/usage.md) · [Установка и сборка для агентов](https://github.com/hutler/LocalMediaService/blob/main/AGENTS.md) · [MIT](LICENSE) · [Сообщить о проблеме](https://github.com/hutler/LocalMediaService/issues/new)
