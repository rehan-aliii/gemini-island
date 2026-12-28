//! Lightweight, zero-bloat native Rust GitHub Releases updater.
//!
//! Features:
//! - Quiet background check 15s after startup and every 24h while running
//!   (toggleable via `Check for updates automatically` in Settings -> General).
//! - Clean semver comparison (`major.minor.patch`) against `env!("CARGO_PKG_VERSION")`.
//! - Fails silently when offline or rate-limited during background checks.
//! - Dual-mode safe replacement:
//!   - Installed mode (NSIS under `%LOCALAPPDATA%\Programs\` / `uninstall.exe`):
//!     downloads `*-setup.exe`, verifies SHA-256 against `SHA256SUMS.txt` if present,
//!     runs silently with `/S`, and exits cleanly so `%APPDATA%\gemini-island\` is preserved.
//!   - Portable mode (standalone `.exe`):
//!     downloads `gemini-island-portable.exe` (or `gemini-island.exe`), verifies SHA-256,
//!     spawns a detached helper waiting for our PID to exit, atomically swaps the binary,
//!     and relaunches detached.
//! - `--test-update-banner` dev flag previews the exact `Update Ready` pill peek and
//!   Settings card safely without publishing a release or touching real `%APPDATA%` data.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const DEFAULT_REPO_SLUG: &str = "rehan-aliii/gemini-island";
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(15);
const PERIODIC_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const API_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_UPDATE_BYTES: u64 = 250 * 1024 * 1024; // 250 MB safety cap
const CHUNK_SIZE: usize = 64 * 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

static CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static INSTALL_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static MONITOR_STARTED: AtomicBool = AtomicBool::new(false);

pub fn repo_slug() -> &'static str {
    let raw = option_env!("GEMINI_ISLAND_REPO").unwrap_or(DEFAULT_REPO_SLUG);
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.contains('/') {
        DEFAULT_REPO_SLUG
    } else {
        trimmed
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn user_agent() -> String {
    format!(
        "GeminiIsland/{} (Windows Desktop Utility; +https://github.com/{})",
        current_version(),
        repo_slug()
    )
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    Installed,
    Portable,
}

impl InstallMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Portable => "portable",
        }
    }
}

/// Detects whether we are running from an NSIS per-user installation
/// or as a standalone portable executable.
pub fn detect_install_mode() -> InstallMode {
    let Ok(exe_path) = std::env::current_exe() else {
        return InstallMode::Portable;
    };
    let Some(exe_dir) = exe_path.parent() else {
        return InstallMode::Portable;
    };
    let dir_norm = normalize_win_path(exe_dir);

    // 1. Installed under %LOCALAPPDATA%\Programs\
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        let programs_norm = normalize_win_path(&PathBuf::from(local_appdata).join("Programs"));
        if !programs_norm.is_empty() && dir_norm.starts_with(&programs_norm) {
            return InstallMode::Installed;
        }
    }

    // 2. NSIS always writes `uninstall.exe` beside the installed executable.
    if exe_dir.join("uninstall.exe").is_file() {
        return InstallMode::Installed;
    }

    // 3. HKCU Uninstall entry whose InstallLocation matches our executable directory.
    #[cfg(windows)]
    if uninstall_registry_matches_dir(&dir_norm) {
        return InstallMode::Installed;
    }

    InstallMode::Portable
}

