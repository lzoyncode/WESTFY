//! GitHub Releases update checker, downloader and iOS-style update sheet.

use super::*;
use rust_glass::accessibility::Role;
use rustify_core::user_data;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_GITHUB_REPO: &str = "lzoyncode/WESTFY";
const COMPILED_RELEASES_API: Option<&str> = option_env!("WESTFY_RELEASES_API");
const COMPILED_GITHUB_REPO: Option<&str> = option_env!("WESTFY_GITHUB_REPO");
const SETUP_TRAILER: &[u8; 15] = b"WESTFY.Setup.v1";
const MAX_UPDATE_BYTES: u64 = 400 * 1024 * 1024;
const RECHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone, Debug, serde::Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Clone, Debug)]
struct UpdateRelease {
    version: String,
    asset: String,
    url: String,
    size: u64,
    sha256: String,
}

fn parse_version(raw: &str) -> (u32, u32, u32) {
    let raw = raw.trim().trim_start_matches(['v', 'V']);
    let core = raw.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub(super) fn version_newer(latest: &str, current: &str) -> bool {
    parse_version(latest) > parse_version(current)
}

fn checksum_from_sums(text: &str, asset: &str) -> Option<String> {
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let Some(hash) = fields.next() else { continue };
        let Some(name) = fields.next() else { continue };
        let name = name.trim_start_matches('*');
        if name == asset && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn digest_hex(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw.strip_prefix("sha256:").or_else(|| raw.strip_prefix("SHA256:"))?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

fn repo_file() -> PathBuf {
    user_data::data_dir().join("update_repo.txt")
}

pub fn configured_repo() -> String {
    if let Ok(raw) = fs::read_to_string(repo_file()) {
        let t = raw.trim();
        if !t.is_empty() {
            return t.to_owned();
        }
    }
    if let Some(raw) = COMPILED_GITHUB_REPO.filter(|s| !s.trim().is_empty()) {
        return raw.trim().to_owned();
    }
    if let Some(raw) = COMPILED_RELEASES_API.filter(|s| !s.trim().is_empty()) {
        return raw.trim().to_owned();
    }
    DEFAULT_GITHUB_REPO.to_owned()
}

pub fn save_update_repo(raw: &str) {
    let trimmed = raw.trim();
    let path = repo_file();
    if trimmed.is_empty() {
        let _ = fs::remove_file(path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, trimmed);
}

fn valid_slug(seg: &str) -> bool {
    !seg.is_empty()
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn resolve_releases_api(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return None;
    }
    if s.starts_with("https://api.github.com/") || s.ends_with(".json") || s.ends_with("/latest") {
        return Some(s.to_owned());
    }
    let stripped = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .unwrap_or(s);
    let mut parts = stripped.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?.strip_suffix(".git").unwrap_or_else(|| {
        stripped.split('/').nth(1).unwrap_or_default()
    });
    if valid_slug(owner) && valid_slug(repo) {
        Some(format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"))
    } else {
        None
    }
}

fn active_releases_api() -> Option<String> {
    let saved = configured_repo();
    resolve_releases_api(&saved)
        .or_else(|| COMPILED_RELEASES_API.and_then(resolve_releases_api))
        .or_else(|| COMPILED_GITHUB_REPO.and_then(resolve_releases_api))
        .or_else(|| resolve_releases_api(DEFAULT_GITHUB_REPO))
}

fn select_windows_asset<'a>(assets: &'a [AssetJson], version: &str) -> Option<&'a AssetJson> {
    let portable = format!("westfy-{version}-windows-x86_64.exe").to_ascii_lowercase();
    let setup = format!("westfy-{version}-windows-x86_64-setup.exe").to_ascii_lowercase();
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&portable))
        .or_else(|| assets.iter().find(|a| a.name.eq_ignore_ascii_case(&setup)))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with("westfy") && lower.ends_with(".exe") && !lower.contains("cli")
            })
        })
}

#[cfg(any(target_os = "windows", test))]
fn strip_setup_trailer(path: &Path) -> Result<bool, String> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("open staged update: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("stat staged update: {e}"))?
        .len();
    if len <= SETUP_TRAILER.len() as u64 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-(SETUP_TRAILER.len() as i64)))
        .map_err(|e| format!("seek staged update: {e}"))?;
    let mut tail = [0u8; SETUP_TRAILER.len()];
    file.read_exact(&mut tail)
        .map_err(|e| format!("read staged update: {e}"))?;
    if &tail == SETUP_TRAILER {
        file.set_len(len - SETUP_TRAILER.len() as u64)
            .map_err(|e| format!("strip setup trailer: {e}"))?;
        let _ = file.sync_all();
        return Ok(true);
    }
    Ok(false)
}

#[cfg(target_os = "windows")]
fn asset_name(version: &str) -> String {
    format!("WESTFY-{version}-windows-x86_64.exe")
}

/// `APPIMAGE` is inherited, so it can belong to the program that started us.
#[cfg(target_os = "linux")]
fn own_appimage() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    appimage_of(&std::env::current_exe().ok()?, var("APPIMAGE")?, &var("APPDIR")?)
}

#[cfg(target_os = "linux")]
fn appimage_of(exe: &Path, appimage: PathBuf, appdir: &Path) -> Option<PathBuf> {
    let inside = appdir.canonicalize().is_ok_and(|dir| dir != Path::new("/") && exe.starts_with(dir));
    inside.then_some(appimage)
}

#[cfg(target_os = "linux")]
fn asset_name(version: &str) -> String {
    if own_appimage().is_some() {
        format!("WESTFY-{version}-x86_64.AppImage")
    } else {
        format!("WESTFY-{version}-linux-x86_64")
    }
}

