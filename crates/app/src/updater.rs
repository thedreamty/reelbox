use serde::Deserialize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;

use reelbox_core::{deps, sha256::sha256_file_hex};

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/thedreamty/reelbox/releases/latest";
pub const REPO_URL: &str = "https://github.com/thedreamty/reelbox";
pub const RELEASES_PAGE_URL: &str = "https://github.com/thedreamty/reelbox/releases";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate,
    Available {
        version: String,
        url: String,
        appimage_url: Option<String>,
        sha256_url: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

pub fn detect_appimage_target() -> Option<PathBuf> {
    let raw = std::env::var_os("APPIMAGE")?;
    let path = PathBuf::from(raw);
    if !path.is_file() {
        return None;
    }
    let parent = path.parent()?;
    if !is_dir_writable(parent) {
        return None;
    }
    Some(path)
}

fn is_dir_writable(dir: &Path) -> bool {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(".reelbox-write-test-{}-{ts}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn current_appimage_suffix() -> String {
    format!("-{}.AppImage", std::env::consts::ARCH)
}

fn find_appimage_assets(assets: &[ReleaseAsset], suffix: &str) -> (Option<String>, Option<String>) {
    let sha_suffix = format!("{suffix}.sha256");
    let appimage_url = assets
        .iter()
        .find(|a| a.name.ends_with(suffix))
        .map(|a| a.browser_download_url.clone());
    let sha256_url = assets
        .iter()
        .find(|a| a.name.ends_with(&sha_suffix))
        .map(|a| a.browser_download_url.clone());
    (appimage_url, sha256_url)
}

pub fn parse_sha256_text(text: &str) -> Result<String, String> {
    let token = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid checksum file".to_string());
    }
    Ok(token)
}

pub async fn check_for_updates(current_version: &str) -> Result<UpdateStatus, String> {
    let ua = format!("reelbox/{current_version}");
    let out = Command::new("curl")
        .args([
            "-sSL",
            "-w",
            "\n%{http_code}",
            "-H",
            "Accept: application/vnd.github+json",
            "-A",
            &ua,
            "--max-time",
            "8",
            LATEST_RELEASE_API,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .map_err(|e| e.to_string())?;

    let raw = String::from_utf8_lossy(&out.stdout);
    let (body, code) = raw.rsplit_once('\n').unwrap_or((raw.as_ref(), ""));
    let code = code.trim();
    if code == "404" {
        return Ok(UpdateStatus::UpToDate);
    }
    if code != "200" {
        return Err(format!("HTTP {code}"));
    }

    let release: ReleaseResponse = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let remote = release.tag_name.trim().trim_start_matches('v');
    if is_newer_version(remote, current_version) {
        let (appimage_url, sha256_url) =
            find_appimage_assets(&release.assets, &current_appimage_suffix());
        Ok(UpdateStatus::Available {
            version: remote.to_string(),
            url: release.html_url,
            appimage_url,
            sha256_url,
        })
    } else {
        Ok(UpdateStatus::UpToDate)
    }
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['.', '-'])
            .take_while(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let r = parse(remote);
    let c = parse(current);
    r > c
}

pub async fn download_and_replace_appimage(
    target: &Path,
    appimage_url: &str,
    sha256_url: Option<&str>,
) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "invalid AppImage target directory".to_string())?;
    let tmp_path = parent.join(format!(".reelbox-update-{}.AppImage", std::process::id()));

    deps::download_url_to_file(appimage_url, &tmp_path)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(sha_url) = sha256_url {
        let sha_path = parent.join(format!(".reelbox-update-{}.sha256", std::process::id()));
        if let Err(e) = deps::download_url_to_file(sha_url, &sha_path).await {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        let sha_text = std::fs::read_to_string(&sha_path).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&sha_path);
        let expected = match parse_sha256_text(&sha_text) {
            Ok(h) => h,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e);
            }
        };
        let tmp_clone = tmp_path.clone();
        let actual = tokio::task::spawn_blocking(move || sha256_file_hex(&tmp_clone))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if actual != expected {
            let _ = std::fs::remove_file(&tmp_path);
            return Err("SHA-256 mismatch".to_string());
        }
    }

    let mut perms = std::fs::metadata(&tmp_path)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&tmp_path, perms).map_err(|e| e.to_string())?;

    std::fs::rename(&tmp_path, target).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn restart_into_appimage(target: &Path) -> Result<(), String> {
    let mut cmd = StdCommand::new(target);
    cmd.env_remove("APPDIR")
        .env_remove("APPIMAGE")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    for var in ["PATH", "LD_LIBRARY_PATH", "XDG_DATA_DIRS"] {
        if let Some(val) = std::env::var_os(var) {
            let filtered: Vec<PathBuf> = std::env::split_paths(&val)
                .filter(|p| !p.to_string_lossy().starts_with("/tmp/.mount_"))
                .collect();
            if let Ok(joined) = std::env::join_paths(filtered) {
                cmd.env(var, joined);
            }
        }
    }

    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_version() {
        assert!(is_newer_version("0.2.0", "0.1.0"));
        assert!(is_newer_version("v0.1.1", "0.1.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.0.9", "0.1.0"));
    }
}
