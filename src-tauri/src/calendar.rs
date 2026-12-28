//! Real Google Calendar API v3 integration with free local OAuth2 loopback flow,
//! PKCE (S256), silent token refresh, and Windows DPAPI encrypted storage.
//!
//! Intentionally uses NO Google Tasks API: checkable tasks are stored natively as
//! Google Calendar events prefixed with `☐ ` (open) or `✅ ` (completed).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use url::{form_urlencoded, Url};

const OAUTH_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const OAUTH_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const CALENDAR_EVENTS_URL: &str =
    "https://www.googleapis.com/calendar/v3/calendars/primary/events";
pub const GMAIL_COMPOSE_SCOPE: &str = "https://www.googleapis.com/auth/gmail.compose";
const OAUTH_SCOPES: &str =
    "https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/gmail.compose";

const TASK_OPEN_PREFIX: &str = "☐ ";
const TASK_DONE_PREFIX: &str = "✅ ";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub date: String, // YYYY-MM-DD (local)
    pub title: String,
    pub start_time: String,
    pub end_time: String,
    pub color: String,
    pub meeting_url: Option<String>,
    pub is_all_day: bool,
    pub start_sort_key: i64,
    pub end_sort_key: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarTask {
    pub id: String,
    pub date: String, // YYYY-MM-DD (local)
    pub title: String,
    pub time_label: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarAgenda {
    pub connected: bool,
    pub auth_in_progress: bool,
    pub auth_error: Option<String>,
    pub sync_error: Option<String>,
    pub saved_client_id: Option<String>,
    #[serde(default)]
    pub has_saved_client_secret: bool,
    pub next_event_label: String,
    pub today_date: String,
    pub week_start: String,
    pub events: Vec<CalendarEvent>,
    pub tasks: Vec<CalendarTask>,
    pub last_synced_at: Option<u64>,
    #[serde(default)]
    pub gmail_scope_granted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCredentials {
    client_id: String,
    client_secret: String,
    access_token: String,
    refresh_token: String,
    expires_at_unix: u64,
    #[serde(default)]
    scope: String,
}

fn scope_contains_gmail_compose(scope: &str) -> bool {
    scope
        .split_whitespace()
        .any(|s| s == GMAIL_COMPOSE_SCOPE || s == "https://mail.google.com/")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedOAuthClient {
    client_id: String,
    client_secret: String,
}

struct CalendarInner {
    creds: Option<StoredCredentials>,
    saved_client_id: Option<String>,
    saved_client_secret: Option<String>,
    auth_in_progress: bool,
    auth_error: Option<String>,
    sync_error: Option<String>,
    week_start: String,
    events: Vec<CalendarEvent>,
    tasks: Vec<CalendarTask>,
    today_next_label: String,
    last_synced_at: Option<u64>,
}

#[derive(Clone)]
pub struct CalendarState {
    inner: Arc<Mutex<CalendarInner>>,
    auth_cancel: Arc<Mutex<Arc<AtomicBool>>>,
}

impl Default for CalendarState {
    fn default() -> Self {
        let today = current_local_date();
        let week_start = week_start_sunday(&today);
        let creds = load_credentials();
        let fallback_client = if creds.is_none() {
            load_oauth_client()
        } else {
            None
        };
        let saved_client_id = creds
            .as_ref()
            .map(|c| c.client_id.clone())
            .or_else(|| fallback_client.as_ref().map(|c| c.client_id.clone()));
        let saved_client_secret = creds
            .as_ref()
            .map(|c| c.client_secret.clone())
            .or_else(|| fallback_client.as_ref().map(|c| c.client_secret.clone()));
        let connected = creds.is_some();

        Self {
            inner: Arc::new(Mutex::new(CalendarInner {
                creds,
                saved_client_id,
                saved_client_secret,
                auth_in_progress: false,
                auth_error: None,
                sync_error: None,
                week_start,
                events: Vec::new(),
                tasks: Vec::new(),
                today_next_label: if connected {
                    "Syncing…".into()
                } else {
                    "Calendar".into()
                },
                last_synced_at: None,
            })),
            auth_cancel: Arc::new(Mutex::new(Arc::new(AtomicBool::new(false)))),
        }
    }
}

impl CalendarInner {
    fn snapshot(&self) -> CalendarAgenda {
        let today_date = current_local_date();
        let connected = self.creds.is_some();
        let next_event_label = if !connected {
            "Calendar".into()
        } else {
            self.today_next_label.clone()
        };

        let gmail_scope_granted = self
            .creds
            .as_ref()
            .map(|c| scope_contains_gmail_compose(&c.scope))
            .unwrap_or(false);

        CalendarAgenda {
            connected,
            auth_in_progress: self.auth_in_progress,
            auth_error: self.auth_error.clone(),
            sync_error: self.sync_error.clone(),
            saved_client_id: self.saved_client_id.clone(),
            has_saved_client_secret: self
                .saved_client_secret
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false),
            next_event_label,
            today_date,
            week_start: self.week_start.clone(),
            events: self.events.clone(),
            tasks: self.tasks.clone(),
            last_synced_at: self.last_synced_at,
            gmail_scope_granted,
        }
    }
}

// ============================================================================
// Secure credential persistence (Windows DPAPI)
// ============================================================================

fn credentials_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("google_calendar.dpapi"))
}

fn oauth_client_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("oauth_client.json"))
}

fn load_oauth_client() -> Option<SavedOAuthClient> {
    if crate::is_demo_mode() {
        return None;
    }
    let path = oauth_client_path()?;
    let raw = fs::read_to_string(&path).ok()?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    serde_json::from_str(trimmed).ok()
}

fn delete_oauth_client() {
    if let Some(path) = oauth_client_path() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(target_os = "windows")]
mod dpapi {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let desc: Vec<u16> = OsStr::new("Gemini Island Google Calendar")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: plaintext.len() as u32,
            pbData: plaintext.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };

        unsafe {
            let ok = CryptProtectData(
                &in_blob,
                desc.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if ok == 0 || out_blob.pbData.is_null() {
                return Err("Windows DPAPI encryption failed.".into());
            }
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let encrypted = slice.to_vec();
            let _ = LocalFree(out_blob.pbData as *mut _);
            Ok(encrypted)
        }
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: ciphertext.len() as u32,
            pbData: ciphertext.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };

        unsafe {
            let ok = CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if ok == 0 || out_blob.pbData.is_null() {
                return Err("Windows DPAPI decryption failed.".into());
            }
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let decrypted = slice.to_vec();
            let _ = LocalFree(out_blob.pbData as *mut _);
            Ok(decrypted)
        }
    }
}

fn save_credentials(creds: &StoredCredentials) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let path = credentials_path().ok_or("Could not resolve APPDATA directory.")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_vec(creds).map_err(|e| format!("Failed to serialize creds: {e}"))?;
    #[cfg(target_os = "windows")]
    let data = dpapi::protect(&json)?;
    #[cfg(not(target_os = "windows"))]
    let data = json;

    crate::window::write_atomic(&path, &data).map_err(|e| format!("Failed to write credentials: {e}"))
}