#[cfg(target_os = "macos")]
fn asset_name(version: &str) -> String {
    format!("WESTFY-{version}-macos-universal.zip")
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn asset_name(version: &str) -> String {
    format!("WESTFY-{version}-linux-x86_64")
}

fn http_client(seconds: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::ClientBuilder::from(rustify_core::proxy::client_builder())
        .user_agent(format!("WESTFY/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(seconds))
        .build()
        .map_err(|e| format!("network client: {e}"))
}

enum FetchOutcome {
    Unconfigured,
    UpToDate,
    Available(UpdateRelease),
}

fn fetch_latest() -> Result<FetchOutcome, String> {
    let Some(api) = active_releases_api() else {
        return Ok(FetchOutcome::Unconfigured);
    };
    let client = http_client(18)?;
    let release: ReleaseJson = client
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .header("Cache-Control", "no-cache")
        .send()
        .map_err(|e| format!("update check: {e}"))?
        .error_for_status()
        .map_err(|e| format!("update check: {e}"))?
        .json()
        .map_err(|e| format!("update check: {e}"))?;
    if !version_newer(&release.tag_name, CURRENT_VERSION) {
        return Ok(FetchOutcome::UpToDate);
    }
    let tag = release.tag_name.trim().to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let asset = if cfg!(target_os = "windows") {
        select_windows_asset(&release.assets, &version)
    } else {
        let wanted = asset_name(&version);
        release.assets.iter().find(|a| a.name == wanted)
    }
    .ok_or_else(|| format!("release {} has no matching asset", release.tag_name))?;
    if asset.size == 0 || asset.size > MAX_UPDATE_BYTES {
        return Err(tr("release asset has an invalid size").into());
    }
    let sha256 = if let Some(sums_asset) = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt") {
        let sums = client
            .get(&sums_asset.browser_download_url)
            .send()
            .map_err(|e| format!("checksum download: {e}"))?
            .error_for_status()
            .map_err(|e| format!("checksum download: {e}"))?
            .text()
            .map_err(|e| format!("checksum download: {e}"))?;
        checksum_from_sums(&sums, &asset.name)
            .or_else(|| digest_hex(asset.digest.as_deref()))
            .ok_or_else(|| format!("no checksum for {}", asset.name))?
    } else {
        digest_hex(asset.digest.as_deref())
            .ok_or_else(|| tr("release has no SHA256SUMS.txt").to_string())?
    };
    Ok(FetchOutcome::Available(UpdateRelease {
        version,
        asset: asset.name.clone(),
        url: asset.browser_download_url.clone(),
        size: asset.size,
        sha256,
    }))
}

fn update_dir() -> PathBuf {
    user_data::data_dir().join("updates")
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        ^ (std::process::id() as u128)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".westfy-write-{}", unique_suffix()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

struct DownloadProgress {
    bytes: AtomicU64,
    paused: AtomicBool,
    cancel: AtomicBool,
}

#[allow(dead_code)]
enum StagedInstall {
    ReplaceExe {
        stage: PathBuf,
        target: PathBuf,
        spawn: PathBuf,
        user_desktop: bool,
    },
    MacApp {
        new_app: PathBuf,
        target_app: PathBuf,
        script_dir: PathBuf,
    },
}

struct StagedUpdate {
    install: StagedInstall,
    cleanup: bool,
}

impl Drop for StagedUpdate {
    fn drop(&mut self) {
        if !self.cleanup {
            return;
        }
        match &self.install {
            StagedInstall::ReplaceExe { stage, .. } => {
                let _ = fs::remove_file(stage);
            }
            StagedInstall::MacApp {
                new_app,
                script_dir,
                ..
            } => {
                let _ = fs::remove_dir_all(new_app);
                let _ = fs::remove_dir_all(script_dir);
            }
        }
    }
}

fn download_to_part(
    release: &UpdateRelease,
    part: &Path,
    progress: &DownloadProgress,
) -> Result<(), String> {
    if let Some(parent) = part.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("updates folder: {e}"))?;
    }
    let client = http_client(1800)?;
    let mut response = client
        .get(&release.url)
        .send()
        .map_err(|e| format!("download: {e}"))?
        .error_for_status()
        .map_err(|e| format!("download: {e}"))?;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(part)
        .map_err(|e| format!("create update file: {e}"))?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        while progress.paused.load(Ordering::Relaxed) && !progress.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if progress.cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(tr("Canceled").into());
        }
        let n = match response.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(part);
                return Err(format!("download: {e}"));
            }
        };
        total = total.saturating_add(n as u64);
        if total > release.size || total > MAX_UPDATE_BYTES {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(tr("Downloaded update has an unexpected size").into());
        }
        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(format!("write update: {e}"));
        }
        hash.update(&buf[..n]);
        progress.bytes.store(total, Ordering::Relaxed);
    }
    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(part);
        return Err(format!("write update: {e}"));
    }
    drop(file);
    if total != release.size {
        let _ = fs::remove_file(part);
        return Err(format!(
            "Update size mismatch ({} vs {} bytes)",
            total, release.size
        ));
    }
    let hex: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if hex != release.sha256 {
        let _ = fs::remove_file(part);
        return Err(tr("Update checksum mismatch").into());
    }
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn finalize_update(_r: &UpdateRelease, _part: &Path) -> Result<(PathBuf, PathBuf, bool), String> {
    Err(tr("Automatic updates aren't supported on this platform").into())
}

#[cfg(target_os = "windows")]
fn finalize_update(_r: &UpdateRelease, part: &Path) -> Result<(PathBuf, PathBuf, bool), String> {
    // Strip the Setup trailer after SHA-256 verification so an installed copy launches directly as the player.
    let _ = strip_setup_trailer(part)?;
    let exe = std::env::current_exe().map_err(|e| format!("current exe: {e}"))?;
    let stage = exe.with_file_name(format!(
        "{}.{}.update",
        exe.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("WESTFY.exe"),
        unique_suffix()
    ));
    if fs::rename(part, &stage).is_err() {
        fs::copy(part, &stage).map_err(|e| format!("stage update: {e}"))?;
        let _ = fs::remove_file(part);
    }
    Ok((stage, exe, false))
}

#[cfg(target_os = "linux")]
fn finalize_update(_r: &UpdateRelease, part: &Path) -> Result<(PathBuf, PathBuf, bool), String> {
    use std::os::unix::fs::PermissionsExt;
    let exe = std::env::current_exe().map_err(|e| format!("current exe: {e}"))?;
    let (target, user_desktop) = if let Some(app) = own_appimage() {
        (app, false)
    } else if exe.parent().is_some_and(dir_writable)
        && exe.parent().is_some_and(|p| p != Path::new("/usr/bin"))
        && exe.parent().is_some_and(|p| p != Path::new("/usr/sbin"))
    {
        (exe.clone(), false)
    } else {
        (update_dir().join("WESTFY"), true)
    };
    let parent = target
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(update_dir);
    fs::create_dir_all(&parent).map_err(|e| format!("updates folder: {e}"))?;
    let stage = parent.join(format!(
        ".{}.{}.update",
        target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("WESTFY"),
        unique_suffix()
    ));
    if fs::rename(part, &stage).is_err() {
        fs::copy(part, &stage).map_err(|e| format!("stage update: {e}"))?;
        let _ = fs::remove_file(part);
    }
    let _ = fs::set_permissions(&stage, fs::Permissions::from_mode(0o755));
    Ok((stage, target, user_desktop))
}

#[cfg(target_os = "macos")]
fn mac_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current exe: {e}"))?;
    for ancestor in exe.ancestors() {
        if ancestor.extension().and_then(|e| e.to_str()) == Some("app") {
            return Ok(ancestor.to_path_buf());
        }
    }
    Err("WESTFY is not running from a .app bundle".into())
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn sh_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