fn normalize_win_path(path: &Path) -> String {
    path.to_string_lossy()
        .trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

#[cfg(windows)]
fn uninstall_registry_matches_dir(dir_norm: &str) -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    let subkeys = [
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Gemini Island",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\com.gemini-island.app",
    ];

    for subkey in subkeys {
        let wide_key: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey: HKEY = std::ptr::null_mut();
        let open_res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide_key.as_ptr(), 0, KEY_READ, &mut hkey) };
        if open_res != 0 {
            continue;
        }

        let wide_val: Vec<u16> = "InstallLocation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut val_type: u32 = 0;
        let mut buf = vec![0u16; 512];
        let mut buf_bytes = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let q_res = unsafe {
            RegQueryValueExW(
                hkey,
                wide_val.as_ptr(),
                std::ptr::null_mut(),
                &mut val_type,
                buf.as_mut_ptr() as *mut u8,
                &mut buf_bytes,
            )
        };
        unsafe { RegCloseKey(hkey) };

        if q_res == 0 && val_type == REG_SZ {
            let len = (buf_bytes as usize / 2).min(buf.len());
            let end = buf[..len].iter().position(|&c| c == 0).unwrap_or(len);
            let loc = String::from_utf16_lossy(&buf[..end]);
            let loc_norm = normalize_win_path(Path::new(&loc));
            if !loc_norm.is_empty() && loc_norm == dir_norm {
                return true;
            }
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterStatus {
    pub current_version: String,
    /// "idle" | "checking" | "up_to_date" | "available" | "downloading" | "verifying" | "installing" | "error"
    pub state: String,
    pub available_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub install_mode: String,
    pub asset_name: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub checksum_available: bool,
    pub progress_percent: u8,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub last_checked_at: Option<u64>,
    pub peek_visible: bool,
    pub is_test_banner: bool,
    pub repo_slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterProgressPayload {
    pub percent: u8,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub phase: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterActionResult {
    pub ok: bool,
    pub simulated: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
struct PendingAsset {
    version: String,
    asset_name: String,
    download_url: String,
    size_bytes: u64,
    checksum_url: Option<String>,
}

pub struct UpdaterState {
    status: Mutex<UpdaterStatus>,
    pending: Mutex<Option<PendingAsset>>,
}

impl Default for UpdaterState {
    fn default() -> Self {
        let mode = detect_install_mode();
        let test_banner = crate::is_test_update_banner();
        let slug = repo_slug().to_string();

        let status = if test_banner {
            let asset_name = if mode == InstallMode::Installed {
                "Gemini-Island_2.0.0_x64-setup.exe"
            } else {
                "gemini-island-portable.exe"
            };
            UpdaterStatus {
                current_version: current_version().to_string(),
                state: "available".to_string(),
                available_version: Some("2.0.0".to_string()),
                release_url: Some(format!("https://github.com/{slug}/releases")),
                release_notes: Some(
                    "Preview banner: One-click GitHub updater, per-user NSIS installer, and WinGet manifest ready for v2.0.0.".to_string(),
                ),
                install_mode: mode.as_str().to_string(),
                asset_name: Some(asset_name.to_string()),
                asset_size_bytes: Some(12_400_000),
                checksum_available: true,
                progress_percent: 0,
                status_message: Some("Preview mode — simulated update banner".to_string()),
                error_message: None,
                last_checked_at: Some(now_unix_secs()),
                peek_visible: true,
                is_test_banner: true,
                repo_slug: slug,
            }
        } else {
            UpdaterStatus {
                current_version: current_version().to_string(),
                state: "idle".to_string(),
                available_version: None,
                release_url: None,
                release_notes: None,
                install_mode: mode.as_str().to_string(),
                asset_name: None,
                asset_size_bytes: None,
                checksum_available: false,
                progress_percent: 0,
                status_message: None,
                error_message: None,
                last_checked_at: None,
                peek_visible: false,
                is_test_banner: false,
                repo_slug: slug,
            }
        };

        Self {
            status: Mutex::new(status),
            pending: Mutex::new(None),
        }
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parses `v1.2.3`, `1.2.3`, or `1.2.3-beta.1` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw
        .trim()
        .strip_prefix('v')
        .or_else(|| raw.trim().strip_prefix('V'))
        .unwrap_or(raw.trim());
    let core = cleaned.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn clean_version_label(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_string()
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

fn select_asset<'a>(assets: &'a [GitHubAsset], mode: InstallMode) -> Option<&'a GitHubAsset> {
    match mode {
        InstallMode::Installed => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with("-setup.exe") || n.ends_with("_setup.exe") || n.contains("setup.exe")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("setup")
                })
            }),
        InstallMode::Portable => assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("gemini-island-portable.exe"))
            .or_else(|| assets.iter().find(|a| a.name.eq_ignore_ascii_case("gemini-island.exe")))
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("portable") && !n.contains("setup")
                })
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("gemini") && !n.contains("setup")
                })
            }),
    }
}

fn find_checksum_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n == "sha256sums.txt" || n == "sha256sums"
    })
}