fn load_credentials() -> Option<StoredCredentials> {
    if crate::is_demo_mode() {
        return None;
    }
    let path = credentials_path()?;
    let raw = fs::read(&path).ok()?;
    #[cfg(target_os = "windows")]
    let plain = dpapi::unprotect(&raw).ok()?;
    #[cfg(not(target_os = "windows"))]
    let plain = raw;
    serde_json::from_slice(&plain).ok()
}

fn delete_credentials() {
    if let Some(path) = credentials_path() {
        let _ = fs::remove_file(path);
    }
}

// ============================================================================
// System browser launch (ShellExecuteW avoids cmd.exe & escaping bugs)
// ============================================================================

fn open_system_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let target: Vec<u16> = OsStr::new(url)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) <= 32 {
            return Err("Failed to open default browser for Google Sign-In.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err("System browser launch is only implemented on Windows.".into())
    }
}

// ============================================================================
// Date & DST-aware timezone helpers (pure Rust + Win32)
// ============================================================================

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Howard Hinnant's civil-from-days algorithm: days since 1970-01-01 -> (Y, M, D).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Howard Hinnant's days-from-civil algorithm: (Y, M, D) -> days since 1970-01-01.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn parse_date_key(s: &str) -> Option<(i32, u32, u32)> {
    let mut parts = s.trim().split('-');
    let y = parts.next()?.parse::<i32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn format_date_key(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn add_days(date_key: &str, delta: i64) -> String {
    let Some((y, m, d)) = parse_date_key(date_key) else {
        return date_key.to_string();
    };
    let (ny, nm, nd) = civil_from_days(days_from_civil(y, m, d) + delta);
    format_date_key(ny, nm, nd)
}

/// 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
fn weekday_sunday0(date_key: &str) -> i64 {
    let Some((y, m, d)) = parse_date_key(date_key) else {
        return 0;
    };
    // 1970-01-01 was Thursday (4).
    (days_from_civil(y, m, d) + 4).rem_euclid(7)
}

fn week_start_sunday(date_key: &str) -> String {
    let wd = weekday_sunday0(date_key);
    add_days(date_key, -wd)
}

fn current_local_date() -> String {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut st) };
        format_date_key(st.wYear as i32, st.wMonth as u32, st.wDay as u32)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let days = (now_unix() as i64).div_euclid(86_400);
        let (y, m, d) = civil_from_days(days);
        format_date_key(y, m, d)
    }
}

fn format_time_12h(hour: u32, minute: u32) -> String {
    let period = if hour < 12 { "AM" } else { "PM" };
    let h12 = match hour % 12 {
        0 => 12,
        n => n,
    };
    format!("{h12}:{minute:02} {period}")
}

fn format_rfc3339_utc(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let min = (secs_of_day % 3_600) / 60;
    let sec = secs_of_day % 60;
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Converts local `YYYY-MM-DD` 00:00:00 to UTC unix seconds using Windows DST rules.
fn local_midnight_to_unix(date_key: &str) -> i64 {
    let Some((y, m, d)) = parse_date_key(date_key) else {
        return now_unix() as i64;
    };

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows_sys::Win32::System::Time::{
            GetTimeZoneInformationForYear, SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime,
            TIME_ZONE_INFORMATION,
        };
        unsafe {
            let local_st = SYSTEMTIME {
                wYear: y as u16,
                wMonth: m as u16,
                wDayOfWeek: 0,
                wDay: d as u16,
                wHour: 0,
                wMinute: 0,
                wSecond: 0,
                wMilliseconds: 0,
            };
            let mut tzi: TIME_ZONE_INFORMATION = std::mem::zeroed();
            let tz_ptr = if GetTimeZoneInformationForYear(y as u16, std::ptr::null(), &mut tzi) != 0
            {
                &tzi as *const TIME_ZONE_INFORMATION
            } else {
                std::ptr::null()
            };
            let mut utc_st: SYSTEMTIME = std::mem::zeroed();
            if TzSpecificLocalTimeToSystemTime(tz_ptr, &local_st, &mut utc_st) != 0 {
                let mut ft: FILETIME = std::mem::zeroed();
                if SystemTimeToFileTime(&utc_st, &mut ft) != 0 {
                    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
                    // Windows FILETIME epoch is 1601-01-01; diff to 1970-01-01 is 11644473600s.
                    return (ticks / 10_000_000) as i64 - 11_644_473_600;
                }
            }
        }
    }

    days_from_civil(y, m, d) * 86_400
}

/// Converts UTC unix seconds to local `(date_key, hour, minute)`.
fn unix_to_local(unix_secs: i64) -> (String, u32, u32) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows_sys::Win32::System::Time::{
            FileTimeToSystemTime, GetTimeZoneInformationForYear, SystemTimeToTzSpecificLocalTime,
            TIME_ZONE_INFORMATION,
        };
        let ticks = ((unix_secs + 11_644_473_600).max(0) as u64) * 10_000_000;
        let ft = FILETIME {
            dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        unsafe {
            let mut utc_st: SYSTEMTIME = std::mem::zeroed();
            if FileTimeToSystemTime(&ft, &mut utc_st) != 0 {
                let mut tzi: TIME_ZONE_INFORMATION = std::mem::zeroed();
                let tz_ptr = if GetTimeZoneInformationForYear(
                    utc_st.wYear,
                    std::ptr::null(),
                    &mut tzi,
                ) != 0
                {
                    &tzi as *const TIME_ZONE_INFORMATION
                } else {
                    std::ptr::null()
                };
                let mut local_st: SYSTEMTIME = std::mem::zeroed();
                if SystemTimeToTzSpecificLocalTime(tz_ptr, &utc_st, &mut local_st) != 0 {
                    return (
                        format_date_key(
                            local_st.wYear as i32,
                            local_st.wMonth as u32,
                            local_st.wDay as u32,
                        ),
                        local_st.wHour as u32,
                        local_st.wMinute as u32,
                    );
                }
            }
        }
    }

    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    (
        format_date_key(y, m, d),
        (secs_of_day / 3_600) as u32,
        ((secs_of_day % 3_600) / 60) as u32,
    )
}

