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

fn detect_js_runtime() -> Option<&'static str> {
    let path_var = std::env::var_os("PATH")?;
    for rt in ["deno", "node", "bun"] {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(rt).is_file() {
                return Some(rt);
            }
        }
    }
    None
}

pub fn build_metadata_args(url: &str, cookies: BrowserCookies, proxy: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
    ];
    if let Some(rt) = detect_js_runtime() {
        args.push("--js-runtimes".to_string());
        args.push(rt.to_string());
    }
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
        "--no-quiet".to_string(),
        "--progress".to_string(),
        "--no-warnings".to_string(),
        "--retries".to_string(),
        "3".to_string(),
        "--fragment-retries".to_string(),
        "3".to_string(),
        "--progress-template".to_string(),
        PROGRESS_TEMPLATE.to_string(),
        "--print".to_string(),
        "after_move:REELBOX_FILE|%(filepath)s".to_string(),
        "-P".to_string(),
        req.output_dir.to_string_lossy().to_string(),
        "-o".to_string(),
        req.filename_template.clone(),
    ];

    if let Some(rt) = detect_js_runtime() {
        args.push("--js-runtimes".to_string());
        args.push(rt.to_string());
    }

    let is_audio = req.preset.is_audio() || req.audio_format.is_some();
    if is_audio {
        let fmt = req.audio_format.as_deref().unwrap_or(match req.preset {
            Preset::AudioOpus => "opus",
            _ => "mp3",
        });
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(fmt.to_string());
        args.push("--audio-quality".to_string());
        args.push("0".to_string());
    } else {
        let height = req.max_height.or(match req.preset {
            Preset::Video1080p => Some(1080),
            Preset::Video720p => Some(720),
            Preset::Video480p => Some(480),
            _ => None,
        });
        let mut filters = Vec::new();
        if let Some(h) = height {
            filters.push(format!("height<={h}"));
        }
        if let Some(fps) = req.max_fps {
            filters.push(format!("fps<={fps}"));
        }
        if let Some(mbps) = req.max_bitrate_mbps {
            if mbps > 0 {
                filters.push(format!("tbr<={}", mbps * 1000));
            }
        }
        let format_expr = if filters.is_empty() {
            "bv*+ba/b".to_string()
        } else {
            let f = filters
                .iter()
                .map(|c| format!("[{c}]"))
                .collect::<Vec<_>>()
                .join("");
            format!("bv*{f}+ba/b{f}/bv*+ba/b")
        };
        let container = req.video_container.as_deref().unwrap_or("mp4/mkv");
        args.push("-f".to_string());
        args.push(format_expr);
        args.push("--merge-output-format".to_string());
        args.push(container.to_string());
    }

    if req.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    let thumb_unsupported = matches!(req.audio_format.as_deref(), Some("wav"))
        || (!is_audio && req.video_container.as_deref() == Some("webm"));
    if req.embed_thumbnail && !thumb_unsupported {
        // WebM/WAV do not support embedded thumbnails; remux WebM to MKV only when needed.
        if !is_audio && req.video_container.is_none() {
            args.push("--remux-video".to_string());
            args.push("webm>mkv".to_string());
        }
        args.push("--embed-thumbnail".to_string());
    }
    if req.download_subtitles && !is_audio {
        let langs = match req.subtitle_lang.as_str() {
            "ru" => "ru.*",
            "en" => "en.*",
            "all" => "all",
            _ => "ru,en,.*",
        };
        args.push("--write-subs".to_string());
        args.push("--write-auto-subs".to_string());
        args.push("--sub-langs".to_string());
        args.push(langs.to_string());
        if req.subtitles_separate {
            args.push("--convert-subs".to_string());
            args.push("srt".to_string());
        } else {
            args.push("--embed-subs".to_string());
        }
    }

    if let Some(ref section) = req.clip_range {
        let s = section.trim();
        if !s.is_empty() {
            args.push("--download-sections".to_string());
            args.push(format!("*{s}"));
            args.push("--force-keyframes-at-cuts".to_string());
        }
    }

    if req.sponsorblock_remove {
        args.push("--sponsorblock-remove".to_string());
        args.push("sponsor,intro,outro,selfpromo,interaction".to_string());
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
    Stage(String),
    RawLog(String),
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
        || trimmed.starts_with("[VideoRemuxer]")
    {
        return Some(LineEvent::Stage(short_stage(trimmed)));
    }
    if trimmed.starts_with("[youtube]")
        || trimmed.starts_with("[info]")
        || trimmed.starts_with("[download] Destination:")
        || trimmed.starts_with("[download] Resuming")
        || trimmed.starts_with("[download] Sleeping")
        || (trimmed.starts_with('[') && trimmed.contains("Extracting URL"))
    {
        return Some(LineEvent::Stage(short_stage(trimmed)));
    }
    None
}