/// Parses standard `sha256sum` lines: `<64-hex>  <filename>` or `<64-hex> *<filename>`.
pub fn parse_sha256sums(contents: &str, target_filename: &str) -> Option<String> {
    let target_lower = target_filename.trim().to_ascii_lowercase();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
        let hash = parts.next()?.trim().to_ascii_lowercase();
        let rest = parts.next()?.trim();
        let file = rest
            .strip_prefix('*')
            .unwrap_or(rest)
            .trim()
            .replace('\\', "/");
        let base_name = file.rsplit('/').next().unwrap_or(&file).to_ascii_lowercase();
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) && base_name == target_lower
        {
            return Some(hash);
        }
    }
    None
}

fn bytes_to_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn sanitize_asset_filename(name: &str) -> Result<String, String> {
    let base = name.trim();
    if base.is_empty()
        || base.contains('/')
        || base.contains('\\')
        || base.contains("..")
        || !base.to_ascii_lowercase().ends_with(".exe")
    {
        return Err("Invalid update asset filename.".to_string());
    }
    Ok(base.to_string())
}

fn emit_status(app: &AppHandle, status: &UpdaterStatus) {
    let _ = app.emit("updater-status", status);
}

fn emit_progress(app: &AppHandle, payload: UpdaterProgressPayload) {
    let _ = app.emit("updater-progress", &payload);
}

fn build_http_client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .user_agent(user_agent())
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn fetch_latest_release() -> Result<GitHubRelease, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        repo_slug()
    );
    let client = build_http_client(API_TIMEOUT)?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|e| format!("Unable to reach GitHub: {e}"))?;

    let status = resp.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err("GitHub API rate limit reached — try again shortly.".to_string());
    }
    if status.as_u16() == 404 {
        return Err("No published release found yet.".to_string());
    }
    if !status.is_success() {
        return Err(format!("GitHub returned HTTP {}", status.as_u16()));
    }

    resp.json::<GitHubRelease>()
        .map_err(|e| format!("Invalid release metadata: {e}"))
}

fn perform_check(app: &AppHandle, manual: bool) -> UpdaterStatus {
    let state = app.state::<UpdaterState>();

    // Never overwrite the simulated preview banner during --test-update-banner.
    if crate::is_test_update_banner() {
        let mut s = state.status.lock().unwrap().clone();
        if manual {
            s.last_checked_at = Some(now_unix_secs());
            s.status_message = Some("Preview mode — simulated update banner".to_string());
            *state.status.lock().unwrap() = s.clone();
            emit_status(app, &s);
        }
        return s;
    }

    if CHECK_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return state.status.lock().unwrap().clone();
    }

    if manual {
        let snapshot = {
            let mut s = state.status.lock().unwrap();
            s.state = "checking".to_string();
            s.error_message = None;
            s.status_message = Some("Checking...".to_string());
            s.clone()
        };
        emit_status(app, &snapshot);
    }

    let result = fetch_latest_release();
    let mode = detect_install_mode();
    let checked_at = now_unix_secs();

    let next_status = match result {
        Ok(release) => {
            let latest_clean = clean_version_label(&release.tag_name);
            let cur = current_version();
            if !release.draft && !release.prerelease && is_newer_version(cur, &latest_clean) {
                let asset = select_asset(&release.assets, mode);
                let checksum_asset = find_checksum_asset(&release.assets);
                let skipped = crate::window::get_skipped_update_version();
                let is_skipped = skipped
                    .as_deref()
                    .map(|sv| clean_version_label(sv) == latest_clean)
                    .unwrap_or(false);

                if let Some(a) = asset {
                    *state.pending.lock().unwrap() = Some(PendingAsset {
                        version: latest_clean.clone(),
                        asset_name: a.name.clone(),
                        download_url: a.browser_download_url.clone(),
                        size_bytes: a.size,
                        checksum_url: checksum_asset.map(|c| c.browser_download_url.clone()),
                    });
                } else {
                    *state.pending.lock().unwrap() = None;
                }

                let should_peek = manual || !is_skipped;
                let mut s = state.status.lock().unwrap();
                s.state = "available".to_string();
                s.available_version = Some(latest_clean.clone());
                s.release_url = if release.html_url.trim().is_empty() {
                    Some(format!("https://github.com/{}/releases/latest", repo_slug()))
                } else {
                    Some(release.html_url)
                };
                s.release_notes = release.body.map(|b| {
                    let trimmed = b.trim();
                    if trimmed.len() > 280 {
                        format!("{}...", &trimmed[..277])
                    } else {
                        trimmed.to_string()
                    }
                });
                s.install_mode = mode.as_str().to_string();
                s.asset_name = asset.map(|a| a.name.clone());
                s.asset_size_bytes = asset.map(|a| a.size);
                s.checksum_available = checksum_asset.is_some();
                s.progress_percent = 0;
                s.status_message = Some(format!("Update available: v{latest_clean}"));
                s.error_message = None;
                s.last_checked_at = Some(checked_at);
                s.peek_visible = should_peek && asset.is_some();
                s.clone()
            } else {
                *state.pending.lock().unwrap() = None;
                let mut s = state.status.lock().unwrap();
                s.state = "up_to_date".to_string();
                s.available_version = None;
                s.asset_name = None;
                s.asset_size_bytes = None;
                s.checksum_available = false;
                s.progress_percent = 0;
                s.status_message = Some(format!("Up to date (v{cur})"));
                s.error_message = None;
                s.last_checked_at = Some(checked_at);
                s.peek_visible = false;
                s.clone()
            }
        }
        Err(err) => {
            let mut s = state.status.lock().unwrap();
            if manual {
                s.state = "error".to_string();
                s.status_message = None;
                s.error_message = Some(err);
                s.last_checked_at = Some(checked_at);
            } else {
                // Silent failure on background check: never nag or show error UI.
                if s.state == "checking" {
                    s.state = "idle".to_string();
                }
            }
            s.clone()
        }
    };

    CHECK_IN_FLIGHT.store(false, Ordering::SeqCst);
    if manual || next_status.state == "available" {
        emit_status(app, &next_status);
    }
    next_status
}

