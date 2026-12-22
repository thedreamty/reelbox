use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;

use crate::error::{Error, Result};
use crate::model::{BrowserCookies, DownloadRequest, MediaInfo, Preset, ProgressUpdate};

const PROGRESS_TEMPLATE: &str =
    "download:REELBOX|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.status)s";

pub fn normalize_url(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidUrl("empty URL".to_string()));
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(Error::InvalidUrl(
            "URL must start with http:// or https://".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn build_metadata_args(url: &str, cookies: BrowserCookies, proxy: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
    ];
    if let Some(browser) = cookies.cli_arg() {
        args.push("--cookies-from-browser".to_string());
        args.push(browser.to_string());
    }
    if let Some(p) = proxy {
        if !p.trim().is_empty() {
            args.push("--proxy".to_string());
            args.push(p.trim().to_string());
        }
    }
    args.push("--".to_string());
    args.push(url.to_string());
    args
}

pub fn build_download_args(req: &DownloadRequest) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--no-warnings".to_string(),
        "--progress-template".to_string(),
        PROGRESS_TEMPLATE.to_string(),
        "--print".to_string(),
        "after_move:REELBOX_FILE|%(filepath)s".to_string(),
        "-P".to_string(),
        req.output_dir.to_string_lossy().to_string(),
        "-o".to_string(),
        req.filename_template.clone(),
    ];

    match req.preset {
        Preset::BestVideo => {
            args.push("-f".to_string());
            args.push("bv*+ba/b".to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4/mkv".to_string());
        }
        Preset::Video1080p => {
            args.push("-f".to_string());
            args.push("bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b".to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4/mkv".to_string());
        }
        Preset::Video720p => {
            args.push("-f".to_string());
            args.push("bv*[height<=720]+ba/b[height<=720]/bv*+ba/b".to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4/mkv".to_string());
        }
        Preset::Video480p => {
            args.push("-f".to_string());
            args.push("bv*[height<=480]+ba/b[height<=480]/bv*+ba/b".to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4/mkv".to_string());
        }
        Preset::AudioMp3 => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        Preset::AudioOpus => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("opus".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
    }

    if req.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    if req.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
    }
    if req.download_subtitles && !req.preset.is_audio() {
        args.push("--write-subs".to_string());
        args.push("--write-auto-subs".to_string());
        args.push("--sub-langs".to_string());
        args.push("en,ru,.*".to_string());
        args.push("--embed-subs".to_string());
    }

    if let Some(start) = req.playlist_start {
        args.push("--playlist-start".to_string());
        args.push(start.to_string());
    }
    if let Some(end) = req.playlist_end {
        args.push("--playlist-end".to_string());
        args.push(end.to_string());
    }

    if let Some(browser) = req.cookies_from_browser.cli_arg() {
        args.push("--cookies-from-browser".to_string());
        args.push(browser.to_string());
    }
    if let Some(ref p) = req.proxy {
        let p = p.trim();
        if !p.is_empty() {
            args.push("--proxy".to_string());
            args.push(p.to_string());
        }
    }

    args.push("--".to_string());
    args.push(req.url.clone());
    args
}

pub fn parse_metadata_json(url: &str, json_str: &str) -> Result<MediaInfo> {
    let val: serde_json::Value = serde_json::from_str(json_str)?;

    let is_playlist = val.get("_type").and_then(|v| v.as_str()) == Some("playlist")
        || val.get("entries").and_then(|v| v.as_array()).is_some();

    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(url)
        .to_string();

    let uploader = val
        .get("uploader")
        .or_else(|| val.get("channel"))
        .or_else(|| val.get("creator"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let duration_secs = val
        .get("duration")
        .and_then(|v| v.as_f64())
        .filter(|d| *d > 0.0)
        .map(|d| d.round() as u64);

    let thumbnail_url = val
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            val.get("entries")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|first| first.get("thumbnail"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        });

    let extractor = val
        .get("extractor_key")
        .or_else(|| val.get("extractor"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let playlist_count = if is_playlist {
        val.get("playlist_count")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                val.get("entries")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len() as u64)
            })
            .map(|n| n as u32)
    } else {
        None
    };

    Ok(MediaInfo {
        url: url.to_string(),
        title,
        uploader,
        duration_secs,
        thumbnail_url,
        extractor,
        is_playlist,
        playlist_count,
    })
}

pub enum LineEvent {
    Progress(ProgressUpdate),
    Destination(PathBuf),
    PostProcessing,
}

pub fn parse_output_line(line: &str) -> Option<LineEvent> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("REELBOX|") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() >= 7 {
            let pct_raw = parts[0].trim();
            let pct_num = pct_raw
                .trim_end_matches('%')
                .trim()
                .parse::<f64>()
                .ok()
                .map(|p| (p / 100.0).clamp(0.0, 1.0));
            let downloaded_bytes = parts[1].trim().parse::<u64>().ok();
            let total_bytes = parts[2]
                .trim()
                .parse::<u64>()
                .ok()
                .or_else(|| parts[3].trim().parse::<u64>().ok());
            let fraction = pct_num.or_else(|| match (downloaded_bytes, total_bytes) {
                (Some(d), Some(t)) if t > 0 => Some((d as f64 / t as f64).clamp(0.0, 1.0)),
                _ => None,
            })?;
            let speed = clean_field(parts[4]);
            let eta = clean_field(parts[5]);
            let status_hint = clean_field(parts[6]);
            return Some(LineEvent::Progress(ProgressUpdate {
                fraction,
                percent_text: if pct_raw == "NA" || pct_raw.is_empty() {
                    format!("{:.1}%", fraction * 100.0)
                } else {
                    pct_raw.to_string()
                },
                speed,
                eta,
                downloaded_bytes,
                total_bytes,
                status_hint,
                destination: None,
            }));
        }
    }
    if let Some(path) = trimmed.strip_prefix("REELBOX_FILE|") {
        let p = path.trim();
        if !p.is_empty() {
            return Some(LineEvent::Destination(PathBuf::from(p)));
        }
    }
    if trimmed.starts_with("[Merger]")
        || trimmed.starts_with("[ExtractAudio]")
        || trimmed.starts_with("[EmbedThumbnail]")
        || trimmed.starts_with("[Metadata]")
        || trimmed.starts_with("[EmbedSubtitle]")
    {
        return Some(LineEvent::PostProcessing);
    }
    None
}

fn clean_field(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s == "NA" || s == "Unknown" || s == "None" {
        None
    } else {
        Some(s.to_string())
    }
}

pub async fn fetch_metadata(
    ytdlp_bin: &Path,
    url: &str,
    cookies: BrowserCookies,
    proxy: Option<&str>,
) -> Result<MediaInfo> {
    let url = normalize_url(url)?;
    let args = build_metadata_args(&url, cookies, proxy);
    let out = Command::new(ytdlp_bin)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(Error::Process(if err.is_empty() {
            format!("yt-dlp exited with {}", out.status)
        } else {
            err.lines().last().unwrap_or(&err).to_string()
        }));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_metadata_json(&url, &stdout)
}

pub async fn run_download<F>(
    ytdlp_bin: &Path,
    req: &DownloadRequest,
    mut cancel_rx: watch::Receiver<bool>,
    mut on_event: F,
) -> Result<Option<PathBuf>>
where
    F: FnMut(LineEvent) + Send,
{
    tokio::fs::create_dir_all(&req.output_dir).await?;

    let args = build_download_args(req);
    let mut child = Command::new(ytdlp_bin)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Other("failed to capture stdout".to_string()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| Error::Other("failed to capture stderr".to_string()))?;

    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut last_err = String::new();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                last_err = trimmed.to_string();
            }
        }
        last_err
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut final_file: Option<PathBuf> = None;

    loop {
        tokio::select! {
            changed = cancel_rx.changed() => {
                if changed.is_ok() && *cancel_rx.borrow() {
                    let _ = child.kill().await;
                    let _ = stderr_task.await;
                    return Err(Error::Canceled);
                }
            }
            next = lines.next_line() => {
                match next {
                    Ok(Some(line)) => {
                        if let Some(ev) = parse_output_line(&line) {
                            if let LineEvent::Destination(ref p) = ev {
                                final_file = Some(p.clone());
                            }
                            on_event(ev);
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        let _ = child.kill().await;
                        let _ = stderr_task.await;
                        return Err(Error::Io(e));
                    }
                }
            }
        }
    }

    let status = child.wait().await?;
    let last_err = stderr_task.await.unwrap_or_default();

    if !status.success() {
        return Err(Error::Process(if last_err.is_empty() {
            format!("yt-dlp exited with {status}")
        } else {
            last_err
        }));
    }

    Ok(final_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url() {
        assert!(normalize_url("").is_err());
        assert!(normalize_url("not-a-url").is_err());
        assert_eq!(
            normalize_url("  https://example.com/watch?v=1  ").unwrap(),
            "https://example.com/watch?v=1"
        );
    }

    #[test]
    fn test_parse_metadata_single_video() {
        let json = r#"{
            "title": "Sample Video",
            "uploader": "Dreamty",
            "duration": 185.4,
            "thumbnail": "https://img.example.com/1.jpg",
            "extractor_key": "Youtube"
        }"#;
        let info = parse_metadata_json("https://example.com/v", json).unwrap();
        assert_eq!(info.title, "Sample Video");
        assert_eq!(info.uploader.as_deref(), Some("Dreamty"));
        assert_eq!(info.duration_secs, Some(185));
        assert_eq!(info.formatted_duration().as_deref(), Some("3:05"));
        assert!(!info.is_playlist);
    }

    #[test]
    fn test_parse_metadata_playlist() {
        let json = r#"{
            "_type": "playlist",
            "title": "Mix",
            "playlist_count": 12,
            "entries": [{"thumbnail": "https://img.example.com/t.jpg"}]
        }"#;
        let info = parse_metadata_json("https://example.com/p", json).unwrap();
        assert!(info.is_playlist);
        assert_eq!(info.playlist_count, Some(12));
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://img.example.com/t.jpg")
        );
    }

    #[test]
    fn test_parse_progress_line() {
        let line = "REELBOX| 45.2%|452000|1000000|NA| 2.1MiB/s|00:05|downloading";
        match parse_output_line(line) {
            Some(LineEvent::Progress(p)) => {
                assert!((p.fraction - 0.452).abs() < 0.001);
                assert_eq!(p.percent_text, "45.2%");
                assert_eq!(p.speed.as_deref(), Some("2.1MiB/s"));
                assert_eq!(p.eta.as_deref(), Some("00:05"));
            }
            _ => panic!("expected progress event"),
        }
    }

    #[test]
    fn test_parse_destination_and_postprocess() {
        match parse_output_line("REELBOX_FILE|/tmp/video.mp4") {
            Some(LineEvent::Destination(p)) => assert_eq!(p, PathBuf::from("/tmp/video.mp4")),
            _ => panic!("expected destination event"),
        }
        assert!(matches!(
            parse_output_line("[Merger] Merging formats into ..."),
            Some(LineEvent::PostProcessing)
        ));
    }

    #[test]
    fn test_build_download_args_audio_mp3() {
        let req = DownloadRequest {
            url: "https://example.com/a".to_string(),
            title_hint: None,
            preset: Preset::AudioMp3,
            output_dir: PathBuf::from("/tmp"),
            filename_template: "%(title)s.%(ext)s".to_string(),
            embed_thumbnail: true,
            embed_metadata: true,
            download_subtitles: true,
            playlist_start: Some(2),
            playlist_end: Some(5),
            cookies_from_browser: BrowserCookies::Firefox,
            proxy: Some("http://127.0.0.1:8080".to_string()),
        };
        let args = build_download_args(&req);
        assert!(args.contains(&"-x".to_string()));
        assert!(args.contains(&"mp3".to_string()));
        assert!(args.contains(&"--cookies-from-browser".to_string()));
        assert!(args.contains(&"firefox".to_string()));
        assert!(args.contains(&"--playlist-start".to_string()));
        assert!(args.contains(&"--playlist-end".to_string()));
        assert!(!args.contains(&"--write-subs".to_string()));
    }
}
