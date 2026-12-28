//! File Tray staging, lightweight path-only persistence (`%APPDATA%\gemini-island\tray_files.json`),
//! RFC 2822 MIME `multipart/mixed` blank draft construction, streaming Gmail API media upload,
//! and direct Brave browser launch.

use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use reqwest::blocking::{Body, Client};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

use crate::calendar::{
    get_gmail_access_token, google_auth_summary, mark_gmail_scope_missing, CalendarState,
    GmailAuthStatus,
};

pub const MAX_GMAIL_BYTES: u64 = 25 * 1024 * 1024; // 25 MB raw total limit
const GMAIL_DRAFT_UPLOAD_URL: &str =
    "https://gmail.googleapis.com/upload/gmail/v1/users/me/drafts?uploadType=media";
const GMAIL_DRAFTS_FALLBACK_URL: &str = "https://mail.google.com/mail/u/0/#drafts";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayFileItem {
    pub id: String,
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub mime_type: String,
    #[serde(default = "default_true")]
    pub exists: bool,
    pub added_at: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayStageResult {
    pub files: Vec<TrayFileItem>,
    pub total_bytes: u64,
    pub over_limit: bool,
    pub gmail_connected: bool,
    pub gmail_scope_granted: bool,
    pub has_saved_oauth_client: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayProgressPayload {
    pub phase: String, // "stage" | "upload"
    pub percent: u8,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailDraftResult {
    pub ok: bool,
    pub draft_id: Option<String>,
    pub message_id: Option<String>,
    pub url: Option<String>,
    pub opened_in_brave: bool,
    #[serde(default)]
    pub browser_label: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub file_names: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GmailDraftResponse {
    id: Option<String>,
    message: Option<GmailDraftMessage>,
}

#[derive(Debug, Deserialize)]
struct GmailDraftMessage {
    id: Option<String>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn tray_storage_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("tray_files.json"))
}

fn load_kept_raw() -> Vec<TrayFileItem> {
    if crate::is_demo_mode() {
        return Vec::new();
    }
    let Some(path) = tray_storage_path() else {
        return Vec::new();
    };
    let mut items: Vec<TrayFileItem> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    for item in &mut items {
        let p = Path::new(&item.path);
        match fs::metadata(p) {
            Ok(meta) if meta.is_file() => {
                item.exists = true;
                item.size_bytes = meta.len();
            }
            _ => {
                item.exists = false;
            }
        }
    }
    items
}

fn save_kept_raw(items: &[TrayFileItem]) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = tray_storage_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = crate::window::write_atomic(&path, json.as_bytes());
    }
}

pub(crate) fn guess_mime_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "heic" => "image/heic",
        "txt" | "log" | "md" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "ts" | "tsx" | "jsx" | "rs" | "py" | "java" | "c" | "cpp" | "h" => "text/plain",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        _ => "application/octet-stream",
    }
}

fn format_display_name(files: &[TrayFileItem]) -> String {
    if files.len() == 1 {
        files[0].name.clone()
    } else {
        format!("{} files", files.len())
    }
}

fn make_item_id(index: usize) -> String {
    format!("tf-{}-{}", now_unix_ms(), index)
}

fn encode_header_filename(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '"'))
        .collect();
    if clean.is_ascii() {
        format!("\"{clean}\"")
    } else {
        format!("\"=?UTF-8?B?{}?=\"", BASE64_STD.encode(clean.as_bytes()))
    }
}