/// Starts the single quiet background update checker thread:
/// waits 15 seconds after startup, then re-checks once every 24 hours.
pub fn start_update_checker(app: &AppHandle) {
    if crate::is_demo_mode() || crate::is_test_update_banner() {
        return;
    }
    if MONITOR_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    thread::Builder::new()
        .name("gemini-island-updater".to_string())
        .spawn(move || {
            thread::sleep(STARTUP_CHECK_DELAY);
            loop {
                if crate::window::get_auto_check_updates() {
                    let _ = perform_check(&handle, false);
                }
                thread::sleep(PERIODIC_CHECK_INTERVAL);
            }
        })
        .ok();
}

#[tauri::command]
pub fn get_updater_status(state: State<'_, UpdaterState>) -> UpdaterStatus {
    state.status.lock().unwrap().clone()
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    manual: bool,
) -> Result<UpdaterStatus, String> {
    let app_clone = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || perform_check(&app_clone, manual))
        .await
        .map_err(|e| format!("Update check interrupted: {e}"))?;
    Ok(status)
}

#[tauri::command]
pub fn dismiss_update_peek(app: AppHandle, state: State<'_, UpdaterState>) -> UpdaterStatus {
    let next = {
        let mut s = state.status.lock().unwrap();
        s.peek_visible = false;
        s.clone()
    };
    emit_status(&app, &next);
    next
}

#[tauri::command]
pub fn skip_update_version(
    version: String,
    app: AppHandle,
    state: State<'_, UpdaterState>,
) -> UpdaterStatus {
    let clean = clean_version_label(&version);
    if !crate::is_demo_mode() && !crate::is_test_update_banner() && !clean.is_empty() {
        crate::window::set_skipped_update_version(&app, Some(clean));
    }
    let next = {
        let mut s = state.status.lock().unwrap();
        s.peek_visible = false;
        s.clone()
    };
    emit_status(&app, &next);
    next
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("gemini-island-update")
}

