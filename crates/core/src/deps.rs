use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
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

pub fn managed_ytdlp_path() -> PathBuf {
    data_dir().join("bin").join("yt-dlp")
}

pub fn ytdlp_asset_name() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "yt-dlp_linux_aarch64",
        _ => "yt-dlp_linux",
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
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let tmp = dest.with_extension("download.tmp");
    let mut errors = Vec::new();

    // 1. curl
    if which_in_path("curl").is_some() {
        let status = Command::new("curl")
            .args(["-fsSL", "--retry", "2", "--max-time", "120", "-o"])
            .arg(&tmp)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await;
        match status {
            Ok(out) if out.status.success() => {
                tokio::fs::rename(&tmp, dest).await?;
                return Ok(());
            }
            Ok(out) => errors.push(format!(
                "curl: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(e) => errors.push(format!("curl: {e}")),
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    // 2. wget
    if which_in_path("wget").is_some() {
        let status = Command::new("wget")
            .args(["-q", "--tries=2", "--timeout=120", "-O"])
            .arg(&tmp)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await;
        match status {
            Ok(out) if out.status.success() => {
                tokio::fs::rename(&tmp, dest).await?;
                return Ok(());
            }
            Ok(out) => errors.push(format!(
                "wget: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(e) => errors.push(format!("wget: {e}")),
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    // 3. python3
    if which_in_path("python3").is_some() {
        let script = r#"
import sys, urllib.request
req = urllib.request.Request(sys.argv[1], headers={"User-Agent": "reelbox"})
with urllib.request.urlopen(req, timeout=120) as r, open(sys.argv[2], "wb") as f:
    while True:
        chunk = r.read(65536)
        if not chunk:
            break
        f.write(chunk)
"#;
        let status = Command::new("python3")
            .args(["-c", script, url])
            .arg(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await;
        match status {
            Ok(out) if out.status.success() => {
                tokio::fs::rename(&tmp, dest).await?;
                return Ok(());
            }
            Ok(out) => errors.push(format!(
                "python3: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(e) => errors.push(format!("python3: {e}")),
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

/// Download the latest standalone yt-dlp binary, verify its SHA-256 against SHA2-256SUMS,
/// and install it atomically into `~/.local/share/reelbox/bin/yt-dlp`.
pub async fn install_or_update_ytdlp() -> Result<ToolStatus> {
    let asset = ytdlp_asset_name();
    let dest = managed_ytdlp_path();
    let parent = dest
        .parent()
        .ok_or_else(|| Error::Other("invalid managed yt-dlp path".to_string()))?;
    tokio::fs::create_dir_all(parent).await?;

    let sums_path = parent.join("SHA2-256SUMS.tmp");
    let bin_tmp = parent.join("yt-dlp.new.tmp");

    let sums_url = format!("{YTDLP_RELEASE_BASE}/SHA2-256SUMS");
    let bin_url = format!("{YTDLP_RELEASE_BASE}/{asset}");

    download_url_to_file(&sums_url, &sums_path).await?;
    let sums_text = tokio::fs::read_to_string(&sums_path).await?;
    let _ = tokio::fs::remove_file(&sums_path).await;

    let expected = parse_sha256_sums(&sums_text, asset)
        .ok_or_else(|| Error::Parse(format!("checksum for {asset} not found in SHA2-256SUMS")))?;

    download_url_to_file(&bin_url, &bin_tmp).await?;
    let bin_tmp_clone = bin_tmp.clone();
    let actual = tokio::task::spawn_blocking(move || sha256_file_hex(&bin_tmp_clone))
        .await
        .map_err(|e| Error::Other(e.to_string()))??;

    if actual != expected {
        let _ = tokio::fs::remove_file(&bin_tmp).await;
        return Err(Error::ChecksumMismatch { expected, actual });
    }

    let mut perms = std::fs::metadata(&bin_tmp)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bin_tmp, perms)?;

    tokio::fs::rename(&bin_tmp, &dest).await?;

    let version = run_version(&dest, "--version").await;
    Ok(ToolStatus {
        path: Some(dest),
        version,
        managed: true,
    })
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
}
