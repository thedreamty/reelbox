use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::config::data_dir;
use crate::error::{Error, Result};
use crate::sha256::sha256_file_hex;

const YTDLP_RELEASE_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolStatus {
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub managed: bool,
}

impl ToolStatus {
    pub fn is_available(&self) -> bool {
        self.path.is_some()
    }
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    Log(String),
    Progress { fraction: f64, label: String },
}

pub fn managed_ytdlp_path() -> PathBuf {
    data_dir().join("bin").join("yt-dlp")
}

/// Prefer the lightweight pure-python `yt-dlp` zipapp (~3 MB) when python3 is installed,
/// otherwise fall back to the standalone PyInstaller binary (~41 MB).
pub fn ytdlp_asset_name() -> &'static str {
    if which_in_path("python3").is_some() {
        "yt-dlp"
    } else {
        match std::env::consts::ARCH {
            "aarch64" => "yt-dlp_linux_aarch64",
            _ => "yt-dlp_linux",
        }
    }
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub async fn probe_ytdlp(custom_path: Option<&Path>) -> ToolStatus {
    if let Some(custom) = custom_path {
        if custom.is_file() {
            if let Some(version) = run_version(custom, "--version").await {
                return ToolStatus {
                    path: Some(custom.to_path_buf()),
                    version: Some(version),
                    managed: false,
                };
            }
        }
    }

    let managed = managed_ytdlp_path();
    if managed.is_file() {
        if let Some(version) = run_version(&managed, "--version").await {
            return ToolStatus {
                path: Some(managed),
                version: Some(version),
                managed: true,
            };
        }
    }

    if let Some(sys) = which_in_path("yt-dlp") {
        if let Some(version) = run_version(&sys, "--version").await {
            return ToolStatus {
                path: Some(sys),
                version: Some(version),
                managed: false,
            };
        }
    }

    ToolStatus {
        path: None,
        version: None,
        managed: false,
    }
}

pub async fn probe_ffmpeg() -> ToolStatus {
    if let Some(sys) = which_in_path("ffmpeg") {
        let version = run_version(&sys, "-version").await.map(|line| {
            line.split_whitespace()
                .nth(2)
                .map(str::to_string)
                .unwrap_or(line)
        });
        return ToolStatus {
            path: Some(sys),
            version,
            managed: false,
        };
    }
    ToolStatus {
        path: None,
        version: None,
        managed: false,
    }
}