fn download_and_verify(app: &AppHandle, pending: &PendingAsset) -> Result<PathBuf, String> {
    let safe_name = sanitize_asset_filename(&pending.asset_name)?;
    let dir = update_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create temp folder: {e}"))?;
    let dest_path = dir.join(&safe_name);

    let client = build_http_client(DOWNLOAD_TIMEOUT)?;

    // Fetch SHA256SUMS.txt first when published alongside the release.
    let expected_hash = if let Some(ref sum_url) = pending.checksum_url {
        match client.get(sum_url).send() {
            Ok(resp) if resp.status().is_success() => {
                let text = resp.text().unwrap_or_default();
                parse_sha256sums(&text, &safe_name)
            }
            _ => None,
        }
    } else {
        None
    };

    let mut resp = client
        .get(&pending.download_url)
        .send()
        .map_err(|e| format!("Download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed (HTTP {})", resp.status().as_u16()));
    }

    let total_bytes = resp.content_length().unwrap_or(pending.size_bytes);
    if total_bytes > MAX_UPDATE_BYTES {
        return Err("Update file exceeded safety size limit.".to_string());
    }

    let mut file =
        File::create(&dest_path).map_err(|e| format!("Failed to write temp file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 255;

    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        if downloaded > MAX_UPDATE_BYTES {
            drop(file);
            let _ = fs::remove_file(&dest_path);
            return Err("Update file exceeded safety size limit.".to_string());
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Disk write failed: {e}"))?;
        hasher.update(&buf[..n]);

        let pct = if total_bytes > 0 {
            ((downloaded.saturating_mul(100)) / total_bytes).min(99) as u8
        } else {
            0
        };
        if pct != last_pct && (pct == 0 || last_pct == 255 || pct.saturating_sub(last_pct) >= 2) {
            last_pct = pct;
            let state = app.state::<UpdaterState>();
            {
                let mut s = state.status.lock().unwrap();
                s.progress_percent = pct;
                s.status_message = Some(format!("Downloading v{} · {}%", pending.version, pct));
            }
            emit_progress(
                app,
                UpdaterProgressPayload {
                    percent: pct,
                    downloaded_bytes: downloaded,
                    total_bytes,
                    phase: "downloading".to_string(),
                    message: format!("Downloading v{} · {}%", pending.version, pct),
                },
            );
        }
    }

    file.flush()
        .map_err(|e| format!("Failed to flush update file: {e}"))?;
    drop(file);

    // Verify SHA-256 hash when SHA256SUMS.txt provides an entry for this asset.
    if let Some(expected) = expected_hash {
        emit_progress(
            app,
            UpdaterProgressPayload {
                percent: 100,
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
                phase: "verifying".to_string(),
                message: "Verifying SHA-256 checksum...".to_string(),
            },
        );
        {
            let state = app.state::<UpdaterState>();
            let mut s = state.status.lock().unwrap();
            s.state = "verifying".to_string();
            s.progress_percent = 100;
            s.status_message = Some("Verifying SHA-256 checksum...".to_string());
        }

        let actual = bytes_to_hex_lower(&hasher.finalize());
        if actual != expected {
            let _ = fs::remove_file(&dest_path);
            return Err("SHA-256 checksum mismatch — update aborted for safety.".to_string());
        }
    }

    Ok(dest_path)
}

#[cfg(windows)]
fn spawn_installer_silent(installer_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(installer_path)
        .arg("/S")
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch installer: {e}"))
}

#[cfg(not(windows))]
fn spawn_installer_silent(_installer_path: &Path) -> Result<(), String> {
    Err("Silent Windows installer is only supported on Windows.".to_string())
}

#[cfg(windows)]
fn spawn_portable_swap_helper(new_exe: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Failed to resolve current exe: {e}"))?;
    let pid = std::process::id();
    let helper_dir = update_temp_dir();
    fs::create_dir_all(&helper_dir).map_err(|e| format!("Temp dir error: {e}"))?;
    let script_path = helper_dir.join("apply-update.cmd");

    let target_str = current_exe.to_string_lossy().replace('%', "%%");
    let new_str = new_exe.to_string_lossy().replace('%', "%%");
    let backup_str = format!("{target_str}.old");

    let script = format!(
        "@echo off\r\n\
chcp 65001 >nul\r\n\
set \"PID={pid}\"\r\n\
set \"TARGET={target_str}\"\r\n\
set \"NEWEXE={new_str}\"\r\n\
set \"BACKUP={backup_str}\"\r\n\
set /a TRIES=0\r\n\
:waitloop\r\n\
tasklist /FI \"PID eq %PID%\" /NH 2>nul | find \"%PID%\" >nul\r\n\
if errorlevel 1 goto swap\r\n\
set /a TRIES+=1\r\n\
if %TRIES% GEQ 40 goto swap\r\n\
ping -n 1 -w 500 127.0.0.1 >nul\r\n\
goto waitloop\r\n\
:swap\r\n\
if exist \"%BACKUP%\" del /F /Q \"%BACKUP%\" >nul 2>nul\r\n\
move /Y \"%TARGET%\" \"%BACKUP%\" >nul 2>nul\r\n\
move /Y \"%NEWEXE%\" \"%TARGET%\" >nul 2>nul\r\n\
if errorlevel 1 (\r\n\
  if exist \"%BACKUP%\" move /Y \"%BACKUP%\" \"%TARGET%\" >nul 2>nul\r\n\
  goto cleanup\r\n\
)\r\n\
if exist \"%BACKUP%\" del /F /Q \"%BACKUP%\" >nul 2>nul\r\n\
start \"\" \"%TARGET%\"\r\n\
:cleanup\r\n\
(goto) 2>nul & del /F /Q \"%~f0\"\r\n"
    );

    fs::write(&script_path, script.as_bytes())
        .map_err(|e| format!("Failed to write swap script: {e}"))?;

    std::process::Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to start portable updater helper: {e}"))
}

#[cfg(not(windows))]
fn spawn_portable_swap_helper(_new_exe: &Path) -> Result<(), String> {
    Err("Portable self-swap is only supported on Windows.".to_string())
}

fn graceful_exit(app: &AppHandle) {
    crate::hotkeys::shutdown_hotkeys();
    crate::phone_transfer::shutdown_active_server(app);
    if !crate::is_demo_mode() {
        crate::audio::reset_eq_apo_boost_on_exit();
    }
    app.exit(0);
}

#[tauri::command]
pub async fn install_available_update(app: AppHandle) -> Result<UpdaterActionResult, String> {
    // Safe dry-run simulation for --test-update-banner preview mode.
    if crate::is_test_update_banner() {
        let state = app.state::<UpdaterState>();
        for pct in [18u8, 46, 78, 100] {
            let phase = if pct < 100 { "downloading" } else { "verifying" };
            let msg = if pct < 100 {
                format!("Preview download · {pct}%")
            } else {
                "Preview SHA-256 check passed!".to_string()
            };
            {
                let mut s = state.status.lock().unwrap();
                s.state = phase.to_string();
                s.progress_percent = pct;
                s.status_message = Some(msg.clone());
                emit_status(&app, &s);
            }
            emit_progress(
                &app,
                UpdaterProgressPayload {
                    percent: pct,
                    downloaded_bytes: (12_400_000u64 * u64::from(pct)) / 100,
                    total_bytes: 12_400_000,
                    phase: phase.to_string(),
                    message: msg,
                },
            );
            thread::sleep(Duration::from_millis(240));
        }

        let restored = {
            let mut s = state.status.lock().unwrap();
            s.state = "available".to_string();
            s.progress_percent = 0;
            s.peek_visible = false;
            s.status_message = Some("Preview complete — no files were modified.".to_string());
            s.clone()
        };
        emit_status(&app, &restored);
        return Ok(UpdaterActionResult {
            ok: true,
            simulated: true,
            message: "Preview complete — no files were modified.".to_string(),
        });
    }

    if INSTALL_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return Err("An update is already in progress.".to_string());
    }

    let pending = {
        let state = app.state::<UpdaterState>();
        let opt = state.pending.lock().unwrap().clone();
        opt
    };
    let Some(pending) = pending else {
        INSTALL_IN_FLIGHT.store(false, Ordering::SeqCst);
        return Err("No downloadable update asset is available yet.".to_string());
    };

    {
        let state = app.state::<UpdaterState>();
        let mut s = state.status.lock().unwrap();
        s.state = "downloading".to_string();
        s.progress_percent = 0;
        s.error_message = None;
        s.status_message = Some(format!("Downloading v{}...", pending.version));
        emit_status(&app, &s);
    }

    let app_for_dl = app.clone();
    let pending_for_dl = pending.clone();
    let dl_result = tauri::async_runtime::spawn_blocking(move || {
        download_and_verify(&app_for_dl, &pending_for_dl)
    })
    .await
    .map_err(|e| format!("Download task failed: {e}"))?;

    let downloaded_path = match dl_result {
        Ok(p) => p,
        Err(err) => {
            INSTALL_IN_FLIGHT.store(false, Ordering::SeqCst);
            let state = app.state::<UpdaterState>();
            let mut s = state.status.lock().unwrap();
            s.state = "error".to_string();
            s.progress_percent = 0;
            s.status_message = None;
            s.error_message = Some(err.clone());
            emit_status(&app, &s);
            return Err(err);
        }
    };

    let mode = detect_install_mode();
    {
        let state = app.state::<UpdaterState>();
        let mut s = state.status.lock().unwrap();
        s.state = "installing".to_string();
        s.progress_percent = 100;
        s.status_message = Some("Applying update and relaunching...".to_string());
        emit_status(&app, &s);
    }
    emit_progress(
        &app,
        UpdaterProgressPayload {
            percent: 100,
            downloaded_bytes: pending.size_bytes,
            total_bytes: pending.size_bytes,
            phase: "launching".to_string(),
            message: "Applying update and relaunching...".to_string(),
        },
    );

    let launch_res = match mode {
        InstallMode::Installed => spawn_installer_silent(&downloaded_path),
        InstallMode::Portable => spawn_portable_swap_helper(&downloaded_path),
    };

    if let Err(err) = launch_res {
        INSTALL_IN_FLIGHT.store(false, Ordering::SeqCst);
        let state = app.state::<UpdaterState>();
        let mut s = state.status.lock().unwrap();
        s.state = "error".to_string();
        s.error_message = Some(err.clone());
        s.status_message = None;
        emit_status(&app, &s);
        return Err(err);
    }

    // Give the UI ~250ms to show the installing state before exiting cleanly.
    let app_exit = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(250));
        graceful_exit(&app_exit);
    });

    Ok(UpdaterActionResult {
        ok: true,
        simulated: false,
        message: "Update launched — restarting Gemini Island...".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_cleanly() {
        assert!(is_newer_version("1.3.0", "2.0.0"));
        assert!(is_newer_version("1.3.0", "v1.3.1"));
        assert!(is_newer_version("1.3.0", "1.10.0"));
        assert!(!is_newer_version("1.3.0", "1.3.0"));
        assert!(!is_newer_version("1.3.0", "v1.3.0"));
        assert!(!is_newer_version("2.0.0", "1.9.9"));
        assert!(!is_newer_version("2.0.0", "not-a-version"));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let sample = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Gemini-Island_2.0.0_x64-setup.exe
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *gemini-island-portable.exe
";
        assert_eq!(
            parse_sha256sums(sample, "Gemini-Island_2.0.0_x64-setup.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256sums(sample, "gemini-island-portable.exe").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert!(parse_sha256sums(sample, "missing.exe").is_none());
    }

    #[test]
    fn rejects_unsafe_asset_names() {
        assert!(sanitize_asset_filename("../evil.exe").is_err());
        assert!(sanitize_asset_filename("dir/file.exe").is_err());
        assert!(sanitize_asset_filename("script.ps1").is_err());
        assert!(sanitize_asset_filename("Gemini-Island_2.0.0_x64-setup.exe").is_ok());
    }

    #[test]
    fn selects_correct_asset_for_install_mode() {
        let assets = vec![
            GitHubAsset {
                name: "Gemini-Island_2.0.0_x64-setup.exe".to_string(),
                browser_download_url: "https://example.com/setup.exe".to_string(),
                size: 10,
            },
            GitHubAsset {
                name: "gemini-island-portable.exe".to_string(),
                browser_download_url: "https://example.com/portable.exe".to_string(),
                size: 20,
            },
            GitHubAsset {
                name: "SHA256SUMS.txt".to_string(),
                browser_download_url: "https://example.com/SHA256SUMS.txt".to_string(),
                size: 1,
            },
        ];
        assert_eq!(
            select_asset(&assets, InstallMode::Installed).map(|a| a.name.as_str()),
            Some("Gemini-Island_2.0.0_x64-setup.exe")
        );
        assert_eq!(
            select_asset(&assets, InstallMode::Portable).map(|a| a.name.as_str()),
            Some("gemini-island-portable.exe")
        );
        assert_eq!(
            find_checksum_asset(&assets).map(|a| a.name.as_str()),
            Some("SHA256SUMS.txt")
        );
    }
}