/// Parses an RFC 3339 timestamp (e.g. `2026-12-26T14:30:00-06:00` or `...Z`) to UTC unix seconds.
fn parse_rfc3339_to_unix(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let t_pos = s.find(['T', 't'])?;
    let (date_part, rest) = s.split_at(t_pos);
    let time_and_tz = &rest[1..];
    let (y, m, d) = parse_date_key(date_part)?;

    let (time_part, offset_secs): (&str, i64) = if let Some(stripped) = time_and_tz.strip_suffix(['Z', 'z']) {
        (stripped, 0)
    } else if let Some(pos) = time_and_tz.rfind(['+', '-']) {
        let (tp, tz) = time_and_tz.split_at(pos);
        let sign = if tz.starts_with('-') { -1i64 } else { 1i64 };
        let tz_digits = &tz[1..];
        let mut tz_parts = tz_digits.split(':');
        let off_h = tz_parts.next()?.parse::<i64>().ok()?;
        let off_m = tz_parts.next().unwrap_or("0").parse::<i64>().ok()?;
        (tp, sign * (off_h * 3_600 + off_m * 60))
    } else {
        (time_and_tz, 0)
    };

    let mut hms = time_part.split(':');
    let hour = hms.next()?.parse::<i64>().ok()?;
    let min = hms.next()?.parse::<i64>().ok()?;
    let sec_raw = hms.next().unwrap_or("0");
    let sec = sec_raw.split('.').next()?.parse::<i64>().ok()?;

    let days = days_from_civil(y, m, d);
    let local_epoch = days * 86_400 + hour * 3_600 + min * 60 + sec;
    Some(local_epoch - offset_secs)
}

// ============================================================================
// Google Calendar color & meeting link parsing
// ============================================================================

fn google_color_hex(color_id: Option<&str>) -> String {
    match color_id.unwrap_or("") {
        "1" => "#A78BFA",  // Lavender
        "2" => "#34D399",  // Sage
        "3" => "#C084FC",  // Grape
        "4" => "#FB7185",  // Flamingo
        "5" => "#FBBF24",  // Banana
        "6" => "#FB923C",  // Tangerine
        "7" => "#38BDF8",  // Peacock
        "8" => "#94A3B8",  // Graphite
        "9" => "#60A5FA",  // Blueberry
        "10" => "#4ADE80", // Basil
        "11" => "#F87171", // Tomato
        _ => "#60A5FA",
    }
    .to_string()
}

fn find_meeting_url_in_text(text: &str) -> Option<String> {
    let patterns = [
        "https://meet.google.com/",
        "https://teams.microsoft.com/",
        "https://zoom.us/",
    ];
    for pat in patterns {
        if let Some(start) = text.find(pat) {
            let slice = &text[start..];
            let end = slice
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
                .unwrap_or(slice.len());
            let candidate = slice[..end].trim_end_matches(['.', ',', ';']);
            if candidate.len() > pat.len() {
                return Some(candidate.to_string());
            }
        }
    }
    // Match subdomain Zoom links like https://us02web.zoom.us/j/...
    if let Some(idx) = text.find(".zoom.us/") {
        let prefix = &text[..idx];
        if let Some(scheme) = prefix.rfind("https://") {
            let slice = &text[scheme..];
            let end = slice
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
                .unwrap_or(slice.len());
            let candidate = slice[..end].trim_end_matches(['.', ',', ';']);
            return Some(candidate.to_string());
        }
    }
    None
}

fn extract_meeting_url(evt: &GoogleEvent) -> Option<String> {
    if let Some(link) = &evt.hangout_link {
        if !link.trim().is_empty() {
            return Some(link.trim().to_string());
        }
    }
    if let Some(conf) = &evt.conference_data {
        if let Some(entries) = &conf.entry_points {
            for entry in entries {
                if entry.entry_point_type.as_deref() == Some("video") {
                    if let Some(uri) = &entry.uri {
                        if !uri.trim().is_empty() {
                            return Some(uri.trim().to_string());
                        }
                    }
                }
            }
        }
    }
    if let Some(loc) = &evt.location {
        if let Some(url) = find_meeting_url_in_text(loc) {
            return Some(url);
        }
    }
    if let Some(desc) = &evt.description {
        if let Some(url) = find_meeting_url_in_text(desc) {
            return Some(url);
        }
    }
    None
}

