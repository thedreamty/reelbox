use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    Auto,
    En,
    Ru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    #[default]
    BestVideo,
    Video1080p,
    Video720p,
    Video480p,
    AudioMp3,
    AudioOpus,
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::BestVideo,
        Preset::Video1080p,
        Preset::Video720p,
        Preset::Video480p,
        Preset::AudioMp3,
        Preset::AudioOpus,
    ];

    pub fn is_audio(self) -> bool {
        matches!(self, Preset::AudioMp3 | Preset::AudioOpus)
    }

    pub fn id(self) -> &'static str {
        match self {
            Preset::BestVideo => "best",
            Preset::Video1080p => "1080p",
            Preset::Video720p => "720p",
            Preset::Video480p => "480p",
            Preset::AudioMp3 => "mp3",
            Preset::AudioOpus => "opus",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Preset::BestVideo => "MP4 / MKV",
            Preset::Video1080p => "Full HD",
            Preset::Video720p => "HD",
            Preset::Video480p => "SD",
            Preset::AudioMp3 => "MP3",
            Preset::AudioOpus => "Opus",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowserCookies {
    #[default]
    None,
    Firefox,
    Chrome,
    Chromium,
    Brave,
    Edge,
    Vivaldi,
    Opera,
}

impl BrowserCookies {
    pub const ALL: [BrowserCookies; 8] = [
        BrowserCookies::None,
        BrowserCookies::Firefox,
        BrowserCookies::Chrome,
        BrowserCookies::Chromium,
        BrowserCookies::Brave,
        BrowserCookies::Edge,
        BrowserCookies::Vivaldi,
        BrowserCookies::Opera,
    ];

    pub fn cli_arg(self) -> Option<&'static str> {
        match self {
            BrowserCookies::None => None,
            BrowserCookies::Firefox => Some("firefox"),
            BrowserCookies::Chrome => Some("chrome"),
            BrowserCookies::Chromium => Some("chromium"),
            BrowserCookies::Brave => Some("brave"),
            BrowserCookies::Edge => Some("edge"),
            BrowserCookies::Vivaldi => Some("vivaldi"),
            BrowserCookies::Opera => Some("opera"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BrowserCookies::None => "None",
            BrowserCookies::Firefox => "Firefox",
            BrowserCookies::Chrome => "Chrome",
            BrowserCookies::Chromium => "Chromium",
            BrowserCookies::Brave => "Brave",
            BrowserCookies::Edge => "Edge",
            BrowserCookies::Vivaldi => "Vivaldi",
            BrowserCookies::Opera => "Opera",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub extractor: Option<String>,
    pub is_playlist: bool,
    pub playlist_count: Option<u32>,
}

impl MediaInfo {
    pub fn formatted_duration(&self) -> Option<String> {
        let secs = self.duration_secs?;
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            Some(format!("{h}:{m:02}:{s:02}"))
        } else {
            Some(format!("{m}:{s:02}"))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    pub url: String,
    pub title_hint: Option<String>,
    pub preset: Preset,
    pub output_dir: PathBuf,
    pub filename_template: String,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub download_subtitles: bool,
    pub playlist_start: Option<u32>,
    pub playlist_end: Option<u32>,
    pub cookies_from_browser: BrowserCookies,
    pub proxy: Option<String>,
    /// Override max video height in pixels (e.g., 2160, 1440, 1080, 720, 480, 360).
    pub max_height: Option<u32>,
    /// Override max frame rate (e.g., 60, 30, 24).
    pub max_fps: Option<u32>,
    /// Override max total bitrate in Mbps (converted to kbps for yt-dlp `tbr<=`).
    pub max_bitrate_mbps: Option<u32>,
    /// Override merge output container ("mp4", "mkv", "webm").
    pub video_container: Option<String>,
    /// Override audio format ("mp3", "opus", "m4a", "flac", "wav").
    pub audio_format: Option<String>,
    /// Optional time section to download (e.g. "00:30-01:45").
    pub clip_range: Option<String>,
    /// Remove sponsor/intro/outro segments using SponsorBlock.
    pub sponsorblock_remove: bool,
    /// Subtitle language filter ("auto", "ru", "en", "all").
    pub subtitle_lang: String,
    /// Save subtitles as external .srt instead of embedding.
    pub subtitles_separate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Downloading,
    Processing,
    Completed,
    Failed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    pub fraction: f64,
    pub percent_text: String,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub status_hint: Option<String>,
    pub destination: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub preset: Preset,
    pub output_path: Option<PathBuf>,
    pub output_dir: PathBuf,
    pub finished_at_unix: u64,
}
