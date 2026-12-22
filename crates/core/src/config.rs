use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::model::{BrowserCookies, HistoryEntry, Language, Preset};

pub const DEFAULT_TEMPLATE: &str = "%(title)s [%(id)s].%(ext)s";
pub const TEMPLATE_PRESETS: &[&str] = &[
    "%(title)s [%(id)s].%(ext)s",
    "%(title)s.%(ext)s",
    "%(uploader)s - %(title)s.%(ext)s",
    "%(playlist_index)02d - %(title)s.%(ext)s",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    pub download_dir: PathBuf,
    pub filename_template: String,
    pub last_preset: Preset,
    pub max_concurrent: u32,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub download_subtitles: bool,
    pub cookies_from_browser: BrowserCookies,
    pub proxy: String,
    pub custom_ytdlp_path: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::Auto,
            download_dir: default_download_dir(),
            filename_template: DEFAULT_TEMPLATE.to_string(),
            last_preset: Preset::BestVideo,
            max_concurrent: 2,
            embed_thumbnail: true,
            embed_metadata: true,
            download_subtitles: false,
            cookies_from_browser: BrowserCookies::None,
            proxy: String::new(),
            custom_ytdlp_path: None,
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("reelbox")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config").join("reelbox")
    } else {
        PathBuf::from(".reelbox")
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        PathBuf::from(xdg).join("reelbox")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("reelbox")
    } else {
        PathBuf::from(".reelbox-data")
    }
}

pub fn default_download_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        let p = PathBuf::from(xdg);
        if p.is_dir() {
            return p;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for name in ["Downloads", "Загрузки"] {
            let p = home.join(name);
            if p.is_dir() {
                return p;
            }
        }
        return home.join("Downloads");
    }
    PathBuf::from(".")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path();
        save_json_atomic(&path, self)
    }

    pub fn effective_template(&self) -> String {
        let t = self.filename_template.trim();
        if t.is_empty() {
            DEFAULT_TEMPLATE.to_string()
        } else {
            t.to_string()
        }
    }

    pub fn effective_proxy(&self) -> Option<String> {
        let p = self.proxy.trim();
        if p.is_empty() {
            None
        } else {
            Some(p.to_string())
        }
    }
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = history_path();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<HistoryEntry>>(&text) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_history(entries: &[HistoryEntry]) -> std::io::Result<()> {
    let path = history_path();
    save_json_atomic(&path, entries)
}

fn save_json_atomic<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
