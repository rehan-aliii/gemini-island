//! Zero-API native AI assistant launcher & focuser.
//!
//! Supports Gemini, ChatGPT, Claude, Perplexity, Grok, and Custom URLs:
//! - Opening blank tries the installed desktop app first when supported
//!   (Gemini, ChatGPT, Claude), otherwise opens in the user's preferred browser.
//! - Sending a prompt uses URL prefill (`?q=...` or custom `{q}`) when supported
//!   and `<= 1,800` chars; copies to Windows clipboard for Gemini (always),
//!   ChatGPT/Claude (backup), providers without prefill, and prompts `> 1,800` chars.

use serde::Serialize;
use tauri::{AppHandle, Manager};

pub const GEMINI_APP_ID: &str = "com.google.gemini.windows";
const MAX_URL_PREFILL_CHARS: usize = 1800;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub action: String, // "focused" | "launched"
    pub target: String,
    pub provider: String,
    pub display_name: String,
    pub copied_to_clipboard: bool,
    pub used_prefill: bool,
}

fn encode_query_component(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn normalize_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Custom AI URL is empty.".into());
    }
    let with_scheme = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else if trimmed.contains("://") {
        return Err("Custom AI URL must use http:// or https://.".into());
    } else {
        format!("https://{trimmed}")
    };
    let parsed = url::Url::parse(&with_scheme)
        .map_err(|_| "Custom AI URL is not a valid web address.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Custom AI URL must use http:// or https://.".into());
    }
    Ok(with_scheme)
}

fn strip_q_placeholder(raw_url: &str) -> String {
    if !raw_url.contains("{q}") {
        return raw_url.to_string();
    }
    let stripped = raw_url
        .replace("?q={q}&", "?")
        .replace("&q={q}", "")
        .replace("?q={q}", "")
        .replace("{q}", "");
    stripped
        .trim_end_matches('?')
        .trim_end_matches('&')
        .to_string()
}

fn open_web(url: &str, preferred_browser: &str) -> Result<String, String> {
    if crate::gmail::open_url_in_preferred_browser(url, preferred_browser).is_ok() {
        return Ok(url.to_string());
    }
    #[cfg(target_os = "windows")]
    {
        win32::shell_execute(url)?;
        return Ok(url.to_string());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Opening external URLs is Windows-only.".into())
    }
}

fn copy_prompt(prompt: &str) -> bool {
    crate::study::copy_text_native(prompt).is_ok()
}

#[tauri::command]
pub fn launch_or_focus_gemini(app: AppHandle) -> Result<LaunchResult, String> {
    launch_or_focus_ai(app, None)
}