/// Swaps the app once this process has ended. The old app is only moved aside
/// until the new one is in place, and comes back if that fails.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn mac_update_script(pid: u32, new_app: &Path, target: &Path, script_dir: &Path) -> String {
    let backup = target.with_extension(format!("{}.previous", unique_suffix()));
    format!(
        r#"#!/bin/sh
NEW={new}
APP={app}
OLD={old}
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
if [ -d "$NEW" ]; then
    mkdir -p "$(dirname "$APP")"
    if [ ! -e "$APP" ] || mv "$APP" "$OLD"; then
        if mv "$NEW" "$APP"; then
            rm -rf "$OLD"
        else
            rm -rf "$APP"
            [ ! -e "$OLD" ] || mv "$OLD" "$APP"
        fi
    fi
fi
open "$APP"
rm -rf {dir}
"#,
        new = sh_quote(new_app),
        app = sh_quote(target),
        old = sh_quote(&backup),
        dir = sh_quote(script_dir),
    )
}

#[cfg(target_os = "macos")]
fn finalize_update(r: &UpdateRelease, part: &Path) -> Result<StagedInstall, String> {
    let work = update_dir();
    fs::create_dir_all(&work).map_err(|e| format!("updates folder: {e}"))?;
    let extract = work.join(format!("extract-{}", unique_suffix()));
    fs::create_dir_all(&extract).map_err(|e| format!("updates folder: {e}"))?;
    let status = std::process::Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(part)
        .arg(&extract)
        .status()
        .map_err(|e| format!("unzip update: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&extract);
        let _ = fs::remove_file(part);
        return Err(tr("Couldn't unpack the update").into());
    }
    let mut app = None;
    if let Ok(entries) = fs::read_dir(&extract) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("app") {
                app = Some(path);
                break;
            }
        }
    }
    let Some(found) = app else {
        let _ = fs::remove_dir_all(&extract);
        let _ = fs::remove_file(part);
        return Err(tr("Update archive has no WESTFY.app").into());
    };
    let new_app = work.join(format!("WESTFY-{}.app", r.version));
    if new_app.exists() {
        let _ = fs::remove_dir_all(&new_app);
    }
    fs::rename(&found, &new_app).map_err(|e| format!("stage app: {e}"))?;
    let _ = fs::remove_dir_all(&extract);
    let _ = fs::remove_file(part);

    let current = mac_app_bundle()?;
    let parent = current.parent().ok_or("invalid app location")?;
    let target_app = if dir_writable(parent) {
        current
    } else {
        let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
        let fallback = PathBuf::from(home).join("Applications").join("WESTFY.app");
        fs::create_dir_all(fallback.parent().unwrap_or(Path::new("/Applications")))
            .map_err(|e| format!("Applications folder: {e}"))?;
        fallback
    };
    let script_dir = work.join(format!("helper-{}", unique_suffix()));
    fs::create_dir_all(&script_dir).map_err(|e| format!("updates folder: {e}"))?;
    let script = script_dir.join("update.sh");
    let content = mac_update_script(std::process::id(), &new_app, &target_app, &script_dir);
    fs::write(&script, content).map_err(|e| format!("write updater helper: {e}"))?;
    Ok(StagedInstall::MacApp {
        new_app,
        target_app,
        script_dir,
    })
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn stage_update(
    r: &UpdateRelease,
    part: &Path,
    _progress: &DownloadProgress,
) -> Result<StagedUpdate, String> {
    let (stage, target, desktop) = finalize_update(r, part)?;
    Ok(StagedUpdate {
        install: StagedInstall::ReplaceExe {
            stage,
            target,
            spawn: target.clone(),
            user_desktop: desktop,
        },
        cleanup: true,
    })
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn stage_update(
    _r: &UpdateRelease,
    part: &Path,
    _progress: &DownloadProgress,
) -> Result<StagedUpdate, String> {
    let (stage, target, user_desktop) = finalize_update(_r, part)?;
    let spawn = target.clone();
    Ok(StagedUpdate {
        install: StagedInstall::ReplaceExe {
            stage,
            target,
            spawn,
            user_desktop,
        },
        cleanup: true,
    })
}

#[cfg(target_os = "macos")]
fn stage_update(
    r: &UpdateRelease,
    part: &Path,
    _progress: &DownloadProgress,
) -> Result<StagedUpdate, String> {
    Ok(StagedUpdate {
        install: finalize_update(r, part)?,
        cleanup: true,
    })
}

fn download_update(r: &UpdateRelease, progress: &DownloadProgress) -> Result<StagedUpdate, String> {
    let part = update_dir().join(format!("{}.{}.part", r.asset, unique_suffix()));
    download_to_part(r, &part, progress)?;
    match stage_update(r, &part, progress) {
        Ok(staged) => Ok(staged),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

#[cfg(target_os = "linux")]
fn write_user_desktop(exe: &Path) {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        });
    let Some(base) = base else { return };
    let dir = base.join("applications");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let exec = exe.to_string_lossy().replace('"', "\\\"");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=WESTFY\nComment=Independent Spotify client\nExec=\"{exec}\"\nIcon=westfy\nTerminal=false\nCategories=AudioVideo;Audio;Player;\n"
    );
    let _ = fs::write(dir.join("westfy.desktop"), text);
}

fn prune_previous() {
    // Backups are next to the .AppImage, not inside the mount.
    #[cfg(target_os = "linux")]
    if let Some(app) = own_appimage() {
        return prune_backups(&app);
    }
    if let Ok(exe) = std::env::current_exe() {
        prune_backups(&exe)
    }
}

fn prune_backups(exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    let Some(name) = exe.file_name().and_then(|s| s.to_str()) else {
        return;
    };
    let prefix = format!("{name}.");
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name();
        let Some(name) = file.to_str() else { continue };
        if name.starts_with(&prefix) && name.ends_with(".previous") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl StagedUpdate {
    fn install(&mut self) -> Result<(), String> {
        match &self.install {
            StagedInstall::ReplaceExe {
                stage,
                target,
                spawn,
                user_desktop,
            } => {
                let backup = target.with_file_name(format!(
                    "{}.{}.previous",
                    target
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("WESTFY"),
                    unique_suffix()
                ));
                if target.exists() {
                    fs::rename(target, &backup).map_err(|e| format!("replace old version: {e}"))?;
                }
                if let Err(e) = fs::rename(stage, target) {
                    if backup.exists() {
                        let _ = fs::rename(&backup, target);
                    }
                    return Err(format!("install update: {e}"));
                }
                if let Err(e) = std::process::Command::new(spawn)
                    .arg("--replace-instance")
                    .spawn()
                {
                    let _ = fs::remove_file(target);
                    if backup.exists() {
                        let _ = fs::rename(&backup, target);
                    }
                    return Err(format!("launch updated version: {e}"));
                }
                #[cfg(target_os = "linux")]
                if *user_desktop {
                    write_user_desktop(target);
                }
                #[cfg(not(target_os = "linux"))]
                let _ = user_desktop;
                self.cleanup = false;
                Ok(())
            }
            StagedInstall::MacApp {
                new_app,
                target_app,
                script_dir,
            } => {
                let script = script_dir.join("update.sh");
                std::process::Command::new("/bin/sh")
                    .arg(&script)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|e| format!("launch updater helper: {e}"))?;
                self.cleanup = false;
                let _ = (new_app, target_app);
                Ok(())
            }
        }
    }
}