fn append_base64_crlf_wrapped(out: &mut Vec<u8>, bytes: &[u8]) {
    let b64 = BASE64_STD.encode(bytes);
    let raw = b64.as_bytes();
    for chunk in raw.chunks(76) {
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
}

fn make_boundary() -> String {
    let mut rnd = [0u8; 12];
    let _ = getrandom::fill(&mut rnd);
    let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    format!("----=_GeminiIsland_{hex}")
}

fn build_blank_draft_mime(files: &[(String, String, Vec<u8>)]) -> Vec<u8> {
    let boundary = make_boundary();
    let est_payload: usize = files.iter().map(|(_, _, b)| (b.len() * 4) / 3 + 512).sum();
    let mut raw = Vec::with_capacity(est_payload + 512);

    raw.extend_from_slice(b"MIME-Version: 1.0\r\n");
    raw.extend_from_slice(
        format!("Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n").as_bytes(),
    );

    // Blank text body part so Gmail opens an empty draft ready to type To/Subject/body.
    raw.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    raw.extend_from_slice(b"Content-Type: text/plain; charset=\"UTF-8\"\r\n");
    raw.extend_from_slice(b"Content-Transfer-Encoding: 7bit\r\n\r\n");
    raw.extend_from_slice(b"\r\n");

    for (name, mime, bytes) in files {
        let header_name = encode_header_filename(name);
        raw.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        raw.extend_from_slice(format!("Content-Type: {mime}; name={header_name}\r\n").as_bytes());
        raw.extend_from_slice(
            format!("Content-Disposition: attachment; filename={header_name}\r\n").as_bytes(),
        );
        raw.extend_from_slice(b"Content-Transfer-Encoding: base64\r\n\r\n");
        append_base64_crlf_wrapped(&mut raw, bytes);
        raw.extend_from_slice(b"\r\n");
    }

    raw.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    raw
}

struct ProgressReader {
    data: Vec<u8>,
    pos: usize,
    total: usize,
    last_emit: Instant,
    last_pct: u8,
    app: AppHandle,
    label: String,
}

impl Read for ProgressReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.total {
            return Ok(0);
        }
        let rem = self.total - self.pos;
        let to_copy = buf.len().min(rem);
        buf[..to_copy].copy_from_slice(&self.data[self.pos..self.pos + to_copy]);
        self.pos += to_copy;

        let pct = if self.total == 0 {
            100
        } else {
            ((self.pos as f64 / self.total as f64) * 94.0).round() as u8
        };
        if (pct >= self.last_pct.saturating_add(2)
            && self.last_emit.elapsed() >= Duration::from_millis(45))
            || self.pos >= self.total
        {
            self.last_pct = pct;
            self.last_emit = Instant::now();
            let _ = self.app.emit(
                "tray_progress",
                TrayProgressPayload {
                    phase: "upload".into(),
                    percent: pct.min(95),
                    label: self.label.clone(),
                },
            );
        }
        Ok(to_copy)
    }
}

fn summarize_google_err(body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = val.pointer("/error/message").and_then(|v| v.as_str()) {
            return msg.to_string();
        }
    }
    body.chars().take(140).collect()
}

fn is_scope_error(status_code: u16, body: &str) -> bool {
    status_code == 403
        && (body.contains("ACCESS_TOKEN_SCOPE_INSUFFICIENT")
            || body.contains("insufficientPermissions")
            || body.contains("Insufficient Permission"))
}

// ============================================================================
// Browser Launch Helpers (System Default / Brave / Chrome / Edge / Firefox)
// ============================================================================