fn short_stage(line: &str) -> String {
    if line.starts_with("[Merger]") {
        "Merging audio & video…".to_string()
    } else if line.starts_with("[ExtractAudio]") {
        "Extracting audio…".to_string()
    } else if line.starts_with("[VideoRemuxer]") {
        "Remuxing container…".to_string()
    } else if line.starts_with("[EmbedThumbnail]") {
        "Embedding thumbnail…".to_string()
    } else if line.starts_with("[Metadata]") {
        "Writing metadata…".to_string()
    } else if line.starts_with("[EmbedSubtitle]") {
        "Embedding subtitles…".to_string()
    } else if line.contains("Extracting URL") {
        "Opening link…".to_string()
    } else if line.contains("Downloading webpage") {
        "Loading page…".to_string()
    } else if line.contains("Solving JS") || line.contains("player") {
        "Solving site challenge…".to_string()
    } else if line.contains("Downloading 1 format") || line.contains("Downloading format") {
        "Preparing download…".to_string()
    } else if line.starts_with("[download] Destination:") {
        let name = line
            .trim_start_matches("[download] Destination:")
            .trim()
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            "Starting file transfer…".to_string()
        } else {
            format!("File: {name}")
        }
    } else if line.starts_with("[youtube]") || line.starts_with("[info]") {
        "Fetching stream info…".to_string()
    } else {
        line.chars().take(72).collect()
    }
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
    let mut last_part_stem: Option<String> = None;

    loop {
        tokio::select! {
            changed = cancel_rx.changed() => {
                if changed.is_ok() && *cancel_rx.borrow() {
                    let _ = child.kill().await;
                    let _ = stderr_task.await;
                    if let Some(ref stem) = last_part_stem {
                        cleanup_leftover_parts_by_stem(&req.output_dir, stem);
                    }
                    return Err(Error::Canceled);
                }
            }
            next = lines.next_line() => {
                match next {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() && !trimmed.starts_with("REELBOX|") {
                            on_event(LineEvent::RawLog(trimmed.to_string()));
                        }
                        if let Some(stem_raw) = trimmed.strip_prefix("[download] Destination:") {
                            if let Some(fname) = Path::new(stem_raw.trim()).file_name().and_then(|s| s.to_str()) {
                                let base = fname.split(".f").next().unwrap_or(fname).to_string();
                                if !base.is_empty() {
                                    last_part_stem = Some(base);
                                }
                            }
                        }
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

    if let Some(ref dest) = final_file {
        cleanup_leftover_parts(&req.output_dir, dest);
    }

    Ok(final_file)
}

fn cleanup_leftover_parts(dir: &Path, final_file: &Path) {
    let Some(stem) = final_file.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    cleanup_leftover_parts_by_stem(dir, stem);
}

pub fn cleanup_leftover_parts_by_stem(dir: &Path, stem: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(stem)
            && (name_str.ends_with(".part") || name_str.ends_with(".ytdl"))
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn is_valid_timecode(raw: &str) -> bool {
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return false;
    }
    if parts
        .iter()
        .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    if parts.len() >= 2 {
        let secs: u64 = parts.last().and_then(|s| s.parse().ok()).unwrap_or(99);
        if secs >= 60 {
            return false;
        }
    }
    if parts.len() == 3 {
        let mins: u64 = parts[1].parse().ok().unwrap_or(99);
        if mins >= 60 {
            return false;
        }
    }
    true
}

pub fn format_clip_range(start: &str, end: &str) -> Result<Option<String>> {
    let s = start.trim();
    let e = end.trim();
    if s.is_empty() && e.is_empty() {
        return Ok(None);
    }
    if !s.is_empty() && !is_valid_timecode(s) {
        return Err(Error::InvalidUrl(format!(
            "invalid start time '{s}' (use MM:SS or HH:MM:SS)"
        )));
    }
    if !e.is_empty() && !is_valid_timecode(e) {
        return Err(Error::InvalidUrl(format!(
            "invalid end time '{e}' (use MM:SS or HH:MM:SS)"
        )));
    }
    let start_part = if s.is_empty() { "00:00" } else { s };
    let end_part = if e.is_empty() { "inf" } else { e };
    Ok(Some(format!("{start_part}-{end_part}")))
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
            Some(LineEvent::Stage(_))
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
            max_height: None,
            max_fps: None,
            max_bitrate_mbps: None,
            video_container: None,
            audio_format: None,
            clip_range: None,
            sponsorblock_remove: false,
            subtitle_lang: "auto".to_string(),
            subtitles_separate: false,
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

    #[test]
    fn test_build_download_args_custom_filters() {
        let req = DownloadRequest {
            url: "https://example.com/v".to_string(),
            title_hint: None,
            preset: Preset::BestVideo,
            output_dir: PathBuf::from("/tmp"),
            filename_template: "%(title)s.%(ext)s".to_string(),
            embed_thumbnail: false,
            embed_metadata: false,
            download_subtitles: false,
            playlist_start: None,
            playlist_end: None,
            cookies_from_browser: BrowserCookies::None,
            proxy: None,
            max_height: Some(1440),
            max_fps: Some(60),
            max_bitrate_mbps: Some(8),
            video_container: Some("mkv".to_string()),
            audio_format: None,
            clip_range: Some("00:10-00:45".to_string()),
            sponsorblock_remove: true,
            subtitle_lang: "ru".to_string(),
            subtitles_separate: true,
        };
        let args = build_download_args(&req);
        assert!(args.contains(&"bv*[height<=1440][fps<=60][tbr<=8000]+ba/b[height<=1440][fps<=60][tbr<=8000]/bv*+ba/b".to_string()));
        assert!(args.contains(&"--merge-output-format".to_string()));
        assert!(args.contains(&"mkv".to_string()));
        assert!(args.contains(&"--download-sections".to_string()));
        assert!(args.contains(&"*00:10-00:45".to_string()));
        assert!(args.contains(&"--sponsorblock-remove".to_string()));
    }

    #[test]
    fn test_format_clip_range() {
        assert_eq!(format_clip_range("", "").unwrap(), None);
        assert_eq!(
            format_clip_range("01:20", "03:45").unwrap().as_deref(),
            Some("01:20-03:45")
        );
        assert_eq!(
            format_clip_range("00:30", "").unwrap().as_deref(),
            Some("00:30-inf")
        );
        assert_eq!(
            format_clip_range("", "01:00:00").unwrap().as_deref(),
            Some("00:00-01:00:00")
        );
        assert!(format_clip_range("abc", "01:00").is_err());
        assert!(format_clip_range("01:99", "02:00").is_err());
    }
}
