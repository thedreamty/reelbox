# Reelbox

<p align="center">
  <img src="crates/app/data/io.github.thedreamty.Reelbox.svg" width="96" height="96" alt="Reelbox icon" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/YouTube-FF0000?style=for-the-badge&logo=youtube&logoColor=white" alt="YouTube" />
  <img src="https://img.shields.io/badge/Twitch-9146FF?style=for-the-badge&logo=twitch&logoColor=white" alt="Twitch" />
  <img src="https://img.shields.io/badge/TikTok-000000?style=for-the-badge&logo=tiktok&logoColor=white" alt="TikTok" />
  <img src="https://img.shields.io/badge/Instagram-E4405F?style=for-the-badge&logo=instagram&logoColor=white" alt="Instagram" />
  <img src="https://img.shields.io/badge/X-111111?style=for-the-badge&logo=x&logoColor=white" alt="X" />
  <img src="https://img.shields.io/badge/Reddit-FF4500?style=for-the-badge&logo=reddit&logoColor=white" alt="Reddit" />
  <img src="https://img.shields.io/badge/VK-0077FF?style=for-the-badge&logo=vk&logoColor=white" alt="VK" />
  <img src="https://img.shields.io/badge/SoundCloud-FF5500?style=for-the-badge&logo=soundcloud&logoColor=white" alt="SoundCloud" />
  <img src="https://img.shields.io/badge/Vimeo-1AB7EA?style=for-the-badge&logo=vimeo&logoColor=white" alt="Vimeo" />
  <img src="https://img.shields.io/badge/Bandcamp-629AA9?style=for-the-badge&logo=bandcamp&logoColor=white" alt="Bandcamp" />
  <img src="https://img.shields.io/badge/Bilibili-00A1D6?style=for-the-badge&logo=bilibili&logoColor=white" alt="Bilibili" />
  <img src="https://img.shields.io/badge/Telegram-26A5E4?style=for-the-badge&logo=telegram&logoColor=white" alt="Telegram" />
</p>

<p align="center">
  <em>+ 1 700+ other sites supported by yt-dlp (Rutube, Dzen, Kick, Dailymotion, Pinterest, direct links, and more)</em>
</p>

<details>
<summary>🇷🇺 Описание на русском</summary>

**Reelbox** — простое и удобное приложение для GNOME, которое помогает скачивать видео, аудио, субтитры и плейлисты с более чем 1 700 сайтов на базе `yt-dlp`.

### Поддерживаемые сервисы
YouTube (включая Shorts и плейлисты), Twitch, Kick, TikTok, Instagram, X (Twitter), Reddit, VK Видео, Rutube, Дзен, SoundCloud, Bandcamp, Vimeo, Dailymotion, Bilibili, Pinterest, публичные посты Telegram и прямые ссылки на видео/аудио.

### Возможности
- **Предпросмотр ссылки:** обложка, название, автор, длительность и число видео в плейлисте.
- **Удобный выбор формата:** сетка 3×2 (*Лучшее видео*, *1080p*, *720p*, *480p*, *Аудио MP3*, *Аудио Opus*).
- **Расширенные настройки:** макс. разрешение (до 4K), FPS, битрейт, контейнер (MP4/MKV/WebM), формат аудио (MP3/Opus/M4A/FLAC/WAV), выбор языка субтитров или сохранение в `.srt`.
- **Обрезка по времени:** скачивание нужного фрагмента (`ММ:СС` / `ЧЧ:ММ:СС`) с проверкой формата.
- **SponsorBlock:** автоматическое вырезание рекламы, интро и аутро.
- **Буфер обмена и Drag & Drop:** автоопределение ссылки в буфере и перетаскивание ссылок прямо в окно.
- **Очередь загрузок:** живой прогресс, этапы, скорость, оставшееся время, отмена (с автоочисткой `.part`), повтор, просмотр лога и уведомления GNOME.
- **История:** поиск, фильтры (*Все / Видео / Аудио*), быстрое открытие файла или папки, копирование ссылки и повторная загрузка.
- **Установка `yt-dlp` в один клик:** скачивание с прогресс-баром, логом, отменой и проверкой контрольной суммы, плюс тихая проверка обновлений.
- **Cookies и прокси:** поддержка cookies из браузера для закрытых или возрастных видео.
- **Языки:** русский и английский, плюс встроенное автообновление AppImage.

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

A clean native GNOME app for downloading videos, audio, subtitles, and playlists from over 1,700 websites using `yt-dlp`.

## Screenshots

<p align="center">
  <img src="docs/screenshots/download.png" width="48%" alt="Download view with 3x2 presets" />
  <img src="docs/screenshots/advanced.png" width="48%" alt="Advanced options" />
</p>
<p align="center">
  <img src="docs/screenshots/queue.png" width="60%" alt="Active download queue" />
</p>

## Supported Sites

YouTube (including Shorts & playlists), Twitch, Kick, TikTok, Instagram, X (Twitter), Reddit, VK, Rutube, Dzen, SoundCloud, Bandcamp, Vimeo, Dailymotion, Bilibili, Pinterest, public Telegram posts, and direct media URLs. *(Private or age-restricted videos may require browser cookies in Preferences.)*

## Features

- **Link preview** — see thumbnail, title, author, duration, and playlist count before downloading.
- **Quick presets (3×2)** — Best Video, 1080p, 720p, 480p, Audio MP3, and Audio Opus.
- **Advanced options** — max resolution (up to 4K), FPS, bitrate, container (MP4/MKV/WebM), audio format (MP3/Opus/M4A/FLAC/WAV), subtitle language, and separate `.srt` saving.
- **Time trimming** — download only the part you need (`MM:SS` or `HH:MM:SS`) with format validation.
- **SponsorBlock** — optionally remove sponsor segments, intros, and outros.
- **Clipboard & Drag & Drop** — detects copied links automatically and accepts links dragged into the window.
- **Download queue** — live progress bar, current stage, speed, remaining time, cancel (with automatic `.part` cleanup), retry, per-job log viewer, and desktop notifications.
- **History** — search, filter (All / Video / Audio), open file or folder, copy link, or download again.
- **Easy setup** — one-click `yt-dlp` install and update with live progress, log, cancel button, and checksum verification.
- **Cookies & proxy** — optionally reuse cookies from your browser or set a proxy.
- **Languages & updates** — English and Russian interface, plus built-in AppImage update checks.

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