#[cfg(target_os = "windows")]
fn find_browser_exe_via_registry(exe_name: &str) -> Option<PathBuf> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    let subkey: Vec<u16> = OsStr::new(&format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"
    ))
    .encode_wide()
    .chain(std::iter::once(0))
    .collect();

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let status = unsafe {
            RegGetValueW(
                root,
                subkey.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut _,
                &mut size,
            )
        };
        if status == 0 && size >= 2 {
            let chars = (size as usize / 2).saturating_sub(1);
            let candidate = PathBuf::from(String::from_utf16_lossy(&buf[..chars]));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_preferred_browser_exe(pref: &str) -> Option<(PathBuf, &'static str)> {
    let (exe_name, label, rel_paths): (&str, &'static str, &[&str]) = match pref {
        "brave" => (
            "brave.exe",
            "Brave",
            &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
        ),
        "chrome" => (
            "chrome.exe",
            "Chrome",
            &[r"Google\Chrome\Application\chrome.exe"],
        ),
        "edge" => (
            "msedge.exe",
            "Edge",
            &[r"Microsoft\Edge\Application\msedge.exe"],
        ),
        "firefox" => (
            "firefox.exe",
            "Firefox",
            &[r"Mozilla Firefox\firefox.exe"],
        ),
        _ => return None,
    };

    if let Some(p) = find_browser_exe_via_registry(exe_name) {
        return Some((p, label));
    }
    for env_key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(env_key) {
            for rel in rel_paths {
                let candidate = PathBuf::from(&base).join(rel);
                if candidate.is_file() {
                    return Some((candidate, label));
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn shell_open_target(target: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let op: Vec<u16> = OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let file: Vec<u16> = OsStr::new(target)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if res > 32 {
        Ok(())
    } else {
        Err(format!("Failed to open target (code {res})."))
    }
}

pub(crate) fn open_url_in_preferred_browser(url: &str, pref: &str) -> Result<(bool, String), String> {
    let trimmed = url.trim();
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return Err("Invalid URL.".into());
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http/https URLs can be opened.".into());
    }
    let trimmed = parsed.as_str();

    #[cfg(target_os = "windows")]
    {
        if pref != "default" {
            if let Some((exe_path, label)) = find_preferred_browser_exe(pref) {
                if std::process::Command::new(&exe_path)
                    .arg(trimmed)
                    .spawn()
                    .is_ok()
                {
                    return Ok((pref == "brave", label.to_string()));
                }
            }
        }
        shell_open_target(trimmed)?;
        return Ok((false, "Browser".to_string()));
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = pref;
        Err("Browser launch is Windows-only.".into())
    }
}

// ============================================================================
// Tauri Commands
// ============================================================================

#[tauri::command]
pub fn load_tray_files() -> Vec<TrayFileItem> {
    load_kept_raw()
}

#[tauri::command]
pub fn save_kept_tray_files(new_items: Vec<TrayFileItem>) -> Vec<TrayFileItem> {
    let mut existing = load_kept_raw();
    for item in new_items {
        let dup = existing
            .iter()
            .any(|e| e.path.eq_ignore_ascii_case(&item.path));
        if !dup {
            existing.insert(0, item);
        }
    }
    if existing.len() > 24 {
        existing.truncate(24);
    }
    save_kept_raw(&existing);
    existing
}

#[tauri::command]
pub fn remove_tray_file(id: String) -> Vec<TrayFileItem> {
    let mut existing = load_kept_raw();
    existing.retain(|e| e.id != id);
    save_kept_raw(&existing);
    existing
}

#[tauri::command]
pub fn clear_tray_files() -> Vec<TrayFileItem> {
    save_kept_raw(&[]);
    Vec::new()
}

#[tauri::command]
pub fn open_tray_file(path: String) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let p = Path::new(path.trim());
    if !p.exists() {
        return Err("File no longer exists on disk.".into());
    }
    #[cfg(target_os = "windows")]
    {
        return shell_open_target(&path);
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Opening files is Windows-only.".into())
    }
}

#[tauri::command]
pub fn reveal_tray_file(path: String) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let p = Path::new(path.trim());
    if !p.exists() {
        return Err("File no longer exists on disk.".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,\"{}\"", path.trim()))
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Revealing files is Windows-only.".into())
    }
}

#[tauri::command]
pub fn open_gmail_draft_in_brave(url: String, app: AppHandle) -> Result<bool, String> {
    if crate::is_demo_mode() {
        return Ok(true);
    }
    use tauri::Manager;
    let pref = app
        .state::<crate::window::WindowController>()
        .config
        .lock()
        .unwrap()
        .preferred_browser
        .clone();
    open_url_in_preferred_browser(&url, &pref).map(|(is_brave, _)| is_brave)
}

#[tauri::command]
pub async fn stage_tray_files(
    paths: Vec<String>,
    app: AppHandle,
    cal_state: State<'_, CalendarState>,
) -> Result<TrayStageResult, String> {
    let cal_clone = cal_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (gmail_connected, gmail_scope_granted, has_saved_oauth_client) =
            google_auth_summary(&cal_clone);

        let mut files = Vec::new();
        let mut total_bytes: u64 = 0;
        let mut skipped_folder = false;

        let count = paths.len().max(1);
        for (idx, raw_path) in paths.iter().enumerate() {
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                continue;
            }
            let p = Path::new(trimmed);
            let Ok(meta) = fs::metadata(p) else {
                continue;
            };
            if meta.is_dir() {
                skipped_folder = true;
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let size = meta.len();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".into());
            let mime = guess_mime_type(p).to_string();
            total_bytes = total_bytes.saturating_add(size);

            files.push(TrayFileItem {
                id: make_item_id(idx),
                path: trimmed.to_string(),
                name: name.clone(),
                size_bytes: size,
                mime_type: mime,
                exists: true,
                added_at: now_unix_secs(),
            });

            let pct = (((idx + 1) as f64 / count as f64) * 55.0).round() as u8;
            let _ = app.emit(
                "tray_progress",
                TrayProgressPayload {
                    phase: "stage".into(),
                    percent: pct.min(60),
                    label: name,
                },
            );
        }

        if files.is_empty() {
            let msg = if skipped_folder {
                "Folders aren't supported yet — drop individual files.".to_string()
            } else {
                "Couldn't read those files.".to_string()
            };
            return Ok(TrayStageResult {
                files,
                total_bytes: 0,
                over_limit: false,
                gmail_connected,
                gmail_scope_granted,
                has_saved_oauth_client,
                error: Some(msg),
            });
        }

        let over_limit = total_bytes > MAX_GMAIL_BYTES;

        // Read & verify readability only when within Gmail's 25 MB limit, then drop buffer
        // immediately so idle RAM stays near zero.
        if !over_limit {
            let mut bytes_read_so_far: u64 = 0;
            let mut chunk = vec![0u8; 256 * 1024];
            let denom = total_bytes.max(1);
            let mut last_emit = Instant::now();
            let label = format_display_name(&files);

            for item in &files {
                let mut f = fs::File::open(&item.path)
                    .map_err(|e| format!("Couldn't open {}: {e}", item.name))?;
                loop {
                    let n = f
                        .read(&mut chunk)
                        .map_err(|e| format!("Couldn't read {}: {e}", item.name))?;
                    if n == 0 {
                        break;
                    }
                    bytes_read_so_far = bytes_read_so_far.saturating_add(n as u64);
                    if last_emit.elapsed() >= Duration::from_millis(45)
                        || bytes_read_so_far >= denom
                    {
                        last_emit = Instant::now();
                        let pct = (55.0 + (bytes_read_so_far as f64 / denom as f64) * 45.0)
                            .round() as u8;
                        let _ = app.emit(
                            "tray_progress",
                            TrayProgressPayload {
                                phase: "stage".into(),
                                percent: pct.min(100),
                                label: label.clone(),
                            },
                        );
                    }
                }
            }
        }

        let _ = app.emit(
            "tray_progress",
            TrayProgressPayload {
                phase: "stage".into(),
                percent: 100,
                label: format_display_name(&files),
            },
        );

        Ok(TrayStageResult {
            files,
            total_bytes,
            over_limit,
            gmail_connected,
            gmail_scope_granted,
            has_saved_oauth_client,
            error: if over_limit {
                Some("Over Gmail's 25 MB limit".into())
            } else {
                None
            },
        })
    })
    .await
    .map_err(|e| format!("Stage task join error: {e}"))?
}