// ============================================================================
// Google OAuth2 & Calendar REST API types
// ============================================================================

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleEventsList {
    items: Option<Vec<GoogleEvent>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEvent {
    id: Option<String>,
    status: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    location: Option<String>,
    color_id: Option<String>,
    hangout_link: Option<String>,
    conference_data: Option<ConferenceData>,
    start: Option<GoogleEventTime>,
    end: Option<GoogleEventTime>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConferenceData {
    entry_points: Option<Vec<ConferenceEntryPoint>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConferenceEntryPoint {
    entry_point_type: Option<String>,
    uri: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEventTime {
    date: Option<String>,
    date_time: Option<String>,
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))
}

fn encode_form(pairs: &[(&str, &str)]) -> String {
    let mut ser = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

fn random_base64url(len: usize) -> Result<String, String> {
    let mut buf = vec![0u8; len];
    getrandom::fill(&mut buf).map_err(|e| format!("CSPRNG error: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn refresh_access_token_if_needed(
    state: &CalendarState,
    client: &Client,
) -> Result<String, String> {
    let creds = {
        let inner = state.inner.lock().unwrap();
        inner
            .creds
            .clone()
            .ok_or_else(|| "Not connected to Google Calendar.".to_string())?
    };

    if now_unix() + 60 < creds.expires_at_unix && !creds.access_token.is_empty() {
        return Ok(creds.access_token);
    }

    if creds.refresh_token.is_empty() {
        return Err("Missing refresh token. Please reconnect Google Calendar.".into());
    }

    let body = encode_form(&[
        ("client_id", &creds.client_id),
        ("client_secret", &creds.client_secret),
        ("refresh_token", &creds.refresh_token),
        ("grant_type", "refresh_token"),
    ]);

    let resp = client
        .post(OAUTH_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| format!("Token refresh request failed: {e}"))?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        if text.contains("invalid_grant") {
            let mut inner = state.inner.lock().unwrap();
            let saved_id = inner.creds.as_ref().map(|c| c.client_id.clone());
            let saved_secret = inner.creds.as_ref().map(|c| c.client_secret.clone());
            inner.creds = None;
            inner.saved_client_id = saved_id.or_else(|| inner.saved_client_id.clone());
            inner.saved_client_secret = saved_secret.or_else(|| inner.saved_client_secret.clone());
            inner.events.clear();
            inner.tasks.clear();
            inner.auth_error = Some("Session expired. Please sign in again.".into());
            delete_credentials();
        }
        return Err("Google session expired. Please sign in again.".into());
    }

    let parsed: TokenResponse =
        serde_json::from_str(&text).map_err(|e| format!("Invalid token response: {e}"))?;
    let next_scope = parsed
        .scope
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(creds.scope);
    let updated = StoredCredentials {
        client_id: creds.client_id,
        client_secret: creds.client_secret,
        access_token: parsed.access_token.clone(),
        refresh_token: parsed.refresh_token.unwrap_or(creds.refresh_token),
        expires_at_unix: now_unix() + parsed.expires_in.unwrap_or(3600),
        scope: next_scope,
    };
    let _ = save_credentials(&updated);
    state.inner.lock().unwrap().creds = Some(updated);
    Ok(parsed.access_token)
}

pub enum GmailAuthStatus {
    Ready(String),
    NotConnected,
    MissingScope,
    Error(String),
}

pub fn google_auth_summary(state: &CalendarState) -> (bool, bool, bool) {
    let inner = state.inner.lock().unwrap();
    let connected = inner.creds.is_some();
    let gmail_scope = inner
        .creds
        .as_ref()
        .map(|c| scope_contains_gmail_compose(&c.scope))
        .unwrap_or(false);
    let has_saved_client = inner
        .saved_client_id
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        && inner
            .saved_client_secret
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    (connected, gmail_scope, has_saved_client)
}

/// Returns a refreshed access token verified to hold the `gmail.compose` scope.
/// For legacy credentials saved before scope tracking was added, checks Google's
/// lightweight `tokeninfo` endpoint once and caches the granted scopes into DPAPI storage.
pub fn get_gmail_access_token(state: &CalendarState) -> GmailAuthStatus {
    let Some(_creds) = state.inner.lock().unwrap().creds.clone() else {
        return GmailAuthStatus::NotConnected;
    };
    let client = match http_client() {
        Ok(c) => c,
        Err(e) => return GmailAuthStatus::Error(e),
    };
    let token = match refresh_access_token_if_needed(state, &client) {
        Ok(t) => t,
        Err(e) => {
            if state.inner.lock().unwrap().creds.is_none() {
                return GmailAuthStatus::NotConnected;
            }
            return GmailAuthStatus::Error(e);
        }
    };

    let current_scope = state
        .inner
        .lock()
        .unwrap()
        .creds
        .as_ref()
        .map(|c| c.scope.clone())
        .unwrap_or_default();

    if !current_scope.trim().is_empty() {
        return if scope_contains_gmail_compose(&current_scope) {
            GmailAuthStatus::Ready(token)
        } else {
            GmailAuthStatus::MissingScope
        };
    }

    // Legacy DPAPI token with no stored scope: query tokeninfo via POST form body (not URL query).
    if let Ok(resp) = client
        .post("https://oauth2.googleapis.com/tokeninfo")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(encode_form(&[("access_token", &token)]))
        .send()
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>() {
                if let Some(scope_str) = val.get("scope").and_then(|v| v.as_str()) {
                    let mut inner = state.inner.lock().unwrap();
                    if let Some(c) = inner.creds.as_mut() {
                        c.scope = scope_str.to_string();
                        let _ = save_credentials(c);
                    }
                    return if scope_contains_gmail_compose(scope_str) {
                        GmailAuthStatus::Ready(token)
                    } else {
                        GmailAuthStatus::MissingScope
                    };
                }
            }
        }
    }

    GmailAuthStatus::MissingScope
}

/// Clears the cached `gmail.compose` scope marker if Gmail API returns 403 insufficient scope.
pub fn mark_gmail_scope_missing(state: &CalendarState) {
    let mut inner = state.inner.lock().unwrap();
    if let Some(c) = inner.creds.as_mut() {
        let filtered: Vec<&str> = c
            .scope
            .split_whitespace()
            .filter(|s| *s != GMAIL_COMPOSE_SCOPE)
            .collect();
        c.scope = filtered.join(" ");
        let _ = save_credentials(c);
    }
}

fn parse_google_task_prefix(summary: &str) -> Option<(bool, String)> {
    let trimmed = summary.trim_start();
    if let Some(rest) = trimmed.strip_prefix('☐') {
        return Some((false, rest.trim().to_string()));
    }
    if let Some(rest) = trimmed.strip_prefix('✅') {
        return Some((true, rest.trim().to_string()));
    }
    None
}

fn parse_week_items(
    items: Vec<GoogleEvent>,
    week_start: &str,
) -> (Vec<CalendarEvent>, Vec<CalendarTask>) {
    let week_end_inclusive = add_days(week_start, 6);
    let mut events = Vec::new();
    let mut tasks = Vec::new();

    for evt in items {
        if evt.status.as_deref() == Some("cancelled") {
            continue;
        }
        let Some(id) = evt.id.clone() else {
            continue;
        };
        let summary = evt
            .summary
            .as_deref()
            .unwrap_or("(No title)")
            .trim()
            .to_string();
        let Some(start) = evt.start.as_ref() else {
            continue;
        };

        let task_match = parse_google_task_prefix(&summary);

        if let Some(date_str) = &start.date {
            // All-day event or task. Google's end.date is exclusive.
            let start_date = date_str.trim().to_string();
            let end_exclusive = evt
                .end
                .as_ref()
                .and_then(|e| e.date.as_deref())
                .map(str::trim)
                .map(ToString::to_string)
                .unwrap_or_else(|| add_days(&start_date, 1));

            if let Some((completed, task_title)) = task_match {
                tasks.push(CalendarTask {
                    id,
                    date: start_date,
                    title: task_title,
                    time_label: "All day".into(),
                    completed,
                });
            } else {
                // Expand multi-day all-day events across each day in the visible week.
                let mut day = if start_date < week_start.to_string() {
                    week_start.to_string()
                } else {
                    start_date.clone()
                };
                let limit = if end_exclusive > add_days(&week_end_inclusive, 1) {
                    add_days(&week_end_inclusive, 1)
                } else {
                    end_exclusive
                };
                let color = google_color_hex(evt.color_id.as_deref());
                let meeting_url = extract_meeting_url(&evt);
                let mut guard = 0;
                while day < limit && guard < 8 {
                    events.push(CalendarEvent {
                        id: if guard == 0 {
                            id.clone()
                        } else {
                            format!("{id}__{day}")
                        },
                        date: day.clone(),
                        title: summary.clone(),
                        start_time: "All day".into(),
                        end_time: String::new(),
                        color: color.clone(),
                        meeting_url: meeting_url.clone(),
                        is_all_day: true,
                        start_sort_key: 0,
                        end_sort_key: 0,
                    });
                    day = add_days(&day, 1);
                    guard += 1;
                }
            }
        } else if let Some(start_dt) = &start.date_time {
            let Some(start_unix) = parse_rfc3339_to_unix(start_dt) else {
                continue;
            };
            let end_unix = evt
                .end
                .as_ref()
                .and_then(|e| e.date_time.as_deref())
                .and_then(parse_rfc3339_to_unix)
                .unwrap_or(start_unix + 1800);

            let (start_date, start_h, start_m) = unix_to_local(start_unix);
            let (_, end_h, end_m) = unix_to_local(end_unix);
            let start_label = format_time_12h(start_h, start_m);
            let end_label = format_time_12h(end_h, end_m);

            if let Some((completed, task_title)) = task_match {
                tasks.push(CalendarTask {
                    id,
                    date: start_date,
                    title: task_title,
                    time_label: start_label,
                    completed,
                });
            } else {
                events.push(CalendarEvent {
                    id,
                    date: start_date,
                    title: summary,
                    start_time: start_label,
                    end_time: end_label,
                    color: google_color_hex(evt.color_id.as_deref()),
                    meeting_url: extract_meeting_url(&evt),
                    is_all_day: false,
                    start_sort_key: start_unix,
                    end_sort_key: end_unix,
                });
            }
        }
    }

    events.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.start_sort_key.cmp(&b.start_sort_key))
            .then_with(|| a.title.cmp(&b.title))
    });

    tasks.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.completed.cmp(&b.completed))
            .then_with(|| a.title.cmp(&b.title))
    });

    (events, tasks)
}