struct Transfer {
    progress: Arc<DownloadProgress>,
    rx: Receiver<Result<StagedUpdate, String>>,
}

pub struct Updater {
    check_rx: Option<Receiver<Result<FetchOutcome, String>>>,
    manual: bool,
    available: Option<UpdateRelease>,
    offer: Option<UpdateRelease>,
    transfer: Option<Transfer>,
    ready: Option<StagedUpdate>,
    auto_install: bool,
    /// The new version has started and takes over once this one is gone.
    pub installed: bool,
    failed: Option<String>,
    status: String,
    opened: f64,
    closing_at: Option<f64>,
    restarting: bool,
    last_check: Option<std::time::Instant>,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            check_rx: None,
            manual: false,
            available: None,
            offer: None,
            transfer: None,
            ready: None,
            auto_install: false,
            installed: false,
            failed: None,
            status: String::new(),
            opened: 0.,
            closing_at: None,
            restarting: false,
            last_check: None,
        }
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        if let Some(t) = &self.transfer {
            t.progress.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Updater {
    pub fn check(&mut self, manual: bool) {
        if self.check_rx.is_some() || self.transfer.is_some() {
            return;
        }
        if self.offer.is_some() && self.closing_at.is_none() && manual {
            return;
        }
        if self.closing_at.is_some() {
            self.offer = None;
            self.closing_at = None;
        }
        self.failed = None;
        self.ready = None;
        self.status = tr("Checking for updates…").into();
        self.manual = manual;
        self.last_check = Some(std::time::Instant::now());
        let (tx, rx) = mpsc::channel();
        self.check_rx = Some(rx);
        std::thread::spawn(move || {
            if !manual {
                std::thread::sleep(Duration::from_secs(2));
            }
            prune_previous();
            let _ = tx.send(fetch_latest());
        });
    }

    /// Called from Settings. Returns true when a check was started.
    pub fn check_now(&mut self) -> bool {
        if self.check_rx.is_some() || self.transfer.is_some() {
            return false;
        }
        self.check(true);
        true
    }

    pub fn available_version(&self) -> Option<&str> {
        self.available.as_ref().map(|r| r.version.as_str())
    }

    pub fn start_one_click_update(&mut self, now: f64) {
        let Some(release) = self.available.clone().or_else(|| self.offer.clone()) else {
            return;
        };
        self.offer = Some(release.clone());
        self.closing_at = None;
        self.opened = now;
        self.auto_install = true;
        if self.ready.is_none() && self.transfer.is_none() {
            self.start_download(release);
        }
    }

    pub fn install_from_local_file(&mut self, source: &Path, ctx: &mut Context) {
        let work = update_dir();
        if let Err(e) = fs::create_dir_all(&work) {
            ctx.toast(Some(Icon::Warning), &e.to_string());
            return;
        }
        let part = work.join(format!("local-{}.exe", unique_suffix()));
        if let Err(e) = fs::copy(source, &part) {
            ctx.toast(Some(Icon::Warning), &e.to_string());
            return;
        }
        let dummy = UpdateRelease {
            version: CURRENT_VERSION.to_owned(),
            asset: part
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("WESTFY.exe")
                .to_owned(),
            url: String::new(),
            size: 0,
            sha256: String::new(),
        };
        let progress = DownloadProgress {
            bytes: AtomicU64::new(0),
            paused: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        };
        match stage_update(&dummy, &part, &progress) {
            Ok(mut staged) => match staged.install() {
                Ok(()) => {
                    self.installed = true;
                    self.restarting = true;
                    self.status = tr("Installing update…").into();
                    ctx.host_commands
                        .push(rust_glass::context::HostCommand::Close);
                }
                Err(e) => {
                    drop(staged);
                    let _ = fs::remove_file(&part);
                    self.failed = Some(e);
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t install the update"));
                }
            },
            Err(e) => {
                let _ = fs::remove_file(&part);
                self.failed = Some(e);
                ctx.toast(Some(Icon::Warning), tr("Couldn’t install the update"));
            }
        }
    }

    pub fn visible(&self) -> bool {
        self.offer.is_some() && self.closing_at.is_none()
    }

    pub fn checking(&self) -> bool {
        self.check_rx.is_some()
    }

    pub fn restarting(&self) -> bool {
        self.restarting
    }

    pub fn summary(&self) -> String {
        if self.checking() {
            return tr("Checking for updates…").into();
        }
        if let Some(t) = &self.transfer {
            let total = self.offer.as_ref().map_or(1, |r| r.size.max(1));
            let pct = (t.progress.bytes.load(Ordering::Relaxed) as f32 / total as f32 * 100.)
                .clamp(0., 100.);
            return tf(
                "Downloading update… {pct}%",
                &[("pct", &format!("{pct:.0}"))],
            );
        }
        if self.ready.is_some() {
            return tr("Update ready to install").into();
        }
        if self.failed.is_some() {
            return tr("Couldn’t update. Try again.").into();
        }
        if let Some(r) = &self.available {
            return tf(
                "Update available: WESTFY {version}",
                &[("version", &r.version)],
            );
        }
        if self.status.is_empty() {
            tr("Updates arrive through GitHub Releases").into()
        } else {
            self.status.clone()
        }
    }

    pub fn dismiss(&mut self, now: f64) {
        if self.offer.is_none() || self.closing_at.is_some() {
            return;
        }
        if let Some(t) = self.transfer.take() {
            t.progress.cancel.store(true, Ordering::Relaxed);
        }
        self.ready = None;
        self.failed = None;
        self.auto_install = false;
        self.status.clear();
        self.closing_at = Some(now);
    }

    fn start_download(&mut self, release: UpdateRelease) {
        if self.transfer.is_some() || self.ready.is_some() {
            return;
        }
        self.failed = None;
        let progress = Arc::new(DownloadProgress {
            bytes: AtomicU64::new(0),
            paused: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::channel();
        let p = progress.clone();
        let r = release.clone();
        std::thread::spawn(move || {
            let _ = tx.send(download_update(&r, &p));
        });
        self.transfer = Some(Transfer { progress, rx });
    }

    pub fn show(&mut self, ctx: &mut Context, reduce: bool) -> bool {
        let now = ctx.time;
        if self.check_rx.is_none()
            && self.transfer.is_none()
            && self.ready.is_none()
            && !self.restarting
            && self
                .last_check
                .is_some_and(|at| at.elapsed() >= RECHECK_INTERVAL)
        {
            self.check(false);
        }
        // Poll the background update check.
        if self.check_rx.is_some() {
            let polled = match self.check_rx.as_ref().unwrap().try_recv() {
                Ok(r) => Some(Ok(r)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(tr("update check stopped").to_string()))
                }
            };
            match polled {
                None => ctx.request_repaint_after(Duration::from_millis(120)),
                Some(result) => {
                    self.check_rx = None;
                    match result {
                        Ok(Ok(FetchOutcome::Available(release))) => {
                            self.status = tf(
                                "Update available: WESTFY {version}",
                                &[("version", &release.version)],
                            );
                            self.available = Some(release.clone());
                            self.offer = Some(release);
                            self.opened = now;
                            self.closing_at = None;
                            self.failed = None;
                            self.ready = None;
                        }
                        Ok(Ok(FetchOutcome::UpToDate)) => {
                            self.available = None;
                            self.status = tr("WESTFY is up to date").into();
                            if self.manual {
                                ctx.toast(Some(Icon::Check), tr("WESTFY is up to date"));
                            }
                        }
                        Ok(Ok(FetchOutcome::Unconfigured)) => {
                            self.status = if self.manual {
                                ctx.toast(
                                    Some(Icon::Warning),
                                    tr("Update repository isn’t set (e.g. owner/westfy)"),
                                );
                                tr("Update repository isn’t set (e.g. owner/westfy)").into()
                            } else {
                                String::new()
                            };
                        }
                        Ok(Err(_)) | Err(_) => {
                            self.status = tr("Couldn’t check for updates").into();
                            if self.manual {
                                ctx.toast(Some(Icon::Warning), tr("Couldn’t check for updates"));
                            }
                        }
                    }
                }
            }
        }
        // Poll the active download.
        if self.transfer.is_some() {
            let polled = match self.transfer.as_ref().unwrap().rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(tr("update download stopped").to_string()))
                }
            };
            match polled {
                None => ctx.request_repaint_after(Duration::from_millis(50)),
                Some(result) => {
                    self.transfer = None;
                    match result {
                        Ok(mut staged) => {
                            if self.auto_install {
                                self.auto_install = false;
                                match staged.install() {
                                    Ok(()) => {
                                        self.installed = true;
                                        self.restarting = true;
                                        self.status = tr("Installing update…").into();
                                        ctx.host_commands
                                            .push(rust_glass::context::HostCommand::Close);
                                    }
                                    Err(e) => {
                                        drop(staged);
                                        self.failed = Some(e);
                                        self.status = tr("Couldn’t install the update").into();
                                    }
                                }
                            } else {
                                self.ready = Some(staged);
                                self.failed = None;
                                self.status = tr("Update ready to install").into();
                            }
                        }
                        Err(e) => {
                            self.auto_install = false;
                            self.failed = Some(e);
                            self.status = tr("Couldn’t download the update").into();
                        }
                    }
                }
            }
        }
        if self.offer.is_none() {
            return false;
        }
        let open = self.closing_at.is_none();
        let t = if reduce {
            if open {
                1.
            } else {
                0.
            }
        } else if let Some(start) = self.closing_at {
            (1. - stage::phase(now, start, 0.20)).clamp(0., 1.)
        } else {
            stage::phase(now, self.opened, 0.24)
        };
        if !open && t <= 0.001 {
            self.offer = None;
            self.closing_at = None;
            self.failed = None;
            self.ready = None;
            self.status.clear();
            return false;
        }
        if t < 1. {
            ctx.request_repaint();
        }
        let release = self.offer.clone().unwrap();
        let screen = ctx.screen;
        let area = Rect::from_center_size(screen.center(), vec2(446., 274.));
        let layer = ctx.layer(Id::new("update-modal-scrim"), Order::Modal);
        ctx.interact(
            Id::new("update-modal-block"),
            screen,
            screen,
            layer,
            Sense::Click,
        );
        {
            let mut p = ctx.painter(layer, screen);
            if !reduce && t > 0.01 {
                p.blur(screen, 0., 16. * t);
            }
            p.fill(screen, 0., Color::black(0.48 * t));
        }
        let panel_rect = area.scale_from_center(1. - 0.05 * (1. - t), 1. - 0.05 * (1. - t));
        let mut clicked_primary = false;
        let mut clicked_secondary = false;
        let downloading = self.transfer.is_some();
        let ready = self.ready.is_some();
        let failed = self.failed.is_some();
        let fraction = self
            .offer
            .as_ref()
            .map(|r| {
                self.transfer.as_ref().map_or(0., |t| {
                    (t.progress.bytes.load(Ordering::Relaxed) as f32 / r.size.max(1) as f32)
                        .clamp(0., 1.)
                })
            })
            .unwrap_or(0.);
        let paused = self
            .transfer
            .as_ref()
            .is_some_and(|t| t.progress.paused.load(Ordering::Relaxed));
        Panel::new(("update-modal", self.opened.to_bits()), panel_rect)
            .presence(t)
            .order(Order::Popup)
            .padding(0.)
            .corner(30.)
            .show(ctx, |ui| {
                ui.opacity = t;
                let full = ui.available();
                ui.painter().gradient(
                    full,
                    30.,
                    Color::hex(0x2a335f).fade(0.76),
                    Color::hex(0x0b0c1a).fade(0.86),
                    vec2(0.16, 1.),
                );
                ui.painter().stroke(full, 30., 1., Color::white(0.17));
                // Soft top highlight like the FearLink update glass.
                ui.painter().gradient(
                    rect(full.left() + 28., full.top() + 1., full.width() - 56., 70.),
                    0.,
                    Color::hex(0x7b9aff).fade(0.10),
                    Color::TRANSPARENT,
                    vec2(0., 1.),
                );
                center(
                    ui,
                    sub(full, 16., 24., full.width() - 32., 40.),
                    tr("Update Available"),
                    27.,
                    Weight::Bold,
                    WHITE,
                );
                let detail = if downloading {
                    format!(
                        "{}  ·  {:.0}%",
                        if paused {
                            tr("Paused")
                        } else {
                            tr("Downloading update")
                        },
                        fraction * 100.
                    )
                } else if ready {
                    tf(
                        "WESTFY {version}  ·  Download complete",
                        &[("version", &release.version)],
                    )
                } else if failed {
                    tr("Couldn’t download the update").to_string()
                } else {
                    tf(
                        "WESTFY {version}  ·  {size} MB",
                        &[
                            ("version", &release.version),
                            ("size", &format!("{:.1}", release.size as f64 / 1_000_000.)),
                        ],
                    )
                };
                center(
                    ui,
                    sub(full, 16., 66., full.width() - 32., 24.),
                    &detail,
                    14.5,
                    Weight::Medium,
                    Color::white(0.64),
                );
                let primary_label = if downloading {
                    if paused {
                        tr("Resume")
                    } else {
                        tr("Pause")
                    }
                } else if ready {
                    tr("Update & Restart")
                } else if failed {
                    tr("Try Again")
                } else {
                    tr("Update Now")
                };
                clicked_primary = update_primary(
                    ui,
                    sub(full, 26., 112., full.width() - 52., 58.),
                    primary_label,
                    downloading,
                    fraction,
                    paused,
                );
                let secondary = if downloading {
                    tr("Cancel")
                } else if ready {
                    tr("Not Now")
                } else {
                    tr("Not Now")
                };
                clicked_secondary =
                    update_secondary(ui, sub(full, 26., 188., full.width() - 52., 52.), secondary);
            });
        if clicked_primary && open {
            if let Some(t) = &self.transfer {
                let now_paused = !t.progress.paused.load(Ordering::Relaxed);
                t.progress.paused.store(now_paused, Ordering::Relaxed);
            } else if self.ready.is_some() {
                let mut staged = self.ready.take().unwrap();
                match staged.install() {
                    Ok(()) => {
                        self.installed = true;
                        self.restarting = true;
                        ctx.host_commands
                            .push(rust_glass::context::HostCommand::Close);
                    }
                    Err(e) => {
                        drop(staged);
                        self.failed = Some(e);
                        self.status = tr("Couldn’t install the update").into();
                    }
                }
            } else if let Some(release) = self.offer.clone() {
                self.auto_install = true;
                self.start_download(release);
            }
            ctx.request_repaint();
        }
        if clicked_secondary && open {
            self.dismiss(now);
            ctx.request_repaint();
        }
        true
    }
}

