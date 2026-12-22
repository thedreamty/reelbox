# Reelbox

<details>
<summary>🇷🇺 Описание на русском</summary>

**Reelbox** — простое приложение для GNOME, которое помогает скачивать видео, аудио, субтитры и плейлисты с разных сайтов на базе `yt-dlp`.

### Возможности
- Предпросмотр ссылки: обложка, название, автор, длительность и число видео в плейлисте.
- Понятные пресеты качества: *Лучшее видео*, *1080p*, *720p*, *480p*, *Аудио MP3* и *Аудио Opus*.
- Очередь загрузок с прогрессом, скоростью, оставшимся временем, отменой и повтором.
- История скачиваний с быстрым открытием папки и повторной загрузкой.
- Установка и обновление `yt-dlp` прямо из приложения в один клик.
- Поддержка cookies из браузера, прокси и выбора диапазона для плейлистов.
- Английский и русский интерфейс.

### Установка

```bash
curl -fsSL https://raw.githubusercontent.com/thedreamty/reelbox/main/scripts/install.sh | bash
```

Из исходников:

```bash
git clone https://github.com/thedreamty/reelbox.git
cd reelbox
./scripts/install.sh --source
```

### Удаление

```bash
curl -fsSL https://raw.githubusercontent.com/thedreamty/reelbox/main/scripts/uninstall.sh | bash
```

Чтобы также удалить настройки и историю, добавьте `--purge`.

</details>

A clean native GNOME app for downloading videos, audio, subtitles, and playlists from hundreds of websites using `yt-dlp`.

## Features

- **Link preview** — see thumbnail, title, author, duration, and playlist count before downloading.
- **Simple presets** — Best Video, 1080p, 720p, 480p, Audio MP3, and Audio Opus.
- **Playlists & extras** — pick a playlist range, embed thumbnails and metadata, and download subtitles.
- **Download queue** — live progress, speed, remaining time, cancel, retry, and configurable simultaneous downloads.
- **History** — keep track of completed downloads, open their folder, or download again.
- **Easy setup** — automatic check for `yt-dlp` and `ffmpeg`, with one-click `yt-dlp` install and update.
- **Cookies & proxy** — optionally reuse cookies from your browser or set a proxy.
- **Languages** — English and Russian (automatic or selectable in Preferences).

## Install

Download the latest release automatically (x86_64 AppImage):

```bash
curl -fsSL https://raw.githubusercontent.com/thedreamty/reelbox/main/scripts/install.sh | bash
```

Or build from source:

```bash
git clone https://github.com/thedreamty/reelbox.git
cd reelbox
./scripts/install.sh --source
```

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/thedreamty/reelbox/main/scripts/uninstall.sh | bash
```

Pass `--purge` to remove saved settings and history as well.

## License

MIT — see [LICENSE](LICENSE).