fn compute_next_event_label(events: &[CalendarEvent], today: &str) -> String {
    let now = now_unix() as i64;
    let today_timed: Vec<&CalendarEvent> = events
        .iter()
        .filter(|e| e.date == today && !e.is_all_day)
        .collect();

    if let Some(upcoming) = today_timed.iter().find(|e| e.start_sort_key > now) {
        return upcoming.start_time.clone();
    }
    if today_timed
        .iter()
        .any(|e| e.start_sort_key <= now && e.end_sort_key > now)
    {
        return "Now".into();
    }
    if events.iter().any(|e| e.date == today && e.is_all_day) {
        return "All day".into();
    }
    "Clear".into()
}

fn fetch_week_blocking(state: &CalendarState, week_start: &str) -> Result<CalendarAgenda, String> {
    let client = http_client()?;
    let token = refresh_access_token_if_needed(state, &client)?;

    let time_min = format_rfc3339_utc(local_midnight_to_unix(week_start));
    let time_max = format_rfc3339_utc(local_midnight_to_unix(&add_days(week_start, 7)));

    let url = Url::parse_with_params(
        CALENDAR_EVENTS_URL,
        &[
            ("timeMin", time_min.as_str()),
            ("timeMax", time_max.as_str()),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("maxResults", "120"),
        ],
    )
    .map_err(|e| format!("Failed to build Google Calendar URL: {e}"))?;

    let resp = client
        .get(url)
        .bearer_auth(&token)
        .send()
        .map_err(|e| format!("Failed to reach Google Calendar: {e}"))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let err_text = resp.text().unwrap_or_default();
        return Err(format!("Google Calendar error ({code}): {}", summarize_google_err(&err_text)));
    }

    let list: GoogleEventsList = resp
        .json()
        .map_err(|e| format!("Invalid Calendar response: {e}"))?;

    let (events, tasks) = parse_week_items(list.items.unwrap_or_default(), week_start);
    let today = current_local_date();
    let current_week_start = week_start_sunday(&today);

    // If viewing another week, keep today's next-event ticker accurate separately.
    let today_next_override = if week_start == current_week_start {
        Some(compute_next_event_label(&events, &today))
    } else {
        fetch_today_next_label(&client, &token, &today).ok()
    };

    let mut inner = state.inner.lock().unwrap();
    inner.week_start = week_start.to_string();
    inner.events = events;
    inner.tasks = tasks;
    inner.sync_error = None;
    inner.auth_error = None;
    inner.last_synced_at = Some(now_unix());
    if let Some(label) = today_next_override {
        inner.today_next_label = label;
    }
    Ok(inner.snapshot())
}

fn fetch_today_next_label(client: &Client, token: &str, today: &str) -> Result<String, String> {
    let time_min = format_rfc3339_utc(local_midnight_to_unix(today));
    let time_max = format_rfc3339_utc(local_midnight_to_unix(&add_days(today, 1)));
    let url = Url::parse_with_params(
        CALENDAR_EVENTS_URL,
        &[
            ("timeMin", time_min.as_str()),
            ("timeMax", time_max.as_str()),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("maxResults", "40"),
        ],
    )
    .map_err(|e| e.to_string())?;

    let resp = client.get(url).bearer_auth(token).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err("today fetch failed".into());
    }
    let list: GoogleEventsList = resp.json().map_err(|e| e.to_string())?;
    let (events, _) = parse_week_items(list.items.unwrap_or_default(), today);
    Ok(compute_next_event_label(&events, today))
}

fn summarize_google_err(body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = val
            .pointer("/error/message")
            .and_then(|v| v.as_str())
        {
            return msg.to_string();
        }
        if let Some(desc) = val.get("error_description").and_then(|v| v.as_str()) {
            return desc.to_string();
        }
    }
    body.chars().take(120).collect()
}

fn percent_encode_segment(id: &str) -> String {
    id.bytes()
        .flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![b as char]
            }
            _ => format!("%{b:02X}").chars().collect(),
        })
        .collect()
}