pub(super) fn update_primary(
    ui: &mut Ui,
    slot: Rect,
    label: &str,
    downloading: bool,
    progress: f32,
    paused: bool,
) -> bool {
    let id = ui.make_id("update-primary");
    let t = ui
        .ctx
        .animate_bool(id.with("collapse"), downloading, Tuning::new(0.32, 1.0))
        .clamp(0., 1.);
    let r = Rect::from_center_size(
        slot.center(),
        vec2(slot.width() + (58. - slot.width()) * t, 58. - 4. * t),
    );
    let response = ui.interact(id, r, Sense::Click);
    if ui.enabled {
        ui.ctx.focusable(id);
    }
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(label);
    }
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("down"), response.held, Tuning::PRESS);
    let f = ui
        .ctx
        .animate(id.with("progress"), progress, Tuning::new(0.18, 1.0))
        .clamp(0., 1.);
    let a = slot.center();
    let angle = if ui.ctx.theme.reduce_motion {
        0.
    } else {
        ui.ctx.time as f32 * 5.
    };
    if downloading && !paused && progress == 0. && !ui.ctx.theme.reduce_motion {
        ui.ctx.request_repaint();
    }
    let body = r.shrink(press * 1.5);
    let theme = css::active();
    let op = theme.button_opacity.unwrap_or(1.0);
    let fg = theme.button_active_color.unwrap_or(Color::WHITE).fade(op);
    {
        let mut p = ui.painter();
        if t < 0.98 {
            let default_base = Color::hex(0x4f95ff).lerp(Color::hex(0x6cb2ff), hover);
            let default_bottom = Color::hex(0x2f70f2).lerp(Color::hex(0x4e92ff), hover);
            let base = theme
                .button_active_bg
                .map(|c| c.lerp(Color::white(c.a), hover * 0.14))
                .unwrap_or(default_base)
                .fade(op);
            let bottom = theme
                .button_active_bg_bottom
                .or(theme.button_active_bg)
                .map(|c| c.lerp(Color::white(c.a), hover * 0.14))
                .unwrap_or(default_bottom)
                .fade(op);
            let glow = theme
                .button_active_bg
                .unwrap_or(Color::hex(0x3f7dff))
                .fade((0.28 + 0.12 * hover) * (1. - t) * op);
            let border = theme
                .button_border
                .unwrap_or_else(|| Color::white(0.18 * (1. - t)))
                .fade(op);
            p.shadow(body, Corner::Capsule, 15., glow);
            p.gradient(body, Corner::Capsule, base, bottom, vec2(0.15, 1.));
            p.stroke(body, Corner::Capsule, 1., border);
        }
        if t > 0.01 {
            let c = Color::white(t);
            let track = Color::white(0.20 * t);
            p.arc(a, 18., 3.4, 0., std::f32::consts::TAU, track, track);
            if downloading && progress == 0. && !paused {
                p.arc(a, 18., 3.4, angle, 1.5, Color::TRANSPARENT, c);
            } else {
                p.arc(
                    a,
                    18.,
                    3.4,
                    -std::f32::consts::FRAC_PI_2,
                    f * std::f32::consts::TAU,
                    c,
                    c,
                );
                let icon = if paused { Icon::Play } else { Icon::Pause };
                p.icon(a, 16., icon, c);
            }
        }
    }
    if t < 0.6 {
        let alpha = ((0.6 - t) / 0.6).clamp(0., 1.);
        center(ui, body, label, 18., Weight::Bold, fg.fade(alpha));
    }
    ui.focus_ring(id, r, Corner::Capsule);
    response.clicked()
}