async fn run_version(bin: &Path, flag: &str) -> Option<String> {
    let out = Command::new(bin)
        .arg(flag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

/// Download URL to `dest` trying `curl`, then `wget`, then `python3` urllib.
pub async fn download_url_to_file(url: &str, dest: &Path) -> Result<()> {
    download_url_to_file_with_progress(url, dest, |_| {}).await
}

pub fn parse_curl_percent(chunk: &str) -> Option<f64> {
    let mut best: Option<f64> = None;
    for token in chunk.split(['\r', '\n', ' ', '\t']) {
        if let Some(num) = token.strip_suffix('%') {
            if let Ok(val) = num.replace(',', ".").parse::<f64>() {
                if (0.0..=100.0).contains(&val) {
                    best = Some(val / 100.0);
                }
            }
        }
    }
    best
}

pub async fn download_url_to_file_with_progress<F>(
    url: &str,
    dest: &Path,
    mut on_event: F,
) -> Result<()>
where
    F: FnMut(InstallEvent) + Send,
{
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let tmp = dest.with_extension("download.tmp");
    let _ = tokio::fs::remove_file(&tmp).await;
    let mut errors = Vec::new();

    // 1. curl with stall detection (no hard max-time so slow links still finish!)
    if which_in_path("curl").is_some() {
        on_event(InstallEvent::Log(format!("curl → {url}")));
        let spawned = Command::new("curl")
            .args([
                "-fSL",
                "--progress-bar",
                "--connect-timeout",
                "15",
                "--speed-time",
                "30",
                "--speed-limit",
                "1024",
                "--retry",
                "2",
                "-o",
            ])
            .arg(&tmp)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();

        match spawned {
            Ok(mut child) => {
                let mut last_pct: i32 = -1;
                let mut tail_err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let mut buf = [0u8; 512];
                    loop {
                        match stderr.read(&mut buf).await {
                            Ok(0) => break,
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf[..n]);
                                if let Some(frac) = parse_curl_percent(&text) {
                                    let pct = (frac * 100.0).round() as i32;
                                    if pct != last_pct {
                                        last_pct = pct;
                                        on_event(InstallEvent::Progress {
                                            fraction: frac,
                                            label: format!("{pct}%"),
                                        });
                                    }
                                }
                                let trimmed = text.trim();
                                if !trimmed.is_empty() && !trimmed.contains('#') {
                                    tail_err = trimmed.to_string();
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                match child.wait().await {
                    Ok(status) if status.success() => {
                        tokio::fs::rename(&tmp, dest).await?;
                        return Ok(());
                    }
                    Ok(status) => {
                        let msg = if tail_err.is_empty() {
                            format!("exit {status}")
                        } else {
                            tail_err
                        };
                        on_event(InstallEvent::Log(format!("curl failed: {msg}")));
                        errors.push(format!("curl: {msg}"));
                    }
                    Err(e) => {
                        on_event(InstallEvent::Log(format!("curl error: {e}")));
                        errors.push(format!("curl: {e}"));
                    }
                }
            }
            Err(e) => {
                on_event(InstallEvent::Log(format!("curl spawn error: {e}")));
                errors.push(format!("curl: {e}"));
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    // 2. wget with visible progress (never silent -q!)
    if which_in_path("wget").is_some() {
        on_event(InstallEvent::Log(format!("wget → {url}")));
        let spawned = Command::new("wget")
            .args(["--tries=2", "--timeout=30", "--progress=dot:mega", "-O"])
            .arg(&tmp)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();

        match spawned {
            Ok(mut child) => {
                let mut last_pct: i32 = -1;
                let mut tail_err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let mut buf = [0u8; 512];
                    loop {
                        match stderr.read(&mut buf).await {
                            Ok(0) => break,
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf[..n]);
                                if let Some(frac) = parse_curl_percent(&text) {
                                    let pct = (frac * 100.0).round() as i32;
                                    if pct != last_pct {
                                        last_pct = pct;
                                        on_event(InstallEvent::Progress {
                                            fraction: frac,
                                            label: format!("{pct}%"),
                                        });
                                    }
                                }
                                let trimmed = text.trim();
                                if !trimmed.is_empty() {
                                    tail_err =
                                        trimmed.lines().last().unwrap_or(trimmed).to_string();
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                match child.wait().await {
                    Ok(status) if status.success() => {
                        tokio::fs::rename(&tmp, dest).await?;
                        return Ok(());
                    }
                    Ok(status) => {
                        let msg = if tail_err.is_empty() {
                            format!("exit {status}")
                        } else {
                            tail_err
                        };
                        on_event(InstallEvent::Log(format!("wget failed: {msg}")));
                        errors.push(format!("wget: {msg}"));
                    }
                    Err(e) => {
                        on_event(InstallEvent::Log(format!("wget error: {e}")));
                        errors.push(format!("wget: {e}"));
                    }
                }
            }
            Err(e) => {
                on_event(InstallEvent::Log(format!("wget spawn error: {e}")));
                errors.push(format!("wget: {e}"));
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    // 3. python3 urllib with live progress lines
    if which_in_path("python3").is_some() {
        on_event(InstallEvent::Log(format!("python3 urllib → {url}")));
        let script = r#"
import sys, urllib.request
req = urllib.request.Request(sys.argv[1], headers={"User-Agent": "reelbox"})
with urllib.request.urlopen(req, timeout=30) as r, open(sys.argv[2], "wb") as f:
    total = int(r.headers.get("Content-Length") or 0)
    done = 0
    last = -1
    while True:
        chunk = r.read(65536)
        if not chunk:
            break
        f.write(chunk)
        done += len(chunk)
        if total > 0:
            pct = int(done * 100 / total)
            if pct != last:
                last = pct
                print(f"{pct}%", flush=True)
"#;
        let spawned = Command::new("python3")
            .args(["-c", script, url])
            .arg(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();

        match spawned {
            Ok(mut child) => {
                if let Some(mut stdout) = child.stdout.take() {
                    let mut buf = [0u8; 256];
                    loop {
                        match stdout.read(&mut buf).await {
                            Ok(0) => break,
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf[..n]);
                                if let Some(frac) = parse_curl_percent(&text) {
                                    let pct = (frac * 100.0).round() as i32;
                                    on_event(InstallEvent::Progress {
                                        fraction: frac,
                                        label: format!("{pct}%"),
                                    });
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                let out = child.wait_with_output().await;
                match out {
                    Ok(out) if out.status.success() => {
                        tokio::fs::rename(&tmp, dest).await?;
                        return Ok(());
                    }
                    Ok(out) => {
                        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                        on_event(InstallEvent::Log(format!("python3 failed: {msg}")));
                        errors.push(format!("python3: {msg}"));
                    }
                    Err(e) => {
                        on_event(InstallEvent::Log(format!("python3 error: {e}")));
                        errors.push(format!("python3: {e}"));
                    }
                }
            }
            Err(e) => {
                on_event(InstallEvent::Log(format!("python3 spawn error: {e}")));
                errors.push(format!("python3: {e}"));
            }
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    Err(Error::Process(if errors.is_empty() {
        "no downloader available (curl, wget, or python3)".to_string()
    } else {
        errors.join("; ")
    }))
}

pub fn parse_sha256_sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == filename && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Download the latest yt-dlp, verify its SHA-256 against SHA2-256SUMS,
/// and install it atomically into `~/.local/share/reelbox/bin/yt-dlp`.
pub async fn install_or_update_ytdlp_with_progress<F>(mut on_event: F) -> Result<ToolStatus>
where
    F: FnMut(InstallEvent) + Send,
{
    let asset = ytdlp_asset_name();
    let dest = managed_ytdlp_path();
    let parent = dest
        .parent()
        .ok_or_else(|| Error::Other("invalid managed yt-dlp path".to_string()))?;
    tokio::fs::create_dir_all(parent).await?;

    let sums_path = parent.join("SHA2-256SUMS.tmp");
    let bin_tmp = parent.join("yt-dlp.new.tmp");
    let _ = tokio::fs::remove_file(&sums_path).await;
    let _ = tokio::fs::remove_file(&bin_tmp).await;
    let _ = tokio::fs::remove_file(bin_tmp.with_extension("download.tmp")).await;

    let sums_url = format!("{YTDLP_RELEASE_BASE}/SHA2-256SUMS");
    let bin_url = format!("{YTDLP_RELEASE_BASE}/{asset}");

    on_event(InstallEvent::Log(format!(
        "Target path: {}",
        dest.display()
    )));
    if asset == "yt-dlp" {
        on_event(InstallEvent::Log(
            "Asset: yt-dlp (~3 MB Python zipapp — fast download)".to_string(),
        ));
    } else {
        on_event(InstallEvent::Log(format!("Asset: {asset}")));
    }
    on_event(InstallEvent::Progress {
        fraction: 0.05,
        label: "Fetching SHA2-256SUMS…".to_string(),
    });
    on_event(InstallEvent::Log(
        "Step 1/4: Downloading SHA2-256SUMS…".to_string(),
    ));

    download_url_to_file_with_progress(&sums_url, &sums_path, |ev| {
        if let InstallEvent::Log(line) = ev {
            on_event(InstallEvent::Log(line));
        }
    })
    .await?;

    let sums_text = tokio::fs::read_to_string(&sums_path).await?;
    let _ = tokio::fs::remove_file(&sums_path).await;

    let expected = parse_sha256_sums(&sums_text, asset)
        .ok_or_else(|| Error::Parse(format!("checksum for {asset} not found in SHA2-256SUMS")))?;
    on_event(InstallEvent::Log(format!(
        "Expected SHA-256: {}…",
        &expected[..16]
    )));

    on_event(InstallEvent::Log(format!("Step 2/4: Downloading {asset}…")));
    on_event(InstallEvent::Progress {
        fraction: 0.1,
        label: "0%".to_string(),
    });

    download_url_to_file_with_progress(&bin_url, &bin_tmp, |ev| match ev {
        InstallEvent::Log(line) => on_event(InstallEvent::Log(line)),
        InstallEvent::Progress { fraction, label } => {
            let mapped = 0.1 + fraction * 0.75;
            on_event(InstallEvent::Progress {
                fraction: mapped,
                label: format!("Downloading {label}"),
            });
        }
    })
    .await?;

    on_event(InstallEvent::Log(
        "Step 3/4: Verifying SHA-256 checksum…".to_string(),
    ));
    on_event(InstallEvent::Progress {
        fraction: 0.9,
        label: "Verifying SHA-256…".to_string(),
    });

    let bin_tmp_clone = bin_tmp.clone();
    let actual = tokio::task::spawn_blocking(move || sha256_file_hex(&bin_tmp_clone))
        .await
        .map_err(|e| Error::Other(e.to_string()))??;

    if actual != expected {
        let _ = tokio::fs::remove_file(&bin_tmp).await;
        on_event(InstallEvent::Log(format!(
            "ERROR: SHA-256 mismatch! expected={expected}, actual={actual}"
        )));
        return Err(Error::ChecksumMismatch { expected, actual });
    }
    on_event(InstallEvent::Log("SHA-256 OK ✓".to_string()));

    on_event(InstallEvent::Log(
        "Step 4/4: Installing executable atomically…".to_string(),
    ));
    let mut perms = std::fs::metadata(&bin_tmp)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bin_tmp, perms)?;

    tokio::fs::rename(&bin_tmp, &dest).await?;

    let version = run_version(&dest, "--version").await;
    let ver_str = version.as_deref().unwrap_or("unknown");
    on_event(InstallEvent::Progress {
        fraction: 1.0,
        label: format!("Installed yt-dlp {ver_str}"),
    });
    on_event(InstallEvent::Log(format!("Done! yt-dlp {ver_str} ready.")));

    Ok(ToolStatus {
        path: Some(dest),
        version,
        managed: true,
    })
}

pub async fn install_or_update_ytdlp() -> Result<ToolStatus> {
    install_or_update_ytdlp_with_progress(|_| {}).await
}

/// Check GitHub Releases API for the latest yt-dlp version tag.
pub async fn check_latest_ytdlp_version() -> Option<String> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "-A",
            "reelbox",
            "--max-time",
            "8",
            "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = val.get("tag_name")?.as_str()?.trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_sha256_sums() {
        let sums = "\
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  yt-dlp_linux
cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc  *yt-dlp_linux_aarch64
";
        assert_eq!(
            parse_sha256_sums(sums, "yt-dlp_linux").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(
            parse_sha256_sums(sums, "yt-dlp_linux_aarch64").as_deref(),
            Some("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
        );
        assert_eq!(parse_sha256_sums(sums, "missing"), None);
    }

    #[test]
    fn test_parse_curl_percent() {
        assert_eq!(parse_curl_percent("#### 42.3%\r"), Some(0.423));
        assert_eq!(parse_curl_percent("100.0%"), Some(1.0));
        assert_eq!(parse_curl_percent(" 67% .......... 1024K"), Some(0.67));
        assert_eq!(parse_curl_percent("no percent here"), None);
    }
}