fn oauth_html_response(title: &str, subtitle: &str, ok: bool) -> String {
    let accent = if ok { "#34D399" } else { "#FB7185" };
    let body = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>{title}</title>
<style>body{{margin:0;height:100vh;display:flex;align-items:center;justify-content:center;
background:#09090d;color:#f5f5f7;font-family:-apple-system,Segoe UI Variable,Segoe UI,sans-serif}}
.card{{background:rgba(255,255,255,.06);border:1px solid rgba(255,255,255,.12);
border-radius:20px;padding:32px 38px;text-align:center;max-width:360px}}
.dot{{width:12px;height:12px;border-radius:50%;background:{accent};margin:0 auto 14px;
box-shadow:0 0 16px {accent}}}
h1{{margin:0 0 8px;font-size:18px;letter-spacing:-.02em}}p{{margin:0;font-size:13px;color:rgba(255,255,255,.6)}}
</style></head><body><div class="card"><div class="dot"></div><h1>{title}</h1><p>{subtitle}</p></div></body></html>"#
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

fn run_oauth_loopback(
    app: AppHandle,
    state: CalendarState,
    client_id: String,
    client_secret: String,
    cancel_flag: Arc<AtomicBool>,
) {
    let finish_err = |msg: String| {
        let mut inner = state.inner.lock().unwrap();
        inner.auth_in_progress = false;
        inner.auth_error = Some(msg);
        inner.saved_client_id = Some(client_id.clone());
        drop(inner);
        let _ = app.emit("calendar-updated", ());
    };

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => return finish_err(format!("Failed to bind local OAuth port: {e}")),
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => return finish_err(format!("Failed to read OAuth port: {e}")),
    };
    let _ = listener.set_nonblocking(true);

    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let code_verifier = match random_base64url(32) {
        Ok(v) => v,
        Err(e) => return finish_err(e),
    };
    let oauth_state = match random_base64url(18) {
        Ok(v) => v,
        Err(e) => return finish_err(e),
    };

    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());

    let auth_url = match Url::parse_with_params(
        OAUTH_AUTH_URL,
        &[
            ("client_id", client_id.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", OAUTH_SCOPES),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", oauth_state.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ],
    ) {
        Ok(u) => u.to_string(),
        Err(e) => return finish_err(format!("Invalid OAuth URL: {e}")),
    };

    if let Err(e) = open_system_browser(&auth_url) {
        return finish_err(e);
    }

    let deadline = Instant::now() + Duration::from_secs(180);
    let mut auth_code: Option<String> = None;

    while Instant::now() < deadline {
        if cancel_flag.load(Ordering::Relaxed) {
            let mut inner = state.inner.lock().unwrap();
            inner.auth_in_progress = false;
            drop(inner);
            let _ = app.emit("calendar-updated", ());
            return;
        }

        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if !target.starts_with("/callback") {
                    let _ = stream.write_all(
                        b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }

                let parsed_url = match Url::parse(&format!("http://127.0.0.1{target}")) {
                    Ok(u) => u,
                    Err(_) => {
                        let html = oauth_html_response(
                            "Sign-in failed",
                            "Invalid callback request.",
                            false,
                        );
                        let _ = stream.write_all(html.as_bytes());
                        return finish_err("Invalid OAuth callback URL.".into());
                    }
                };

                let mut code = None;
                let mut ret_state = None;
                let mut err_param = None;
                for (k, v) in parsed_url.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "state" => ret_state = Some(v.into_owned()),
                        "error" => err_param = Some(v.into_owned()),
                        _ => {}
                    }
                }

                if let Some(err) = err_param {
                    let html = oauth_html_response(
                        "Authorization declined",
                        "Return to Gemini Island to try again.",
                        false,
                    );
                    let _ = stream.write_all(html.as_bytes());
                    return finish_err(format!("Google sign-in canceled: {err}"));
                }

                if ret_state.as_deref() != Some(oauth_state.as_str()) {
                    let html = oauth_html_response(
                        "Sign-in failed",
                        "State verification mismatch. Please retry.",
                        false,
                    );
                    let _ = stream.write_all(html.as_bytes());
                    return finish_err("OAuth state mismatch. Please retry.".into());
                }

                if let Some(c) = code {
                    let html = oauth_html_response(
                        "Google Connected",
                        "Calendar & Gmail drafts ready. You can close this tab and return to Gemini Island.",
                        true,
                    );
                    let _ = stream.write_all(html.as_bytes());
                    auth_code = Some(c);
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(150));
            }
            Err(e) => {
                return finish_err(format!("Loopback listener error: {e}"));
            }
        }
    }

    let Some(code) = auth_code else {
        return finish_err("Sign-in timed out after 3 minutes.".into());
    };

    // Exchange authorization code for tokens.
    let client = match http_client() {
        Ok(c) => c,
        Err(e) => return finish_err(e),
    };
    let form_body = encode_form(&[
        ("code", &code),
        ("client_id", &client_id),
        ("client_secret", &client_secret),
        ("redirect_uri", &redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", &code_verifier),
    ]);

    let resp = match client
        .post(OAUTH_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
    {
        Ok(r) => r,
        Err(e) => return finish_err(format!("Token exchange failed: {e}")),
    };

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return finish_err(format!(
            "Token exchange error: {}",
            summarize_google_err(&text)
        ));
    }

    let token_resp: TokenResponse = match serde_json::from_str(&text) {
        Ok(t) => t,
        Err(e) => return finish_err(format!("Invalid token JSON: {e}")),
    };

    let prev_refresh = state
        .inner
        .lock()
        .unwrap()
        .creds
        .as_ref()
        .map(|c| c.refresh_token.clone())
        .unwrap_or_default();

    let creds = StoredCredentials {
        client_id: client_id.clone(),
        client_secret: client_secret.clone(),
        access_token: token_resp.access_token,
        refresh_token: token_resp
            .refresh_token
            .filter(|s| !s.is_empty())
            .unwrap_or(prev_refresh),
        expires_at_unix: now_unix() + token_resp.expires_in.unwrap_or(3600),
        scope: token_resp.scope.unwrap_or_default(),
    };

    // Abort without writing credentials if user cancelled or disconnected mid-exchange.
    {
        let mut inner = state.inner.lock().unwrap();
        if cancel_flag.load(Ordering::Relaxed) {
            inner.auth_in_progress = false;
            drop(inner);
            let _ = app.emit("calendar-updated", ());
            return;
        }
    }

    if let Err(e) = save_credentials(&creds) {
        return finish_err(e);
    }

    let week_start = {
        let mut inner = state.inner.lock().unwrap();
        if cancel_flag.load(Ordering::Relaxed) {
            delete_credentials();
            inner.auth_in_progress = false;
            drop(inner);
            let _ = app.emit("calendar-updated", ());
            return;
        }
        inner.creds = Some(creds);
        inner.saved_client_id = Some(client_id);
        inner.saved_client_secret = Some(client_secret);
        inner.auth_in_progress = false;
        inner.auth_error = None;
        inner.sync_error = None;
        inner.today_next_label = "Syncing…".into();
        inner.week_start.clone()
    };

    let _ = app.emit("calendar-updated", ());

    if let Err(err) = fetch_week_blocking(&state, &week_start) {
        state.inner.lock().unwrap().sync_error = Some(err);
    }
    let _ = app.emit("calendar-updated", ());
}

// ============================================================================
// Tauri Commands
// ============================================================================

#[tauri::command]
pub fn get_today_agenda(state: State<'_, CalendarState>) -> CalendarAgenda {
    state.inner.lock().unwrap().snapshot()
}