pub(super) fn update_secondary(ui: &mut Ui, slot: Rect, label: &str) -> bool {
    let id = ui.make_id("update-secondary");
    let response = ui.interact(id, slot, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, slot) {
        n.label(label);
    }
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("down"), response.held, Tuning::PRESS);
    let body = slot.shrink(press * 1.5);
    let theme = css::active();
    let op = theme.button_opacity.unwrap_or(1.0);
    let base_top = theme
        .button_bg
        .unwrap_or_else(|| Color::white(0.13 + 0.07 * hover));
    let base_bottom = theme
        .button_bg_bottom
        .or(theme.button_bg)
        .unwrap_or_else(|| Color::white(0.085 + 0.06 * hover));
    let (top, bottom) = if let Some(hov) = theme.button_hover_bg {
        (base_top.lerp(hov, hover), base_bottom.lerp(hov, hover))
    } else {
        (base_top, base_bottom)
    };
    let border = theme
        .button_border
        .unwrap_or_else(|| Color::white(0.10 + 0.08 * hover))
        .fade(op);
    let fg = theme
        .button_color
        .unwrap_or_else(|| Color::WHITE.fade(0.94))
        .fade(op);
    let mut p = ui.painter();
    p.gradient(
        body,
        Corner::Capsule,
        top.fade(op),
        bottom.fade(op),
        vec2(0.15, 1.),
    );
    p.stroke(body, Corner::Capsule, 1., border);
    drop(p);
    center(ui, body, label, 17., Weight::Bold, fg);
    ui.focus_ring(id, slot, Corner::Capsule);
    response.clicked()
}