#[tauri::command]
pub fn launch_or_focus_ai(
    app: AppHandle,
    prompt: Option<String>,
) -> Result<LaunchResult, String> {
    let (provider, custom_name, custom_url, preferred_browser) = {
        let state = app.state::<crate::window::WindowController>();
        let cfg = state.config.lock().unwrap();
        (
            cfg.ai_provider.clone(),
            cfg.custom_ai_name.clone(),
            cfg.custom_ai_url.clone(),
            cfg.preferred_browser.clone(),
        )
    };

    let display_name = crate::window::ai_provider_display_name(&provider, &custom_name);
    let clean_prompt = prompt
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let prompt_len = clean_prompt.as_ref().map(|p| p.chars().count()).unwrap_or(0);
    let can_prefill_len = prompt_len > 0 && prompt_len <= MAX_URL_PREFILL_CHARS;

    let mut copied_to_clipboard = false;
    let mut used_prefill = false;

    match provider.as_str() {
        "chatgpt" => {
            if let Some(ref text) = clean_prompt {
                copied_to_clipboard = copy_prompt(text);
                if can_prefill_len {
                    let url = format!(
                        "https://chatgpt.com/?q={}",
                        encode_query_component(text)
                    );
                    let target = open_web(&url, &preferred_browser)?;
                    used_prefill = true;
                    return Ok(LaunchResult {
                        action: "launched".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard,
                        used_prefill,
                    });
                }
                let target = open_web("https://chatgpt.com/", &preferred_browser)?;
                return Ok(LaunchResult {
                    action: "launched".into(),
                    target,
                    provider,
                    display_name,
                    copied_to_clipboard,
                    used_prefill: false,
                });
            }

            #[cfg(target_os = "windows")]
            {
                if let Some(target) = win32::focus_desktop_ai("chatgpt") {
                    return Ok(LaunchResult {
                        action: "focused".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard: false,
                        used_prefill: false,
                    });
                }
                if let Some(target) = win32::launch_desktop_ai("chatgpt") {
                    return Ok(LaunchResult {
                        action: "launched".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard: false,
                        used_prefill: false,
                    });
                }
            }

            let target = open_web("https://chatgpt.com/", &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider,
                display_name,
                copied_to_clipboard: false,
                used_prefill: false,
            })
        }

        "claude" => {
            if let Some(ref text) = clean_prompt {
                copied_to_clipboard = copy_prompt(text);
                if can_prefill_len {
                    let url = format!(
                        "https://claude.ai/new?q={}",
                        encode_query_component(text)
                    );
                    let target = open_web(&url, &preferred_browser)?;
                    used_prefill = true;
                    return Ok(LaunchResult {
                        action: "launched".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard,
                        used_prefill,
                    });
                }
                let target = open_web("https://claude.ai/new", &preferred_browser)?;
                return Ok(LaunchResult {
                    action: "launched".into(),
                    target,
                    provider,
                    display_name,
                    copied_to_clipboard,
                    used_prefill: false,
                });
            }

            #[cfg(target_os = "windows")]
            {
                if let Some(target) = win32::focus_desktop_ai("claude") {
                    return Ok(LaunchResult {
                        action: "focused".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard: false,
                        used_prefill: false,
                    });
                }
                if let Some(target) = win32::launch_desktop_ai("claude") {
                    return Ok(LaunchResult {
                        action: "launched".into(),
                        target,
                        provider,
                        display_name,
                        copied_to_clipboard: false,
                        used_prefill: false,
                    });
                }
            }

            let target = open_web("https://claude.ai/new", &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider,
                display_name,
                copied_to_clipboard: false,
                used_prefill: false,
            })
        }

        "perplexity" => {
            let url = if let Some(ref text) = clean_prompt {
                if can_prefill_len {
                    used_prefill = true;
                    format!(
                        "https://www.perplexity.ai/search?q={}",
                        encode_query_component(text)
                    )
                } else {
                    copied_to_clipboard = copy_prompt(text);
                    "https://www.perplexity.ai/".to_string()
                }
            } else {
                "https://www.perplexity.ai/".to_string()
            };
            let target = open_web(&url, &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider,
                display_name,
                copied_to_clipboard,
                used_prefill,
            })
        }

        "grok" => {
            let url = if let Some(ref text) = clean_prompt {
                if can_prefill_len {
                    used_prefill = true;
                    format!("https://grok.com/?q={}", encode_query_component(text))
                } else {
                    copied_to_clipboard = copy_prompt(text);
                    "https://grok.com/".to_string()
                }
            } else {
                "https://grok.com/".to_string()
            };
            let target = open_web(&url, &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider,
                display_name,
                copied_to_clipboard,
                used_prefill,
            })
        }

        "custom" => {
            let base = normalize_http_url(&custom_url)?;
            let url = if let Some(ref text) = clean_prompt {
                if base.contains("{q}") && can_prefill_len {
                    used_prefill = true;
                    base.replace("{q}", &encode_query_component(text))
                } else {
                    copied_to_clipboard = copy_prompt(text);
                    strip_q_placeholder(&base)
                }
            } else {
                strip_q_placeholder(&base)
            };
            let target = open_web(&url, &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider,
                display_name,
                copied_to_clipboard,
                used_prefill,
            })
        }

        _ => {
            // Default: Gemini — copy prompt if sending, launch local desktop app/PWA if installed,
            // otherwise open https://gemini.google.com/app in the user's preferred browser.
            if let Some(ref text) = clean_prompt {
                copied_to_clipboard = copy_prompt(text);
            }

            #[cfg(target_os = "windows")]
            {
                if let Some(target) = win32::focus_desktop_ai("gemini") {
                    return Ok(LaunchResult {
                        action: "focused".into(),
                        target,
                        provider: "gemini".into(),
                        display_name: "Gemini".into(),
                        copied_to_clipboard,
                        used_prefill: false,
                    });
                }
                if let Some(target) = win32::launch_desktop_ai("gemini") {
                    return Ok(LaunchResult {
                        action: "launched".into(),
                        target,
                        provider: "gemini".into(),
                        display_name: "Gemini".into(),
                        copied_to_clipboard,
                        used_prefill: false,
                    });
                }
            }

            let target = open_web("https://gemini.google.com/app", &preferred_browser)?;
            Ok(LaunchResult {
                action: "launched".into(),
                target,
                provider: "gemini".into(),
                display_name: "Gemini".into(),
                copied_to_clipboard,
                used_prefill: false,
            })
        }
    }
}