#[tauri::command]
pub async fn fetch_calendar_week(
    week_start: Option<String>,
    state: State<'_, CalendarState>,
) -> Result<CalendarAgenda, String> {
    let cal_state = state.inner().clone();
    let target_week = week_start
        .filter(|s| parse_date_key(s).is_some())
        .unwrap_or_else(|| week_start_sunday(&current_local_date()));

    {
        let inner = cal_state.inner.lock().unwrap();
        if inner.creds.is_none() {
            return Ok(inner.snapshot());
        }
    }

    tauri::async_runtime::spawn_blocking(move || match fetch_week_blocking(&cal_state, &target_week)
    {
        Ok(agenda) => Ok(agenda),
        Err(err) => {
            let mut inner = cal_state.inner.lock().unwrap();
            inner.week_start = target_week;
            inner.sync_error = Some(err);
            Ok(inner.snapshot())
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub fn start_google_sign_in(
    client_id: String,
    client_secret: String,
    app: AppHandle,
    state: State<'_, CalendarState>,
) -> CalendarAgenda {
    if crate::is_demo_mode() {
        return state.inner.lock().unwrap().snapshot();
    }
    let cid = client_id.trim().to_string();
    let mut csec = client_secret.trim().to_string();
    if csec.is_empty() {
        // Reuse stored secret on disk if user only kept/edited Client ID.
        if let Some(existing) = state.inner.lock().unwrap().saved_client_secret.clone() {
            csec = existing;
        }
    }

    if cid.is_empty() || csec.is_empty() {
        let mut inner = state.inner.lock().unwrap();
        inner.auth_error = Some("Enter both Client ID and Client Secret.".into());
        return inner.snapshot();
    }

    // Per-flow cancel token prevents stale listeners from waking up after a reset.
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut cur = state.auth_cancel.lock().unwrap();
        cur.store(true, Ordering::SeqCst);
        *cur = Arc::clone(&cancel_flag);
    }

    let snapshot = {
        let mut inner = state.inner.lock().unwrap();
        inner.auth_in_progress = true;
        inner.auth_error = None;
        inner.saved_client_id = Some(cid.clone());
        inner.saved_client_secret = Some(csec.clone());
        inner.snapshot()
    };

    let cal_state = state.inner().clone();
    let app_handle = app.clone();
    thread::Builder::new()
        .name("calendar-oauth".into())
        .spawn(move || run_oauth_loopback(app_handle, cal_state, cid, csec, cancel_flag))
        .ok();

    snapshot
}

#[tauri::command]
pub fn reconnect_google_for_gmail(
    app: AppHandle,
    state: State<'_, CalendarState>,
) -> Result<CalendarAgenda, String> {
    let (cid, csec) = {
        let inner = state.inner.lock().unwrap();
        let id = inner
            .creds
            .as_ref()
            .map(|c| c.client_id.clone())
            .or_else(|| inner.saved_client_id.clone())
            .unwrap_or_default();
        let sec = inner
            .creds
            .as_ref()
            .map(|c| c.client_secret.clone())
            .or_else(|| inner.saved_client_secret.clone())
            .unwrap_or_default();
        (id, sec)
    };
    if cid.trim().is_empty() || csec.trim().is_empty() {
        return Err("No saved Google OAuth client credentials found.".into());
    }
    Ok(start_google_sign_in(cid, csec, app, state))
}

#[tauri::command]
pub fn cancel_google_sign_in(state: State<'_, CalendarState>) -> CalendarAgenda {
    state.auth_cancel.lock().unwrap().store(true, Ordering::SeqCst);
    let mut inner = state.inner.lock().unwrap();
    inner.auth_in_progress = false;
    inner.snapshot()
}

#[tauri::command]
pub fn disconnect_google_calendar(state: State<'_, CalendarState>) -> CalendarAgenda {
    state.auth_cancel.lock().unwrap().store(true, Ordering::SeqCst);
    if !crate::is_demo_mode() {
        delete_credentials();
        delete_oauth_client();
    }
    let mut inner = state.inner.lock().unwrap();
    inner.creds = None;
    inner.saved_client_id = None;
    inner.saved_client_secret = None;
    inner.auth_in_progress = false;
    inner.auth_error = None;
    inner.sync_error = None;
    inner.events.clear();
    inner.tasks.clear();
    inner.today_next_label = "Calendar".into();
    inner.last_synced_at = None;
    inner.snapshot()
}

#[tauri::command]
pub async fn add_calendar_task(
    title: String,
    date: Option<String>,
    state: State<'_, CalendarState>,
) -> Result<CalendarAgenda, String> {
    let trimmed = title.trim().to_string();
    let cal_state = state.inner().clone();
    if trimmed.is_empty() {
        return Ok(cal_state.inner.lock().unwrap().snapshot());
    }

    let target_date = date
        .map(|d| d.trim().to_string())
        .filter(|d| parse_date_key(d).is_some())
        .unwrap_or_else(current_local_date);

    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        let token = match refresh_access_token_if_needed(&cal_state, &client) {
            Ok(t) => t,
            Err(err) => {
                let mut inner = cal_state.inner.lock().unwrap();
                inner.sync_error = Some(err);
                return Ok(inner.snapshot());
            }
        };

        let end_date = add_days(&target_date, 1);
        let payload = serde_json::json!({
            "summary": format!("{TASK_OPEN_PREFIX}{trimmed}"),
            "start": { "date": target_date },
            "end": { "date": end_date },
            "transparency": "transparent"
        });

        let resp = client
            .post(CALENDAR_EVENTS_URL)
            .bearer_auth(&token)
            .json(&payload)
            .send()
            .map_err(|e| format!("Failed to create task event: {e}"))?;

        if !resp.status().is_success() {
            let err_text = resp.text().unwrap_or_default();
            let mut inner = cal_state.inner.lock().unwrap();
            inner.sync_error = Some(format!(
                "Could not add task: {}",
                summarize_google_err(&err_text)
            ));
            return Ok(inner.snapshot());
        }

        let created: GoogleEvent = resp
            .json()
            .map_err(|e| format!("Invalid created event response: {e}"))?;

        let mut inner = cal_state.inner.lock().unwrap();
        inner.sync_error = None;
        if let Some(id) = created.id {
            inner.tasks.insert(
                0,
                CalendarTask {
                    id,
                    date: target_date,
                    title: trimmed,
                    time_label: "All day".into(),
                    completed: false,
                },
            );
        }
        Ok(inner.snapshot())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn toggle_calendar_task(
    id: String,
    state: State<'_, CalendarState>,
) -> Result<CalendarAgenda, String> {
    let cal_state = state.inner().clone();

    let task_snapshot = {
        let mut inner = cal_state.inner.lock().unwrap();
        let Some(task) = inner.tasks.iter_mut().find(|t| t.id == id) else {
            return Ok(inner.snapshot());
        };
        task.completed = !task.completed;
        (task.completed, task.title.clone())
    };
    let (next_completed, title) = task_snapshot;

    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        let token = match refresh_access_token_if_needed(&cal_state, &client) {
            Ok(t) => t,
            Err(err) => {
                let mut inner = cal_state.inner.lock().unwrap();
                if let Some(task) = inner.tasks.iter_mut().find(|t| t.id == id) {
                    task.completed = !next_completed;
                }
                inner.sync_error = Some(err);
                return Ok(inner.snapshot());
            }
        };

        let new_summary = if next_completed {
            format!("{TASK_DONE_PREFIX}{title}")
        } else {
            format!("{TASK_OPEN_PREFIX}{title}")
        };
        let url = format!("{CALENDAR_EVENTS_URL}/{}", percent_encode_segment(&id));
        let payload = serde_json::json!({ "summary": new_summary });

        let resp = client
            .patch(&url)
            .bearer_auth(&token)
            .json(&payload)
            .send();

        let ok = match resp {
            Ok(r) if r.status().is_success() => true,
            Ok(r) => {
                let err_text = r.text().unwrap_or_default();
                let mut inner = cal_state.inner.lock().unwrap();
                inner.sync_error = Some(format!(
                    "Could not update task: {}",
                    summarize_google_err(&err_text)
                ));
                false
            }
            Err(e) => {
                let mut inner = cal_state.inner.lock().unwrap();
                inner.sync_error = Some(format!("Network error updating task: {e}"));
                false
            }
        };

        let mut inner = cal_state.inner.lock().unwrap();
        if !ok {
            if let Some(task) = inner.tasks.iter_mut().find(|t| t.id == id) {
                task.completed = !next_completed;
            }
        } else {
            inner.sync_error = None;
        }
        Ok(inner.snapshot())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn delete_calendar_task(
    id: String,
    state: State<'_, CalendarState>,
) -> Result<CalendarAgenda, String> {
    let cal_state = state.inner().clone();
    let removed = {
        let mut inner = cal_state.inner.lock().unwrap();
        let pos = inner.tasks.iter().position(|t| t.id == id);
        pos.map(|idx| inner.tasks.remove(idx))
    };

    let Some(old_task) = removed else {
        return Ok(cal_state.inner.lock().unwrap().snapshot());
    };

    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        let token = match refresh_access_token_if_needed(&cal_state, &client) {
            Ok(t) => t,
            Err(err) => {
                let mut inner = cal_state.inner.lock().unwrap();
                inner.tasks.push(old_task);
                inner.sync_error = Some(err);
                return Ok(inner.snapshot());
            }
        };

        let url = format!("{CALENDAR_EVENTS_URL}/{}", percent_encode_segment(&id));
        match client.delete(&url).bearer_auth(&token).send() {
            Ok(r) if r.status().is_success() || r.status().as_u16() == 410 => {
                let mut inner = cal_state.inner.lock().unwrap();
                inner.sync_error = None;
                Ok(inner.snapshot())
            }
            Ok(r) => {
                let err_text = r.text().unwrap_or_default();
                let mut inner = cal_state.inner.lock().unwrap();
                inner.tasks.push(old_task);
                inner.sync_error = Some(format!(
                    "Could not delete task: {}",
                    summarize_google_err(&err_text)
                ));
                Ok(inner.snapshot())
            }
            Err(e) => {
                let mut inner = cal_state.inner.lock().unwrap();
                inner.tasks.push(old_task);
                inner.sync_error = Some(format!("Network error deleting task: {e}"));
                Ok(inner.snapshot())
            }
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let trimmed = url.trim();
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return Err("Invalid URL.".into());
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http/https links can be opened.".into());
    }
    open_system_browser(parsed.as_str())
}

/// Optional gentle background sync on startup if credentials are already saved.
pub fn kick_initial_sync(app: &AppHandle) {
    let state = app.state::<CalendarState>().inner().clone();
    let (connected, week_start) = {
        let inner = state.inner.lock().unwrap();
        (inner.creds.is_some(), inner.week_start.clone())
    };
    if !connected {
        return;
    }
    let app_handle = app.clone();
    thread::Builder::new()
        .name("calendar-initial-sync".into())
        .spawn(move || {
            if let Err(err) = fetch_week_blocking(&state, &week_start) {
                state.inner.lock().unwrap().sync_error = Some(err);
            }
            let _ = app_handle.emit("calendar-updated", ());
        })
        .ok();
}

// ============================================================================
// Lock-In Class Picker (auto-pulled from a configurable 2-week Calendar window)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockInClassItem {
    pub id: String,
    pub title: String,
    pub color: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub is_custom: bool,
}

fn lockin_classes_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("lockin_classes.json"))
}

fn load_lockin_classes_cache() -> Vec<LockInClassItem> {
    if crate::is_demo_mode() {
        return Vec::new();
    }
    let Some(path) = lockin_classes_path() else {
        return Vec::new();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<LockInClassItem>>(&raw).ok())
        .unwrap_or_default()
}

fn save_lockin_classes_cache(items: &[LockInClassItem]) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = lockin_classes_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = fs::write(path, json);
    }
}