// Keep the short in-app list available offline, including for manual upgrades.
fn highlights() -> impl Iterator<Item = &'static str> {
    [
        tr("Native WESTFY Discord Rich Presence with logo badge & download button"),
        tr("Configurable Discord Application ID and automatic GitHub Releases updates"),
        tr("Windows-first low-RAM build with Liquid Glass & Spotify themes"),
    ]
    .into_iter()
}

fn pending_news(dir: &Path, current: &str) -> bool {
    let path = dir.join("last-version");
    match fs::read_to_string(&path) {
        Ok(old) => version_newer(current, &old),
        // Versions through 0.1.2 saved preferences but no version marker.
        Err(_) if dir.join("interface.json").is_file() || dir.join("prefs.json").is_file() => true,
        Err(_) => {
            remember_version(dir, current);
            false
        }
    }
}

fn remember_version(dir: &Path, current: &str) {
    let tmp = dir.join(format!("last-version.{}.tmp", unique_suffix()));
    if fs::create_dir_all(dir)
        .and_then(|_| fs::write(&tmp, current))
        .and_then(|_| fs::rename(&tmp, dir.join("last-version")))
        .is_err()
    {
        let _ = fs::remove_file(tmp);
    }
}

#[derive(Default)]
pub(super) struct News {
    opened: Option<f64>,
    closing: Option<f64>,
    pending: Option<PathBuf>,
}

impl News {
    pub fn startup() -> Option<Self> {
        if cfg!(test) {
            return None;
        }
        let dir = user_data::data_dir();
        pending_news(&dir, CURRENT_VERSION).then_some(Self {
            pending: Some(dir),
            ..Self::default()
        })
    }

    pub fn visible(&self) -> bool {
        self.opened.is_some()
    }