#[tauri::command]
pub async fn create_gmail_draft_in_brave(
    paths: Vec<String>,
    app: AppHandle,
    cal_state: State<'_, CalendarState>,
) -> Result<GmailDraftResult, String> {
    if crate::is_demo_mode() {
        return Ok(GmailDraftResult {
            ok: false,
            draft_id: None,
            message_id: None,
            url: None,
            opened_in_brave: false,
            browser_label: "Browser".into(),
            error_code: Some("not_connected".into()),
            error_message: Some("Demo mode — connect Google in the live app to send drafts.".into()),
            file_names: paths.iter().filter_map(|p| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned())).collect(),
        });
    }
    let cal_clone = cal_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if paths.is_empty() {
            return Ok(GmailDraftResult {
                ok: false,
                draft_id: None,
                message_id: None,
                url: None,
                opened_in_brave: false,
                browser_label: String::new(),
                error_code: Some("no_files".into()),
                error_message: Some("No files to attach.".into()),
                file_names: Vec::new(),
            });
        }

        let mut total_bytes: u64 = 0;
        let mut file_meta: Vec<(String, String, String)> = Vec::new();
        let mut file_names: Vec<String> = Vec::new();

        for raw in &paths {
            let p = Path::new(raw.trim());
            let Ok(meta) = fs::metadata(p) else {
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("file_missing".into()),
                    error_message: Some("A file was moved or deleted.".into()),
                    file_names,
                });
            };
            if !meta.is_file() {
                continue;
            }
            total_bytes = total_bytes.saturating_add(meta.len());
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "attachment".into());
            let mime = guess_mime_type(p).to_string();
            file_names.push(name.clone());
            file_meta.push((raw.trim().to_string(), name, mime));
        }

        if file_meta.is_empty() {
            return Ok(GmailDraftResult {
                ok: false,
                draft_id: None,
                message_id: None,
                url: None,
                opened_in_brave: false,
                browser_label: String::new(),
                error_code: Some("no_files".into()),
                error_message: Some("No readable files to attach.".into()),
                file_names,
            });
        }

        if total_bytes > MAX_GMAIL_BYTES {
            return Ok(GmailDraftResult {
                ok: false,
                draft_id: None,
                message_id: None,
                url: None,
                opened_in_brave: false,
                browser_label: String::new(),
                error_code: Some("over_limit".into()),
                error_message: Some("Over Gmail's 25 MB limit".into()),
                file_names,
            });
        }

        let token = match get_gmail_access_token(&cal_clone) {
            GmailAuthStatus::Ready(t) => t,
            GmailAuthStatus::NotConnected => {
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("not_connected".into()),
                    error_message: Some("Connect Google to create Gmail drafts.".into()),
                    file_names,
                });
            }
            GmailAuthStatus::MissingScope => {
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("missing_scope".into()),
                    error_message: Some("Reconnect Google to allow Gmail drafts.".into()),
                    file_names,
                });
            }
            GmailAuthStatus::Error(err) => {
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("upload_failed".into()),
                    error_message: Some(err),
                    file_names,
                });
            }
        };

        let label = if file_names.len() == 1 {
            file_names[0].clone()
        } else {
            format!("{} files", file_names.len())
        };

        let _ = app.emit(
            "tray_progress",
            TrayProgressPayload {
                phase: "upload".into(),
                percent: 4,
                label: label.clone(),
            },
        );

        let mut loaded: Vec<(String, String, Vec<u8>)> = Vec::with_capacity(file_meta.len());
        for (path, name, mime) in file_meta {
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(e) => {
                    return Ok(GmailDraftResult {
                        ok: false,
                        draft_id: None,
                        message_id: None,
                        url: None,
                        opened_in_brave: false,
                        browser_label: String::new(),
                        error_code: Some("file_missing".into()),
                        error_message: Some(format!("Couldn't read {name}: {e}")),
                        file_names,
                    });
                }
            };
            loaded.push((name, mime, bytes));
        }

        let mime_payload = build_blank_draft_mime(&loaded);
        drop(loaded); // Release raw file buffers before uploading.

        let total_len = mime_payload.len() as u64;
        let reader = ProgressReader {
            data: mime_payload,
            pos: 0,
            total: total_len as usize,
            last_emit: Instant::now(),
            last_pct: 4,
            app: app.clone(),
            label: label.clone(),
        };

        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

        let resp = match client
            .post(GMAIL_DRAFT_UPLOAD_URL)
            .bearer_auth(&token)
            .header("Content-Type", "message/rfc822")
            .body(Body::sized(reader, total_len))
            .send()
        {
            Ok(r) => r,
            Err(e) => {
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("upload_failed".into()),
                    error_message: Some(format!("Upload failed: {e}")),
                    file_names,
                });
            }
        };

        let status = resp.status();
        let body = resp.text().unwrap_or_default();

        if !status.is_success() {
            if is_scope_error(status.as_u16(), &body) {
                mark_gmail_scope_missing(&cal_clone);
                return Ok(GmailDraftResult {
                    ok: false,
                    draft_id: None,
                    message_id: None,
                    url: None,
                    opened_in_brave: false,
                    browser_label: String::new(),
                    error_code: Some("missing_scope".into()),
                    error_message: Some("Reconnect Google to allow Gmail drafts.".into()),
                    file_names,
                });
            }
            return Ok(GmailDraftResult {
                ok: false,
                draft_id: None,
                message_id: None,
                url: None,
                opened_in_brave: false,
                browser_label: String::new(),
                error_code: Some("upload_failed".into()),
                error_message: Some(format!(
                    "Gmail error ({}): {}",
                    status.as_u16(),
                    summarize_google_err(&body)
                )),
                file_names,
            });
        }

        let parsed: GmailDraftResponse = serde_json::from_str(&body).unwrap_or(GmailDraftResponse {
            id: None,
            message: None,
        });
        let draft_id = parsed.id;
        let message_id = parsed.message.and_then(|m| m.id);

        let url = match message_id.as_deref() {
            Some(mid) if !mid.trim().is_empty() => {
                format!("https://mail.google.com/mail/u/0/#drafts?compose={mid}")
            }
            _ => GMAIL_DRAFTS_FALLBACK_URL.to_string(),
        };

        let _ = app.emit(
            "tray_progress",
            TrayProgressPayload {
                phase: "upload".into(),
                percent: 100,
                label,
            },
        );

        let pref = {
            use tauri::Manager;
            app.state::<crate::window::WindowController>()
                .config
                .lock()
                .unwrap()
                .preferred_browser
                .clone()
        };
        let (opened_in_brave, browser_label) =
            open_url_in_preferred_browser(&url, &pref).unwrap_or((false, "Browser".into()));

        Ok(GmailDraftResult {
            ok: true,
            draft_id,
            message_id,
            url: Some(url),
            opened_in_brave,
            browser_label,
            error_code: None,
            error_message: None,
            file_names,
        })
    })
    .await
    .map_err(|e| format!("Gmail draft task join error: {e}"))?
}