/// Checks if the currently focused window is the user's selected AI assistant
/// desktop app or matching browser tab. Returns `None` when focused on our own
/// Island process so clicking the pill preserves the active timer.
pub fn check_foreground_ai(provider: &str, custom_name: &str) -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        return win32::is_foreground_ai(provider, custom_name);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (provider, custom_name);
        Some(false)
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::GEMINI_APP_ID;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindow, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
        GW_OWNER, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    };

    struct SearchState<'a> {
        own_pid: u32,
        provider: &'a str,
        found_hwnd: usize,
        found_title: String,
    }

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn process_image_path_lower(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(handle);
            if ok == 0 || size == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..size as usize]).to_ascii_lowercase())
        }
    }

    fn matches_desktop_exe(provider: &str, path_lower: &str) -> bool {
        match provider {
            "gemini" => path_lower.contains(r"\google\gemini\") && path_lower.ends_with(r"\gemini.exe"),
            "chatgpt" => {
                path_lower.ends_with(r"\chatgpt.exe")
                    || (path_lower.contains("openai") && path_lower.contains("chatgpt"))
            }
            "claude" => {
                path_lower.contains("anthropic") && path_lower.ends_with(r"\claude.exe")
                    || path_lower.ends_with(r"\claude.exe")
            }
            _ => false,
        }
    }

    unsafe extern "system" fn enum_ai_windows(hwnd: HWND, lparam: LPARAM) -> i32 {
        let state = &mut *(lparam as *mut SearchState<'_>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == state.own_pid {
            return 1;
        }

        let Some(exe_path) = process_image_path_lower(pid) else {
            return 1;
        };
        if !matches_desktop_exe(state.provider, &exe_path) {
            return 1;
        }

        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        if title.to_ascii_lowercase().contains("gemini island") {
            return 1;
        }

        if !title.trim().is_empty() {
            state.found_hwnd = hwnd as usize;
            state.found_title = title;
            return 0;
        }
        if state.found_hwnd == 0 {
            state.found_hwnd = hwnd as usize;
            state.found_title = match state.provider {
                "chatgpt" => "ChatGPT",
                "claude" => "Claude",
                _ => "Gemini",
            }
            .into();
        }
        1
    }

    pub fn focus_desktop_ai(provider: &str) -> Option<String> {
        let mut search = SearchState {
            own_pid: std::process::id(),
            provider,
            found_hwnd: 0,
            found_title: String::new(),
        };

        unsafe {
            EnumWindows(
                Some(enum_ai_windows),
                &mut search as *mut SearchState<'_> as LPARAM,
            );
            if search.found_hwnd == 0 {
                return None;
            }
            let hwnd = search.found_hwnd as HWND;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            Some(search.found_title)
        }
    }

    pub fn is_foreground_ai(provider: &str, custom_name: &str) -> Option<bool> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return Some(false);
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            if pid == 0 {
                return Some(false);
            }
            if pid == std::process::id() {
                return None;
            }

            let Some(exe_path) = process_image_path_lower(pid) else {
                return Some(false);
            };
            if matches_desktop_exe(provider, &exe_path) {
                return Some(true);
            }

            let exe_name = Path::new(&exe_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let is_browser = matches!(
                exe_name.as_str(),
                "chrome.exe"
                    | "brave.exe"
                    | "msedge.exe"
                    | "firefox.exe"
                    | "opera.exe"
                    | "vivaldi.exe"
                    | "arc.exe"
                    | "zen.exe"
            );
            if !is_browser {
                return Some(false);
            }

            let mut title_buf = [0u16; 256];
            let title_len = GetWindowTextW(fg, title_buf.as_mut_ptr(), title_buf.len() as i32);
            if title_len <= 0 {
                return Some(false);
            }
            let lower = String::from_utf16_lossy(&title_buf[..title_len as usize]).to_ascii_lowercase();
            if lower.contains("gemini island") {
                return Some(false);
            }
            let matched = match provider {
                "chatgpt" => lower.contains("chatgpt"),
                "claude" => lower.contains("claude"),
                "perplexity" => lower.contains("perplexity"),
                "grok" => lower.contains("grok"),
                "custom" => {
                    let needle = custom_name.trim().to_ascii_lowercase();
                    !needle.is_empty() && lower.contains(&needle)
                }
                _ => lower.contains("gemini"),
            };
            Some(matched)
        }
    }

    pub fn shell_execute(target: &str) -> Result<(), String> {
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

        if result > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed with code {result} for {target}"))
        }
    }

    fn shortcut_candidates(names: &[&str]) -> Vec<PathBuf> {
        let mut list = Vec::new();
        for name in names {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                let base = PathBuf::from(appdata);
                list.push(base.join(format!(r"Microsoft\Windows\Start Menu\Programs\{name}")));
                list.push(base.join(format!(
                    r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\{name}"
                )));
            }
            list.push(PathBuf::from(format!(
                r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\{name}"
            )));
        }
        list
    }

    pub fn launch_desktop_ai(provider: &str) -> Option<String> {
        match provider {
            "gemini" => {
                for lnk in shortcut_candidates(&["Gemini.lnk"]) {
                    if lnk.is_file() {
                        let s = lnk.to_string_lossy().into_owned();
                        if shell_execute(&s).is_ok() {
                            return Some(s);
                        }
                    }
                }
                let apps_folder = format!(r"shell:AppsFolder\{GEMINI_APP_ID}");
                if shell_execute(&apps_folder).is_ok() {
                    return Some(apps_folder);
                }
                if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                    let exe = PathBuf::from(local).join(r"Google\Gemini\Gemini.exe");
                    if exe.is_file() {
                        let s = exe.to_string_lossy().into_owned();
                        if shell_execute(&s).is_ok() {
                            return Some(s);
                        }
                    }
                }
                None
            }
            "chatgpt" => {
                for lnk in shortcut_candidates(&["ChatGPT.lnk"]) {
                    if lnk.is_file() {
                        let s = lnk.to_string_lossy().into_owned();
                        if shell_execute(&s).is_ok() {
                            return Some(s);
                        }
                    }
                }
                if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                    let base = PathBuf::from(local);
                    for rel in [r"Programs\ChatGPT\ChatGPT.exe", r"ChatGPT\ChatGPT.exe"] {
                        let exe = base.join(rel);
                        if exe.is_file() {
                            let s = exe.to_string_lossy().into_owned();
                            if shell_execute(&s).is_ok() {
                                return Some(s);
                            }
                        }
                    }
                }
                None
            }
            "claude" => {
                for lnk in shortcut_candidates(&["Claude.lnk"]) {
                    if lnk.is_file() {
                        let s = lnk.to_string_lossy().into_owned();
                        if shell_execute(&s).is_ok() {
                            return Some(s);
                        }
                    }
                }
                if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                    let base = PathBuf::from(local);
                    for rel in [
                        r"AnthropicClaude\claude.exe",
                        r"Programs\Claude\Claude.exe",
                        r"Claude\Claude.exe",
                    ] {
                        let exe = base.join(rel);
                        if exe.is_file() {
                            let s = exe.to_string_lossy().into_owned();
                            if shell_execute(&s).is_ok() {
                                return Some(s);
                            }
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }
}
