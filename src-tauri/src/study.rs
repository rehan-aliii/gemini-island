//! Persistent Study tab storage (`%APPDATA%\gemini-island\study_data.json`),
//! zero-flash `ShellExecuteW` launcher for URLs / local files / Spotify URIs,
//! and reliable native Win32 clipboard copy.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_SPOTIFY_STUDY_URI: &str = "spotify:genre:focus-page";
pub const DEFAULT_SPOTIFY_STUDY_WEB: &str = "https://open.spotify.com/genre/focus-page";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyQuickLink {
    pub id: String,
    pub label: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyDeadline {
    pub id: String,
    pub title: String,
    /// YYYY-MM-DD (local)
    pub due_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyData {
    #[serde(default)]
    pub notes_by_class: HashMap<String, String>,
    #[serde(default)]
    pub links_by_class: HashMap<String, Vec<StudyQuickLink>>,
    #[serde(default)]
    pub deadlines: Vec<StudyDeadline>,
    #[serde(default = "default_spotify_target")]
    pub spotify_target: String,
}

fn default_spotify_target() -> String {
    DEFAULT_SPOTIFY_STUDY_URI.to_string()
}

impl Default for StudyData {
    fn default() -> Self {
        Self {
            notes_by_class: HashMap::new(),
            links_by_class: HashMap::new(),
            deadlines: Vec::new(), // Intentionally blank — ready for spring syllabi
            spotify_target: default_spotify_target(),
        }
    }
}

fn study_data_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("study_data.json"))
}

fn load_study_from_disk() -> StudyData {
    if crate::is_demo_mode() {
        return StudyData::default();
    }
    let Some(path) = study_data_path() else {
        return StudyData::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<StudyData>(&raw).ok())
        .map(|mut data| {
            if data.spotify_target.trim().is_empty() {
                data.spotify_target = default_spotify_target();
            }
            data
        })
        .unwrap_or_default()
}

fn save_study_to_disk(data: &StudyData) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = study_data_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = crate::window::write_atomic(&path, json.as_bytes());
    }
}

/// Converts `https://open.spotify.com/<type>/<id>...` URLs into native
/// `spotify:<type>:<id>` URIs so Spotify opens straight in the desktop app.
pub fn normalize_spotify_uri(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (
            DEFAULT_SPOTIFY_STUDY_URI.to_string(),
            DEFAULT_SPOTIFY_STUDY_WEB.to_string(),
        );
    }

    if let Some(rest) = trimmed.strip_prefix("spotify:") {
        let parts: Vec<&str> = rest.split(':').filter(|s| !s.is_empty()).collect();
        let web_fallback = if parts.len() >= 2 {
            format!("https://open.spotify.com/{}/{}", parts[0], parts[1])
        } else {
            DEFAULT_SPOTIFY_STUDY_WEB.to_string()
        };
        return (trimmed.to_string(), web_fallback);
    }

    // Parse open.spotify.com URLs (including intl-xx prefixes like /intl-en/playlist/...)
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        if host == "open.spotify.com" || host.ends_with(".spotify.com") {
            let mut segments: Vec<&str> = parsed
                .path_segments()
                .map(|iter| iter.filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            if let Some(first) = segments.first() {
                if first.starts_with("intl-") {
                    segments.remove(0);
                }
            }
            if segments.len() >= 2 {
                let kind = segments[0];
                let id = segments[1];
                let native = format!("spotify:{kind}:{id}");
                let web = format!("https://open.spotify.com/{kind}/{id}");
                return (native, web);
            }
            return (
                DEFAULT_SPOTIFY_STUDY_URI.to_string(),
                DEFAULT_SPOTIFY_STUDY_WEB.to_string(),
            );
        }
        return (
            DEFAULT_SPOTIFY_STUDY_URI.to_string(),
            DEFAULT_SPOTIFY_STUDY_WEB.to_string(),
        );
    }

    (
        DEFAULT_SPOTIFY_STUDY_URI.to_string(),
        DEFAULT_SPOTIFY_STUDY_WEB.to_string(),
    )
}

#[tauri::command]
pub fn load_study_data() -> StudyData {
    load_study_from_disk()
}

#[tauri::command]
pub fn save_study_data(mut data: StudyData) -> StudyData {
    if data.spotify_target.trim().is_empty() {
        data.spotify_target = default_spotify_target();
    } else {
        let (native, _) = normalize_spotify_uri(&data.spotify_target);
        data.spotify_target = native;
    }
    save_study_to_disk(&data);
    data
}

