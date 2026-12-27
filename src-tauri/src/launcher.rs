//! Native installed Windows Gemini app launcher & focuser.
//!
//! Launches and focuses the exact installed Windows Gemini Electron app
//! (`%LOCALAPPDATA%\Google\Gemini\Gemini.exe`, AppID
//! `com.google.gemini.windows`) via `ShellExecuteW` on its Start Menu `.lnk`
//! shortcut or `shell:AppsFolder\<AppID>` with zero console flash.

use serde::Serialize;

pub const GEMINI_APP_ID: &str = "com.google.gemini.windows";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub action: String, // "focused" | "launched"
    pub target: String,
}

#[tauri::command]
pub fn launch_or_focus_gemini() -> Result<LaunchResult, String> {
    #[cfg(target_os = "windows")]
    {
        if let Some(target) = win32::focus_existing_gemini_window() {
            return Ok(LaunchResult {
                action: "focused".into(),
                target,
            });
        }
        let target = win32::launch_installed_gemini_app()?;
        return Ok(LaunchResult {
            action: "launched".into(),
            target,
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("Gemini Windows app launcher is Windows-only.".into())
    }
}

/// Checks if the currently focused window is the installed Windows Gemini app
/// (or a browser window with `"Gemini"` in its title). Returns `None` when the
/// foreground window is our own Gemini Island process so clicking the pill
/// while using Gemini keeps the active session timer running smoothly.
pub fn check_foreground_gemini() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        return win32::is_foreground_gemini();
    }
    #[cfg(not(target_os = "windows"))]
    {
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

    struct SearchState {
        own_pid: u32,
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

    fn is_installed_gemini_exe_path(path_lower: &str) -> bool {
        path_lower.contains(r"\google\gemini\") && path_lower.ends_with(r"\gemini.exe")
    }

    unsafe extern "system" fn enum_gemini_windows(hwnd: HWND, lparam: LPARAM) -> i32 {
        let state = &mut *(lparam as *mut SearchState);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        // Skip owned tool/popup windows.
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == state.own_pid {
            return 1;
        }

        // Only match the real installed Windows Gemini app executable, NEVER a browser tab.
        let Some(exe_path) = process_image_path_lower(pid) else {
            return 1;
        };
        if !is_installed_gemini_exe_path(&exe_path) {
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

        // Prefer a titled main window, otherwise keep the first visible Gemini window as fallback.
        if !title.trim().is_empty() {
            state.found_hwnd = hwnd as usize;
            state.found_title = title;
            return 0;
        }
        if state.found_hwnd == 0 {
            state.found_hwnd = hwnd as usize;
            state.found_title = "Gemini".into();
        }
        1
    }

    pub fn focus_existing_gemini_window() -> Option<String> {
        let mut search = SearchState {
            own_pid: std::process::id(),
            found_hwnd: 0,
            found_title: String::new(),
        };

        unsafe {
            EnumWindows(
                Some(enum_gemini_windows),
                &mut search as *mut SearchState as LPARAM,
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

    pub fn is_foreground_gemini() -> Option<bool> {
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
            // Clicking our own Island pill/panel should not cancel an active Gemini session timer.
            if pid == std::process::id() {
                return None;
            }

            let Some(exe_path) = process_image_path_lower(pid) else {
                return Some(false);
            };
            if is_installed_gemini_exe_path(&exe_path) {
                return Some(true);
            }

            // Also detect a browser window titled Gemini if the user opens the web version.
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
            Some(lower.contains("gemini") && !lower.contains("gemini island"))
        }
    }

    fn shell_execute(target: &str) -> Result<(), String> {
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
            Err(format!("ShellExecuteW failed with code {result} for {target}"))
        }
    }

    fn shortcut_candidates() -> Vec<PathBuf> {
        let mut list = Vec::new();
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let base = PathBuf::from(appdata);
            list.push(
                base.join(r"Microsoft\Windows\Start Menu\Programs\Gemini.lnk"),
            );
            list.push(
                base.join(
                    r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Gemini.lnk",
                ),
            );
        }
        list.push(PathBuf::from(
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Gemini.lnk",
        ));
        list
    }

    pub fn launch_installed_gemini_app() -> Result<String, String> {
        // 1. Prefer the exact installed Start Menu / Taskbar `.lnk` shortcut.
        for lnk in shortcut_candidates() {
            if lnk.is_file() {
                let s = lnk.to_string_lossy().into_owned();
                shell_execute(&s)?;
                return Ok(s);
            }
        }

        // 2. Fallback to shell:AppsFolder\<AppID>.
        let apps_folder = format!(r"shell:AppsFolder\{GEMINI_APP_ID}");
        if shell_execute(&apps_folder).is_ok() {
            return Ok(apps_folder);
        }

        // 3. Final fallback to the direct Squirrel stub executable.
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let exe = PathBuf::from(local).join(r"Google\Gemini\Gemini.exe");
            if exe.is_file() {
                let s = exe.to_string_lossy().into_owned();
                shell_execute(&s)?;
                return Ok(s);
            }
        }

        // 4. Universal fallback: open Gemini in the user's default browser.
        let web_url = "https://gemini.google.com";
        shell_execute(web_url)?;
        Ok(web_url.into())
    }
}