#[tauri::command]
pub async fn fetch_lockin_classes(
    force_refresh: Option<bool>,
    start_date: Option<String>,
    state: State<'_, CalendarState>,
) -> Result<Vec<LockInClassItem>, String> {
    let force = force_refresh.unwrap_or(false);
    let cached = load_lockin_classes_cache();

    let is_connected = state.inner.lock().unwrap().creds.is_some();
    if (!force && !cached.is_empty()) || !is_connected {
        return Ok(cached);
    }

    let cal_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        let token = refresh_access_token_if_needed(&cal_state, &client)?;

        // 2-week local window starting from the user-selected semester start date
        // (or today if unset) to catch MWF, TTh, and weekly labs.
        let window_start = start_date
            .as_deref()
            .map(str::trim)
            .filter(|s| parse_date_key(s).is_some())
            .map(ToOwned::to_owned)
            .unwrap_or_else(current_local_date);
        let window_end = add_days(&window_start, 15);
        let time_min = format_rfc3339_utc(local_midnight_to_unix(&window_start));
        let time_max = format_rfc3339_utc(local_midnight_to_unix(&window_end));

        let url = Url::parse_with_params(
            CALENDAR_EVENTS_URL,
            &[
                ("timeMin", time_min.as_str()),
                ("timeMax", time_max.as_str()),
                ("singleEvents", "true"),
                ("orderBy", "startTime"),
                ("maxResults", "200"),
            ],
        )
        .map_err(|e| format!("Failed to build class query URL: {e}"))?;

        let resp = client
            .get(url)
            .bearer_auth(&token)
            .send()
            .map_err(|e| format!("Failed to reach Google Calendar: {e}"))?;

        if !resp.status().is_success() {
            let code = resp.status();
            let err_text = resp.text().unwrap_or_default();
            return Err(format!(
                "Google Calendar error ({code}): {}",
                summarize_google_err(&err_text)
            ));
        }

        let list: GoogleEventsList = resp
            .json()
            .map_err(|e| format!("Invalid Calendar response: {e}"))?;

        // Preserve user hidden flags & custom manual classes across refreshes.
        let mut hidden_keys = std::collections::HashSet::new();
        let mut custom_items = Vec::new();
        for item in &cached {
            if item.hidden {
                hidden_keys.insert(item.title.trim().to_lowercase());
            }
            if item.is_custom {
                custom_items.push(item.clone());
            }
        }

        let mut seen = std::collections::HashSet::new();
        let mut result: Vec<LockInClassItem> = Vec::new();

        for evt in list.items.unwrap_or_default() {
            if evt.status.as_deref() == Some("cancelled") {
                continue;
            }
            let raw_title = evt
                .summary
                .as_deref()
                .unwrap_or("")
                .trim();
            if raw_title.is_empty() {
                continue;
            }
            // Ignore checkable Google Calendar tasks (☐ / ✅).
            if parse_google_task_prefix(raw_title).is_some() {
                continue;
            }
            let key = raw_title.to_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let id = evt.id.unwrap_or_else(|| format!("cls-{key}"));
            let color = google_color_hex(evt.color_id.as_deref());
            let hidden = hidden_keys.contains(&key);
            result.push(LockInClassItem {
                id,
                title: raw_title.to_string(),
                color,
                hidden,
                is_custom: false,
            });
        }

        for custom in custom_items {
            let key = custom.title.trim().to_lowercase();
            if seen.insert(key) {
                result.push(custom);
            }
        }

        result.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        save_lockin_classes_cache(&result);
        Ok(result)
    })
    .await
    .map_err(|e| format!("Class fetch join error: {e}"))?
}

#[tauri::command]
pub fn save_lockin_classes(items: Vec<LockInClassItem>) -> Vec<LockInClassItem> {
    save_lockin_classes_cache(&items);
    items
}