fn validate_external_target(cleaned: &str) -> Result<(), String> {
    if cleaned.starts_with(r"\\") {
        return Err("Network UNC targets are blocked for safety.".into());
    }
    if let Ok(parsed) = url::Url::parse(cleaned) {
        let scheme = parsed.scheme().to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https" | "spotify") {
            return Ok(());
        }
        // On Windows, drive-letter paths parse as scheme "c"/"d"/etc.
        if !(scheme.len() == 1 && scheme.as_bytes()[0].is_ascii_alphabetic()) {
            return Err(format!("Blocked URL scheme '{scheme}:' for safety."));
        }
    }
    let path = std::path::Path::new(cleaned);
    if !path.exists() {
        return Err("Target file or URL does not exist.".into());
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "exe" | "bat" | "cmd" | "ps1" | "vbs" | "vbe" | "js" | "jse" | "hta" | "scr" | "msi" | "lnk" | "pif" | "com"
        ) {
            return Err(format!("Blocked executable target (.{lower}) for safety."));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn open_external_target(target: String) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let cleaned = target.trim().trim_matches('"');
    if cleaned.is_empty() {
        return Err("Target path or URL is empty.".into());
    }
    validate_external_target(cleaned)?;

    #[cfg(target_os = "windows")]
    {
        return win32::shell_execute_open(cleaned);
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("open_external_target is Windows-only.".into())
    }
}

#[tauri::command]
pub fn open_spotify_study(target: Option<String>) -> Result<String, String> {
    let raw = target
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| load_study_from_disk().spotify_target);
    let (native_uri, web_fallback) = normalize_spotify_uri(&raw);
    if crate::is_demo_mode() {
        return Ok(native_uri);
    }

    #[cfg(target_os = "windows")]
    {
        if win32::shell_execute_open(&native_uri).is_ok() {
            return Ok(native_uri);
        }
        // If Windows reports no handler for spotify:, fall back gracefully to the web URL.
        win32::shell_execute_open(&web_fallback)?;
        return Ok(web_fallback);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (native_uri, web_fallback);
        Err("open_spotify_study is Windows-only.".into())
    }
}

pub(crate) fn copy_text_native(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return win32::set_clipboard_text(text);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err("copy_to_clipboard is Windows-only.".into())
    }
}

pub(crate) fn read_clipboard_text_native() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        return win32::get_clipboard_text();
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("read_clipboard_text is Windows-only.".into())
    }
}

#[tauri::command]
pub fn copy_to_clipboard(text: String) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    copy_text_native(&text)
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const CF_UNICODETEXT: u32 = 13;

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn shell_execute_open(target: &str) -> Result<(), String> {
        let op = wide("open");
        let file = wide(target);
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;

        // Per Win32 docs, ShellExecuteW returns > 32 on success.
        if result > 32 {
            Ok(())
        } else {
            Err(format!(
                "ShellExecuteW failed with code {result} for {target}"
            ))
        }
    }

    pub fn set_clipboard_text(text: &str) -> Result<(), String> {
        let wide_chars = wide(text);
        let byte_len = wide_chars.len() * std::mem::size_of::<u16>();

        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("Failed to open Windows clipboard.".into());
            }

            if EmptyClipboard() == 0 {
                CloseClipboard();
                return Err("Failed to empty Windows clipboard.".into());
            }

            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                CloseClipboard();
                return Err("Failed to allocate clipboard memory.".into());
            }

            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return Err("Failed to lock clipboard memory.".into());
            }

            std::ptr::copy_nonoverlapping(wide_chars.as_ptr(), ptr, wide_chars.len());
            GlobalUnlock(hmem);

            if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return Err("Failed to set clipboard data.".into());
            }

            CloseClipboard();
        }
        Ok(())
    }

    pub fn get_clipboard_text() -> Result<String, String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("Failed to open Windows clipboard.".into());
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                CloseClipboard();
                return Err("Clipboard doesn't contain text or a link.".into());
            }
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                CloseClipboard();
                return Err("Failed to read clipboard memory.".into());
            }
            let global_bytes = GlobalSize(handle);
            let max_elems = (global_bytes / std::mem::size_of::<u16>()).min(1_000_000);
            let mut len = 0usize;
            while len < max_elems && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            GlobalUnlock(handle);
            CloseClipboard();
            Ok(text)
        }
    }
}