    pub fn show(&mut self, ctx: &mut Context) -> bool {
        let now = ctx.time;
        let open = *self.opened.get_or_insert(now);
        let t = if ctx.theme.reduce_motion {
            if self.closing.is_some() {
                return true;
            }
            1.
        } else if let Some(start) = self.closing {
            1. - stage::phase(now, start, 0.18)
        } else {
            stage::phase(now, open, 0.36)
        };
        if self.closing.is_some() && t <= 0.001 {
            return true;
        }
        if t < 1. || self.closing.is_some() {
            ctx.request_repaint();
        }
        let screen = ctx.screen;
        let layer = ctx.layer(Id::new("news-scrim"), Order::Modal);
        let top = if chrome::OWN_FRAME { 36. } else { 0. };
        let body = sub(screen, 0., top, screen.width(), screen.height() - top);
        ctx.interact(Id::new("news-block"), body, screen, layer, Sense::Click);
        let blur = !ctx.theme.reduce_motion && ctx.quality != Quality::Low;
        let mut p = ctx.painter(layer, screen);
        if blur && t > 0.01 {
            p.blur(body, 0., 6. * t);
        }
        p.fill(body, 0., Color::black(0.42 * t));
        drop(p);
        let mut done = ctx.input.take_key(Key::Escape)
            || ctx.input.take_key(Key::Enter)
            || ctx.input.take_key(Key::Space);
        welcome_panel("updated", screen, t, 0.)
            .order(Order::Popup)
            .show(ctx, |ui| {
                let a = ui.available();
                welcome_header(
                    ui,
                    tr("WESTFY updated"),
                    &tf("What’s new in {version}", &[("version", CURRENT_VERSION)]),
                    t,
                    false,
                );
                let first = 201. - (highlights().count() as f32 - 1.) * 20.;
                for (i, line) in highlights().enumerate() {
                    let y = first + i as f32 * 40.;
                    ui.painter()
                        .icon(sub(a, 22., y, 24., 32.).center(), 17., Icon::Check, accent_color());
                    text(
                        ui,
                        sub(a, 56., y, a.width() - 62., 32.),
                        line,
                        15.,
                        Weight::Medium,
                        WHITE,
                    );
                }
                done |= update_primary(
                    ui,
                    sub(a, 0., 306., a.width(), 58.),
                    tr("OK"),
                    false,
                    0.,
                    false,
                );
            });
        if t >= 0.95 || done {
            if let Some(dir) = self.pending.take() {
                remember_version(&dir, CURRENT_VERSION);
            }
        }
        if done {
            self.closing.get_or_insert(now);
            ctx.request_repaint();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_once_after_upgrade_only() {
        let dir = std::env::temp_dir().join(format!("rustify-news-{}", unique_suffix()));
        assert!(!pending_news(&dir, "0.1.2"));
        assert!(pending_news(&dir, "0.1.3"));
        assert_eq!(
            fs::read_to_string(dir.join("last-version")).unwrap(),
            "0.1.2"
        );
        remember_version(&dir, "0.1.3");
        assert!(!pending_news(&dir, "0.1.3"));
        assert!(!pending_news(&dir, "0.1.2"));
        assert!(!pending_news(&dir, "0.1.3"));
        fs::remove_file(dir.join("last-version")).unwrap();
        fs::write(dir.join("interface.json"), "{}").unwrap();
        assert!(pending_news(&dir, CURRENT_VERSION));
        remember_version(&dir, CURRENT_VERSION);
        assert!(!pending_news(&dir, CURRENT_VERSION));
        fs::remove_dir_all(dir).unwrap();
        assert!((1..=3).contains(&highlights().count()));
    }

    #[test]
    fn compares_versions() {
        assert!(version_newer("v0.2.0", "0.1.0"));
        assert!(version_newer("0.2.10", "0.2.9"));
        assert!(!version_newer("v0.2.0", "0.2.0"));
        assert!(!version_newer("0.1.9", "0.2.0"));
        assert_eq!(parse_version("v1.2.3-beta"), (1, 2, 3));
    }

    #[test]
    fn parses_sha256sums() {
        let h = "a".repeat(64);
        let text = format!(
            "{h}  WESTFY-0.2.0-windows-x86_64.exe\n{}  *other.zip\n",
            "b".repeat(64)
        );
        assert_eq!(
            checksum_from_sums(&text, "WESTFY-0.2.0-windows-x86_64.exe").as_deref(),
            Some(h.as_str())
        );
        assert_eq!(checksum_from_sums(&text, "other.zip"), Some("b".repeat(64)));
        assert_eq!(checksum_from_sums(&text, "missing"), None);
        assert_eq!(checksum_from_sums("nothex  x", "x"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_the_appimage_we_run_from_is_ours() {
        let dir = std::env::temp_dir().join(format!("rustify-appimage-{}", unique_suffix()));
        let (mount, other) = (dir.join("mount"), dir.join("other"));
        fs::create_dir_all(&mount).unwrap();
        fs::create_dir_all(&other).unwrap();
        let exe = mount.canonicalize().unwrap().join("usr/bin/Rustify");
        let app = dir.join("Rustify.AppImage");
        assert_eq!(appimage_of(&exe, app.clone(), &mount), Some(app.clone()));
        assert_eq!(appimage_of(&exe, app.clone(), &other), None);
        assert_eq!(appimage_of(&exe, app.clone(), Path::new("/")), None);
        assert_eq!(appimage_of(&exe, app, &dir.join("gone")), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn backups_of_other_programs_stay() {
        let dir = std::env::temp_dir().join(format!("rustify-backups-{}", unique_suffix()));
        fs::create_dir_all(&dir).unwrap();
        let app = dir.join("Rustify.AppImage");
        let old = dir.join("Rustify.AppImage.123.previous");
        let foreign = dir.join("Editor.AppImage.123.previous");
        for path in [&app, &old, &foreign] {
            fs::write(path, "x").unwrap();
        }
        prune_backups(&app);
        assert!(app.exists() && !old.exists() && foreign.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn asset_name_has_release_version() {
        let n = asset_name("0.2.0");
        assert!(n.contains("0.2.0"));
    }

    #[test]
    fn resolves_update_repositories_and_digests() {
        assert_eq!(resolve_releases_api(""), None);
        assert_eq!(
            resolve_releases_api("alkan/westfy").as_deref(),
            Some("https://api.github.com/repos/alkan/westfy/releases/latest")
        );
        assert_eq!(
            resolve_releases_api("https://github.com/alkan/westfy/").as_deref(),
            Some("https://api.github.com/repos/alkan/westfy/releases/latest")
        );
        assert_eq!(
            resolve_releases_api("https://api.github.com/repos/alkan/westfy/releases/latest")
                .as_deref(),
            Some("https://api.github.com/repos/alkan/westfy/releases/latest")
        );
        assert_eq!(
            resolve_releases_api(DEFAULT_GITHUB_REPO).as_deref(),
            Some("https://api.github.com/repos/lzoyncode/WESTFY/releases/latest")
        );
        let h = "f".repeat(64);
        assert_eq!(digest_hex(Some(&format!("sha256:{h}"))).as_deref(), Some(h.as_str()));
        assert_eq!(digest_hex(Some("sha256:bad")), None);
    }

    #[test]
    fn selects_portable_or_setup_windows_asset() {
        let setup = AssetJson {
            name: "WESTFY-0.2.0-windows-x86_64-Setup.exe".into(),
            browser_download_url: "https://example.invalid/setup".into(),
            size: 100,
            digest: None,
        };
        let portable = AssetJson {
            name: "WESTFY-0.2.0-windows-x86_64.exe".into(),
            browser_download_url: "https://example.invalid/portable".into(),
            size: 100,
            digest: None,
        };
        assert_eq!(
            select_windows_asset(&[setup.clone()], "0.2.0").map(|a| a.name.as_str()),
            Some("WESTFY-0.2.0-windows-x86_64-Setup.exe")
        );
        assert_eq!(
            select_windows_asset(&[setup, portable], "0.2.0").map(|a| a.name.as_str()),
            Some("WESTFY-0.2.0-windows-x86_64.exe")
        );
    }

    #[test]
    fn strips_setup_trailer_from_installer_payload() {
        let dir = std::env::temp_dir().join(format!("westfy-trailer-{}", unique_suffix()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("WESTFY-Setup.exe");
        let payload = b"MZ-test-portable-payload";
        fs::write(&file, [payload.as_slice(), SETUP_TRAILER].concat()).unwrap();
        assert!(strip_setup_trailer(&file).unwrap());
        assert_eq!(fs::read(&file).unwrap(), payload);
        assert!(!strip_setup_trailer(&file).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    /// Runs the macOS helper with a stand-in for `open` and returns what is
    /// installed afterwards and how often it was opened.
    #[cfg(unix)]
    fn run_mac_helper(new: bool, old: bool, block_move: bool) -> (Option<String>, bool, usize) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("rustify it's-{}", unique_suffix()));
        let app = dir.join("Applications").join("Rustify.app");
        let staged = dir.join("Rustify-9.app");
        let helper = dir.join("helper");
        let bin = dir.join("bin");
        for d in [&helper, &bin] {
            fs::create_dir_all(d).unwrap();
        }
        for (path, on) in [(&staged, new), (&app, old)] {
            if on {
                fs::create_dir_all(path).unwrap();
                let version = if path == &app { "old" } else { "new" };
                fs::write(path.join("version"), version).unwrap();
            }
        }
        let tool = |name: &str, text: String| {
            let path = bin.join(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let log = dir.join("opened");
        tool("open", format!("#!/bin/sh\necho x >> {}\n", sh_quote(&log)));
        if block_move {
            // Moving the new app into place fails, everything else works.
            tool(
                "mv",
                "#!/bin/sh\ncase \"$1\" in *Rustify-9.app) exit 1;; esac\nexec /bin/mv \"$@\"\n"
                    .into(),
            );
        }
        let script = helper.join("update.sh");
        // No process has this number.
        fs::write(&script, mac_update_script(u32::MAX >> 1, &staged, &app, &helper)).unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let run = std::process::Command::new("/bin/sh")
            .arg(&script)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(run.stderr.is_empty(), "{}", String::from_utf8_lossy(&run.stderr));
        let installed = fs::read_to_string(app.join("version")).ok();
        let left = fs::read_dir(dir.join("Applications")).map_or(0, |d| d.count());
        let opened = fs::read_to_string(&log).unwrap_or_default().lines().count();
        assert!(!helper.exists());
        let _ = fs::remove_dir_all(&dir);
        (installed, left == 1, opened)
    }

    #[cfg(unix)]
    #[test]
    fn mac_update_never_loses_the_installed_app() {
        let done = |v: &str| (Some(v.to_string()), true, 1);
        assert_eq!(run_mac_helper(true, true, false), done("new"));
        assert_eq!(run_mac_helper(true, false, false), done("new"));
        // The staged app is gone, or cannot be moved: the old one stays.
        assert_eq!(run_mac_helper(false, true, false), done("old"));
        assert_eq!(run_mac_helper(true, true, true), done("old"));
    }
}
