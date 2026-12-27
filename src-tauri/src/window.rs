//! Native Windows 11 window anchoring, click-through hit-testing,
//! fullscreen auto-hide detection, in-memory GDI frosted backdrop capture,
//! Alt+Tab suppression (`WS_EX_TOOLWINDOW`), and persisted config (offsets + theme).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

// Logical geometry shared with the React layout (keep in sync with src/types.ts).
pub const IDLE_PILL_WIDTH: f64 = 118.0;
pub const ACTIVE_PILL_WIDTH: f64 = 248.0;
pub const MEDIA_PILL_WIDTH: f64 = 340.0;
pub const PILL_HEIGHT: f64 = 40.0;
pub const PILL_BACKDROP_STRIP_WIDTH: f64 = 420.0;
pub const PILL_BACKDROP_STRIP_HEIGHT: f64 = 44.0;
pub const PANEL_WIDTH: f64 = 540.0;
pub const PANEL_HEIGHT: f64 = 275.0;
pub const CALENDAR_PANEL_WIDTH: f64 = 560.0;
pub const CALENDAR_PANEL_HEIGHT: f64 = 345.0;

// Outer transparent margin inside the 596x373 native window for soft shadow & spring overshoot.
// Keeping PAD_BOTTOM = 4 keeps the native window bottom flush with the monitor at margin_bottom = 4.
pub const PAD_LEFT: f64 = 12.0;
pub const PAD_BOTTOM: f64 = 4.0;
pub const PAD_RIGHT: f64 = 24.0;
pub const PAD_TOP: f64 = 24.0;

pub const WINDOW_WIDTH: f64 = PAD_LEFT + CALENDAR_PANEL_WIDTH + PAD_RIGHT; // 596
pub const WINDOW_HEIGHT: f64 = PAD_BOTTOM + CALENDAR_PANEL_HEIGHT + PAD_TOP; // 373

pub const MODE_IDLE: u8 = 0;
pub const MODE_ACTIVE_PILL: u8 = 1;
pub const MODE_EXPANDED: u8 = 2;
pub const MODE_EXPANDED_CALENDAR: u8 = 3;
pub const MODE_MEDIA_PILL: u8 = 4;

#[derive(Debug, Clone, Copy, Default)]
pub struct VolumePopoverRect {
    pub open: bool,
    /// Horizontal offset from the pill's left edge (logical px).
    pub x_offset: f64,
    /// Logical width of the vertical volume capsule.
    pub width: f64,
    /// Logical height extending upward above the pill (including hover bridge).
    pub height: f64,
}

pub const DEFAULT_MARGIN_LEFT: i32 = 12;
pub const DEFAULT_MARGIN_BOTTOM: i32 = 4;

fn default_margin_left() -> i32 {
    DEFAULT_MARGIN_LEFT
}

fn default_margin_bottom() -> i32 {
    DEFAULT_MARGIN_BOTTOM
}

fn default_theme() -> String {
    "glass".to_string()
}

fn default_position_preset() -> String {
    "bottom-left".to_string()
}

fn default_preferred_browser() -> String {
    "default".to_string()
}

fn default_show_antigravity_tab() -> bool {
    true
}

fn normalize_theme(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("obsidian") {
        "obsidian".to_string()
    } else {
        "glass".to_string()
    }
}

pub fn normalize_position_preset(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("bottom-right") {
        "bottom-right".to_string()
    } else {
        "bottom-left".to_string()
    }
}

pub fn normalize_browser_pref(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "brave" => "brave".to_string(),
        "chrome" => "chrome".to_string(),
        "edge" | "msedge" => "edge".to_string(),
        "firefox" => "firefox".to_string(),
        _ => "default".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowOffsets {
    #[serde(default = "default_margin_left")]
    pub margin_left: i32,
    #[serde(default = "default_margin_bottom")]
    pub margin_bottom: i32,
    #[serde(default = "default_position_preset")]
    pub position_preset: String,
}

impl Default for WindowOffsets {
    fn default() -> Self {
        Self {
            margin_left: DEFAULT_MARGIN_LEFT,
            margin_bottom: DEFAULT_MARGIN_BOTTOM,
            position_preset: default_position_preset(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub taskbar_height_px: i32,
    pub dpi_scale: f64,
    pub work_area_width: i32,
    pub work_area_height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    pub preferred_browser: String,
    pub show_antigravity_tab: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_margin_left")]
    pub margin_left: i32,
    #[serde(default = "default_margin_bottom")]
    pub margin_bottom: i32,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_position_preset")]
    pub position_preset: String,
    #[serde(default = "default_preferred_browser")]
    pub preferred_browser: String,
    #[serde(default = "default_show_antigravity_tab")]
    pub show_antigravity_tab: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            margin_left: DEFAULT_MARGIN_LEFT,
            margin_bottom: DEFAULT_MARGIN_BOTTOM,
            theme: default_theme(),
            position_preset: default_position_preset(),
            preferred_browser: default_preferred_browser(),
            show_antigravity_tab: default_show_antigravity_tab(),
        }
    }
}

impl AppConfig {
    fn offsets(&self) -> WindowOffsets {
        WindowOffsets {
            margin_left: self.margin_left,
            margin_bottom: self.margin_bottom,
            position_preset: self.position_preset.clone(),
        }
    }

    fn preferences(&self) -> AppPreferences {
        AppPreferences {
            preferred_browser: self.preferred_browser.clone(),
            show_antigravity_tab: self.show_antigravity_tab,
        }
    }
}

pub struct WindowController {
    pub expanded: Arc<AtomicBool>,
    pub drag_active: Arc<AtomicBool>,
    pub pill_mode: Arc<AtomicU8>,
    pub user_hidden: Arc<AtomicBool>,
    pub fullscreen_hidden: Arc<AtomicBool>,
    pub ready: Arc<AtomicBool>,
    pub hwnd_raw: Arc<AtomicUsize>,
    pub volume_popover: Arc<Mutex<VolumePopoverRect>>,
    pub config: Mutex<AppConfig>,
    pub monitor_started: AtomicBool,
    pub low_memory_mode: AtomicBool,
}

impl Default for WindowController {
    fn default() -> Self {
        Self {
            expanded: Arc::new(AtomicBool::new(false)),
            drag_active: Arc::new(AtomicBool::new(false)),
            pill_mode: Arc::new(AtomicU8::new(MODE_IDLE)),
            user_hidden: Arc::new(AtomicBool::new(false)),
            fullscreen_hidden: Arc::new(AtomicBool::new(false)),
            ready: Arc::new(AtomicBool::new(false)),
            hwnd_raw: Arc::new(AtomicUsize::new(0)),
            volume_popover: Arc::new(Mutex::new(VolumePopoverRect::default())),
            config: Mutex::new(load_config()),
            monitor_started: AtomicBool::new(false),
            low_memory_mode: AtomicBool::new(false),
        }
    }
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("config.json"))
}

fn load_config() -> AppConfig {
    if crate::is_demo_mode() {
        return AppConfig::default();
    }
    let Some(path) = config_path() else {
        return AppConfig::default();
    };
    let loaded = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppConfig>(&raw).ok())
        .map(|mut cfg| {
            // Reset legacy 10px default margins to the flush 48px-taskbar defaults (12 left / 4 bottom).
            if cfg.margin_left == 10 && cfg.margin_bottom == 10 {
                cfg.margin_left = DEFAULT_MARGIN_LEFT;
                cfg.margin_bottom = DEFAULT_MARGIN_BOTTOM;
            } else if cfg.margin_bottom == 10 {
                cfg.margin_bottom = DEFAULT_MARGIN_BOTTOM;
            }
            AppConfig {
                margin_left: cfg.margin_left.clamp(0, 400),
                margin_bottom: cfg.margin_bottom.clamp(0, 300),
                theme: normalize_theme(&cfg.theme),
                position_preset: normalize_position_preset(&cfg.position_preset),
                preferred_browser: normalize_browser_pref(&cfg.preferred_browser),
                show_antigravity_tab: cfg.show_antigravity_tab,
            }
        });

    match loaded {
        Some(cfg) => cfg,
        None => AppConfig::default(),
    }
}

fn save_config(cfg: &AppConfig) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
        SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HALFTONE, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
    };
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows_sys::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        QUERY_USER_NOTIFICATION_STATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetMessageW, GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible,
        SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, SystemParametersInfoW,
        TranslateMessage, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_CAPTUREEND,
        EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HWND_TOPMOST, MSG,
        OBJID_WINDOW, SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, WDA_EXCLUDEFROMCAPTURE, WINEVENT_OUTOFCONTEXT,
        WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        WS_THICKFRAME,
    };

    static HOOK_HWND: AtomicUsize = AtomicUsize::new(0);
    static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
    static FG_TX: std::sync::OnceLock<mpsc::SyncSender<()>> = std::sync::OnceLock::new();

    pub fn set_foreground_notifier(tx: mpsc::SyncSender<()>) {
        let _ = FG_TX.set(tx);
    }

    pub fn set_hook_target(hwnd_raw: usize, active: bool) {
        HOOK_HWND.store(hwnd_raw, Ordering::Relaxed);
        HOOK_ACTIVE.store(active, Ordering::Relaxed);
    }

    pub fn set_hook_active(active: bool) {
        HOOK_ACTIVE.store(active, Ordering::Relaxed);
    }

    fn wide_str(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn window_hwnd(window: &WebviewWindow) -> Option<HWND> {
        window.hwnd().ok().map(|h| h.0 as HWND)
    }

    /// Exact live physical DPI scale factor for `hwnd` (works reliably at 1.0x, 1.5x, 2.0x, etc.).
    fn window_scale_factor(window: &WebviewWindow, hwnd: HWND) -> f64 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi > 0 {
            dpi as f64 / 96.0
        } else {
            window.scale_factor().unwrap_or(1.0)
        }
    }

    pub fn exclude_from_capture_sync(hwnd: HWND) {
        if crate::demo_allow_capture() {
            return;
        }
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
    }

    pub fn reassert_topmost(hwnd: HWND) {
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    /// Returns true if `Shell_TrayWnd` (Windows taskbar / Windhawk dock host) sits above `hwnd`
    /// in the Win32 Z-order chain.
    pub fn is_behind_taskbar(hwnd: HWND) -> bool {
        let tray_class = wide_str("Shell_TrayWnd");
        unsafe {
            let tray = FindWindowW(tray_class.as_ptr(), std::ptr::null());
            if tray.is_null() || tray == hwnd {
                return false;
            }
            let mut cur = GetWindow(hwnd, GW_HWNDPREV);
            let mut steps = 0;
            while !cur.is_null() && steps < 512 {
                if cur == tray {
                    return true;
                }
                cur = GetWindow(cur, GW_HWNDPREV);
                steps += 1;
            }
            false
        }
    }

    fn is_shell_or_start_class(class: &str) -> bool {
        matches!(
            class,
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "StartMenuSizingFrame"
                | "TopLevelWindowForOverflowXamlIsland"
                | "NotifyIconOverflowWindow"
                | "MultitaskingViewFrame"
                | "Progman"
                | "WorkerW"
        )
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        // Lightweight foreground / browser-tab title notification for Gemini detection.
        if event == EVENT_SYSTEM_FOREGROUND
            || (event == EVENT_OBJECT_NAMECHANGE
                && id_object == OBJID_WINDOW
                && !hwnd.is_null()
                && hwnd == GetForegroundWindow())
        {
            if let Some(tx) = FG_TX.get() {
                let _ = tx.try_send(());
            }
        }

        if event == EVENT_OBJECT_NAMECHANGE {
            return;
        }

        if !HOOK_ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        let our_raw = HOOK_HWND.load(Ordering::Relaxed);
        if our_raw == 0 {
            return;
        }
        let our_hwnd = our_raw as HWND;
        if hwnd == our_hwnd {
            return;
        }

        let class = if !hwnd.is_null() {
            window_class_name(hwnd)
        } else {
            String::new()
        };

        if is_shell_or_start_class(&class) || is_behind_taskbar(our_hwnd) {
            reassert_topmost(our_hwnd);
        }
    }

    /// Starts a lightweight dedicated message-pump thread watching `EVENT_SYSTEM_FOREGROUND`,
    /// `EVENT_SYSTEM_CAPTUREEND`, and foreground `EVENT_OBJECT_NAMECHANGE` so the pill stays
    /// above `Shell_TrayWnd` AND detects Gemini browser/app focus & tab switches with zero polling.
    pub fn start_zorder_event_hook() {
        thread::Builder::new()
            .name("island-zorder-hook".into())
            .spawn(|| unsafe {
                let hook_fg = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    std::ptr::null_mut(),
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_cap = SetWinEventHook(
                    EVENT_SYSTEM_CAPTUREEND,
                    EVENT_SYSTEM_CAPTUREEND,
                    std::ptr::null_mut(),
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_title = SetWinEventHook(
                    EVENT_OBJECT_NAMECHANGE,
                    EVENT_OBJECT_NAMECHANGE,
                    std::ptr::null_mut(),
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );

                let _keep_alive = (hook_fg, hook_cap, hook_title);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .ok();
    }

    pub fn apply_tool_window_style_sync(hwnd: HWND) {
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let next_ex = (ex_style | WS_EX_TOOLWINDOW as i32) & !(WS_EX_APPWINDOW as i32);
            if next_ex != ex_style {
                SetWindowLongW(hwnd, GWL_EXSTYLE, next_ex);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// Runs `SetWindowLongW` on the main UI thread so `tao` style caching and Win32
    /// `WS_EX_TOOLWINDOW` (never shown in Alt+Tab) stick reliably.
    pub fn apply_tool_window_style(window: &WebviewWindow) {
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Some(hwnd) = window_hwnd(&win) {
                apply_tool_window_style_sync(hwnd);
                exclude_from_capture_sync(hwnd);
            }
        });
    }

    pub fn show_as_tool_window(window: &WebviewWindow, offsets: WindowOffsets, focus: bool) {
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Some(hwnd) = window_hwnd(&win) {
                exclude_from_capture_sync(hwnd);
                apply_tool_window_style_sync(hwnd);
                anchor_bottom_left(&win, offsets, true);
            }
            let _ = win.show();
            if let Some(hwnd) = window_hwnd(&win) {
                // Re-assert immediately after show so tao cannot drop WS_EX_TOOLWINDOW.
                apply_tool_window_style_sync(hwnd);
                exclude_from_capture_sync(hwnd);
            }
            if focus {
                let _ = win.set_focus();
            }
        });
    }

    pub fn ensure_tool_window_style(window: &WebviewWindow) {
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        let has_tool = (ex_style & WS_EX_TOOLWINDOW as i32) != 0;
        let has_app = (ex_style & WS_EX_APPWINDOW as i32) != 0;
        if !has_tool || has_app {
            apply_tool_window_style(window);
        }
    }

    fn primary_monitor_metrics() -> Option<(isize, RECT, RECT)> {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            if hmon.is_null() {
                return None;
            }
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut info) == 0 {
                return None;
            }
            // Query live system work area (respects stock Windows 11 taskbar and Windhawk docks).
            let mut spi_work: RECT = std::mem::zeroed();
            let work = if SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut spi_work as *mut RECT as *mut _,
                0,
            ) != 0
            {
                spi_work
            } else {
                info.rcWork
            };
            Some((hmon as isize, info.rcMonitor, work))
        }
    }

    fn primary_monitor_rect() -> Option<(isize, RECT)> {
        primary_monitor_metrics().map(|(h, mon, _)| (h, mon))
    }

    pub fn display_info(window: &WebviewWindow) -> DisplayInfo {
        let dpi_scale = window_hwnd(window)
            .map(|h| window_scale_factor(window, h))
            .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0));
        if let Some((_, mon, work)) = primary_monitor_metrics() {
            let taskbar_phys = (mon.bottom - work.bottom).max(0);
            let taskbar_logical = (taskbar_phys as f64 / dpi_scale).round() as i32;
            DisplayInfo {
                taskbar_height_px: taskbar_logical,
                dpi_scale,
                work_area_width: ((work.right - work.left) as f64 / dpi_scale).round() as i32,
                work_area_height: ((work.bottom - work.top) as f64 / dpi_scale).round() as i32,
            }
        } else {
            DisplayInfo {
                taskbar_height_px: 48,
                dpi_scale,
                work_area_width: 1920,
                work_area_height: 1032,
            }
        }
    }

    pub fn anchor_bottom_left(
        window: &WebviewWindow,
        offsets: WindowOffsets,
        reassert_topmost: bool,
    ) {
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        let Some((_, mon, work)) = primary_monitor_metrics() else {
            return;
        };
        let scale = window_scale_factor(window, hwnd);
        let win_w = (WINDOW_WIDTH * scale).round() as i32;
        let win_h = (WINDOW_HEIGHT * scale).round() as i32;

        // Detect live taskbar height via SPI_GETWORKAREA.
        // Center the 40px pill vertically inside the detected taskbar strip when using default
        // bottom margin, or honor the user's explicit pixel offset cleanly across all DPI scales.
        let taskbar_logical = ((mon.bottom - work.bottom).max(0) as f64 / scale).round() as i32;
        let effective_bottom_margin = if offsets.margin_bottom == DEFAULT_MARGIN_BOTTOM
            && taskbar_logical > PILL_HEIGHT as i32
            && (taskbar_logical - 48).abs() > 2
        {
            ((taskbar_logical - PILL_HEIGHT as i32) / 2).max(0)
        } else {
            offsets.margin_bottom
        };

        let is_right = offsets.position_preset.eq_ignore_ascii_case("bottom-right");
        let x = if is_right {
            mon.right - ((offsets.margin_left as f64 - PAD_RIGHT) * scale).round() as i32 - win_w
        } else {
            mon.left + ((offsets.margin_left as f64 - PAD_LEFT) * scale).round() as i32
        };
        let y = mon.bottom
            - ((effective_bottom_margin as f64 - PAD_BOTTOM) * scale).round() as i32
            - win_h;

        unsafe {
            let (insert_after, flags) = if reassert_topmost {
                (HWND_TOPMOST, SWP_NOACTIVATE)
            } else {
                (std::ptr::null_mut(), SWP_NOACTIVATE | SWP_NOZORDER)
            };
            SetWindowPos(hwnd, insert_after, x, y, win_w, win_h, flags);
        }
    }

    /// Returns `(in_active, in_window)` using strictly physical screen pixels for both
    /// `GetCursorPos` and `GetWindowRect` + live `GetDpiForWindow` scaling (fixes 2.0x DPI).
    /// Matches whichever state is active:
    /// - `MODE_IDLE`: 118 × 40
    /// - `MODE_ACTIVE_PILL`: 248 × 40
    /// - `MODE_MEDIA_PILL`: 340 × 40
    /// - `MODE_EXPANDED`: 540 × 275
    /// - `MODE_EXPANDED_CALENDAR`: 560 × 345
    /// While `GetAsyncKeyState(VK_LBUTTON) < 0` (possible file drag), widens the collapsed
    /// pill hit-test padding to `+14px` so `WS_EX_TRANSPARENT` clears before the cursor
    /// hits the pill edge and OLE Drag-and-Drop fires `enter` on the first try.
    /// While `drag_active` is true, covers the full expanded `540×275` card + bottom-left
    /// pill strip with generous padding so dropping anywhere inside succeeds reliably.
    pub fn hit_test_cursor(
        window: &WebviewWindow,
        mode: u8,
        vol_popover: VolumePopoverRect,
        drag_active: bool,
        is_right: bool,
    ) -> (bool, bool) {
        let Some(hwnd) = window_hwnd(window) else {
            return (false, false);
        };
        let scale = window_scale_factor(window, hwnd);
        unsafe {
            let mut cursor: POINT = std::mem::zeroed();
            if GetCursorPos(&mut cursor) == 0 {
                return (false, false);
            }
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return (false, false);
            }

            let lbutton_down = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
            let near_margin_px = if lbutton_down || drag_active { 24.0 } else { 12.0 };
            let near_margin = ((near_margin_px * scale).round() as i32).max(12);
            let in_window = cursor.x >= rect.left - near_margin
                && cursor.x <= rect.right + near_margin
                && cursor.y >= rect.top - near_margin
                && cursor.y <= rect.bottom + near_margin;

            if !in_window {
                return (false, false);
            }

            if drag_active {
                let d_pad_x = 14.0;
                let d_pad_top = 14.0;
                let d_pad_bot = 14.0;
                let (left, right) = if is_right {
                    (
                        (rect.right - ((PAD_RIGHT + PANEL_WIDTH + d_pad_x) * scale).round() as i32)
                            .max(rect.left),
                        (rect.right - ((PAD_RIGHT - d_pad_x) * scale).round() as i32)
                            .min(rect.right),
                    )
                } else {
                    (
                        (rect.left + ((PAD_LEFT - d_pad_x) * scale).round() as i32).max(rect.left),
                        (rect.left + ((PAD_LEFT + PANEL_WIDTH + d_pad_x) * scale).round() as i32)
                            .min(rect.right),
                    )
                };
                let bottom = (rect.bottom - ((PAD_BOTTOM - d_pad_bot) * scale).round() as i32)
                    .min(rect.bottom);
                let top = (rect.bottom - ((PAD_BOTTOM + PANEL_HEIGHT + d_pad_top) * scale).round() as i32)
                    .max(rect.top);
                let in_drop =
                    cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom;
                return (in_drop, true);
            }

            let collapsed_pad = if lbutton_down { 14.0 } else { 6.0 };
            let (active_w, active_h, pad_x, pad_top, pad_bot) = match mode {
                MODE_EXPANDED_CALENDAR => (CALENDAR_PANEL_WIDTH, CALENDAR_PANEL_HEIGHT, 6.0, 6.0, 4.0),
                MODE_EXPANDED => (PANEL_WIDTH, PANEL_HEIGHT, 6.0, 6.0, 4.0),
                MODE_MEDIA_PILL => (MEDIA_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                MODE_ACTIVE_PILL => (ACTIVE_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                _ => (IDLE_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
            };

            let (left, right) = if is_right {
                (
                    rect.right - ((PAD_RIGHT + active_w + pad_x) * scale).round() as i32,
                    rect.right - ((PAD_RIGHT - pad_x) * scale).round() as i32,
                )
            } else {
                (
                    rect.left + ((PAD_LEFT - pad_x) * scale).round() as i32,
                    rect.left + ((PAD_LEFT + active_w + pad_x) * scale).round() as i32,
                )
            };
            let bottom = rect.bottom - ((PAD_BOTTOM - pad_bot) * scale).round() as i32;
            let top = rect.bottom - ((PAD_BOTTOM + active_h + pad_top) * scale).round() as i32;

            let in_pill =
                cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom;

            let in_popover = if vol_popover.open {
                let p_pad = 10.0;
                let (p_left, p_right) = if is_right {
                    let pill_left = rect.right - ((PAD_RIGHT + MEDIA_PILL_WIDTH) * scale).round() as i32;
                    (
                        pill_left + ((vol_popover.x_offset - p_pad) * scale).round() as i32,
                        pill_left + ((vol_popover.x_offset + vol_popover.width + p_pad) * scale).round() as i32,
                    )
                } else {
                    (
                        rect.left + ((PAD_LEFT + vol_popover.x_offset - p_pad) * scale).round() as i32,
                        rect.left
                            + ((PAD_LEFT + vol_popover.x_offset + vol_popover.width + p_pad) * scale).round() as i32,
                    )
                };
                // Bridge down into the pill top edge so moving straight up never loses hit-testing.
                let p_bottom = rect.bottom - ((PAD_BOTTOM + PILL_HEIGHT - 10.0) * scale).round() as i32;
                let p_top = rect.bottom
                    - ((PAD_BOTTOM + PILL_HEIGHT + vol_popover.height + p_pad) * scale).round() as i32;
                cursor.x >= p_left && cursor.x <= p_right && cursor.y >= p_top && cursor.y <= p_bottom
            } else {
                false
            };

            (in_pill || in_popover, true)
        }
    }

    /// Reads the live Win32 `WS_EX_TRANSPARENT` bit instead of trusting a cached bool so focus
    /// changes, sleep/wake, or fullscreen hide/restore can never lock the pill click-through.
    pub fn sync_click_through(window: &WebviewWindow, in_active: bool) {
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let is_transparent = (ex_style & WS_EX_TRANSPARENT as i32) != 0;

            if in_active && is_transparent {
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style & !(WS_EX_TRANSPARENT as i32));
                let _ = window.set_ignore_cursor_events(false);
            } else if !in_active && !is_transparent {
                let _ = window.set_ignore_cursor_events(true);
            }
        }
    }

    fn base64_encode(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
        let mut chunks = input.chunks_exact(3);
        for chunk in &mut chunks {
            let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
            out.push(TABLE[(n & 0x3F) as usize] as char);
        }
        let rem = chunks.remainder();
        if rem.len() == 1 {
            let n = (rem[0] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push('=');
            out.push('=');
        } else if rem.len() == 2 {
            let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
            out.push('=');
        }
        out
    }

    /// Captures an arbitrary physical screen rectangle using GDI `BitBlt`, downscales 6x-8x
    /// in memory with `HALFTONE`, and encodes a compact JPEG data URL (zero disk writes).
    /// Because `WDA_EXCLUDEFROMCAPTURE` is enabled on the HWND, the island itself never appears.
    fn capture_rect_as_jpeg_data_url(
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        max_dst_edge: f64,
        min_dst_w: i32,
        min_dst_h: i32,
    ) -> Option<String> {
        if src_w <= 0 || src_h <= 0 {
            return None;
        }
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return None;
            }

            let full_dc = CreateCompatibleDC(screen_dc);
            if full_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let full_bmp = CreateCompatibleBitmap(screen_dc, src_w, src_h);
            if full_bmp.is_null() {
                DeleteDC(full_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let old_full = SelectObject(full_dc, full_bmp);
            let blt_ok = BitBlt(full_dc, 0, 0, src_w, src_h, screen_dc, src_x, src_y, SRCCOPY);

            let mut result = None;
            if blt_ok != 0 {
                // Downscale 6x-8x in memory for silky frosted blur and minimal RAM usage.
                let max_src = src_w.max(src_h) as f64;
                let scale_down = (max_src / max_dst_edge).max(6.0);
                let dst_w = ((src_w as f64 / scale_down).round() as i32)
                    .clamp(min_dst_w, max_dst_edge as i32);
                let dst_h = ((src_h as f64 / scale_down).round() as i32)
                    .clamp(min_dst_h, max_dst_edge as i32);

                let small_dc = CreateCompatibleDC(screen_dc);
                let small_bmp = CreateCompatibleBitmap(screen_dc, dst_w, dst_h);

                if !small_dc.is_null() && !small_bmp.is_null() {
                    let old_small = SelectObject(small_dc, small_bmp);
                    SetStretchBltMode(small_dc, HALFTONE);
                    let stretch_ok = StretchBlt(
                        small_dc,
                        0,
                        0,
                        dst_w,
                        dst_h,
                        full_dc,
                        0,
                        0,
                        src_w,
                        src_h,
                        SRCCOPY,
                    );

                    if stretch_ok != 0 {
                        let row_stride = ((dst_w * 3 + 3) / 4) * 4;
                        let image_size = (row_stride * dst_h) as usize;
                        let mut pixels = vec![0u8; image_size];

                        let mut bmi: BITMAPINFO = std::mem::zeroed();
                        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = dst_w;
                        bmi.bmiHeader.biHeight = -dst_h; // top-down DIB
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 24;
                        bmi.bmiHeader.biCompression = BI_RGB;
                        bmi.bmiHeader.biSizeImage = image_size as u32;

                        let lines = GetDIBits(
                            small_dc,
                            small_bmp,
                            0,
                            dst_h as u32,
                            pixels.as_mut_ptr() as *mut _,
                            &mut bmi,
                            DIB_RGB_COLORS,
                        );

                        if lines > 0 {
                            let w = dst_w as usize;
                            let h = dst_h as usize;
                            let stride = row_stride as usize;
                            let mut rgb = Vec::with_capacity(w * h * 3);
                            for y in 0..h {
                                let row = &pixels[y * stride..y * stride + w * 3];
                                for px in row.chunks_exact(3) {
                                    rgb.push(px[2]); // R
                                    rgb.push(px[1]); // G
                                    rgb.push(px[0]); // B
                                }
                            }

                            let mut jpg = Vec::with_capacity(4096);
                            let mut enc =
                                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 75);
                            if enc
                                .encode(
                                    &rgb,
                                    dst_w as u32,
                                    dst_h as u32,
                                    image::ExtendedColorType::Rgb8,
                                )
                                .is_ok()
                            {
                                result =
                                    Some(format!("data:image/jpeg;base64,{}", base64_encode(&jpg)));
                            }
                        }
                    }

                    SelectObject(small_dc, old_small);
                }

                if !small_bmp.is_null() {
                    DeleteObject(small_bmp);
                }
                if !small_dc.is_null() {
                    DeleteDC(small_dc);
                }
            }

            SelectObject(full_dc, old_full);
            DeleteObject(full_bmp);
            DeleteDC(full_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            result
        }
    }

    /// Captures the exact physical screen rectangle behind the native island window using GDI
    /// `BitBlt`, then downscales smoothly in memory to a compact JPEG data URL.
    pub fn capture_window_backdrop(window: &WebviewWindow) -> Option<String> {
        let hwnd = window_hwnd(window)?;
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return None;
            }
            capture_rect_as_jpeg_data_url(
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                160.0,
                48,
                32,
            )
        }
    }

    /// Captures ONLY the horizontal collapsed-pill strip (420x44 logical px) anchored to the
    /// pill's corner (bottom-left or bottom-right). Downscaled 6x-8x to a ~1-2 KB JPEG so it
    /// can stay permanently cached for blink-free idle <-> active <-> media width morphing.
    pub fn capture_pill_strip_backdrop(window: &WebviewWindow, is_right: bool) -> Option<String> {
        let hwnd = window_hwnd(window)?;
        let scale = window_scale_factor(window, hwnd);
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return None;
            }
            let strip_w = (PILL_BACKDROP_STRIP_WIDTH * scale).round() as i32;
            let strip_h = (PILL_BACKDROP_STRIP_HEIGHT * scale).round() as i32;
            let src_x = if is_right {
                rect.right - ((PAD_RIGHT + PILL_BACKDROP_STRIP_WIDTH) * scale).round() as i32
            } else {
                rect.left + (PAD_LEFT * scale).round() as i32
            };
            let src_y = rect.bottom
                - ((PAD_BOTTOM + PILL_BACKDROP_STRIP_HEIGHT) * scale).round() as i32;
            capture_rect_as_jpeg_data_url(src_x, src_y, strip_w, strip_h, 120.0, 56, 8)
        }
    }

    pub fn set_webview_memory_usage_low(window: &WebviewWindow, low: bool) {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;

        let _ = window.with_webview(move |webview| unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                    let level = if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    };
                    let _ = core19.SetMemoryUsageTargetLevel(level);
                }
            }
        });
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }

    pub fn is_foreground_fullscreen(our_hwnd_raw: usize) -> bool {
        unsafe {
            let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
            if SHQueryUserNotificationState(&mut state) == 0
                && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
            {
                return true;
            }

            let fg = GetForegroundWindow();
            if fg.is_null() || fg as usize == our_hwnd_raw {
                return false;
            }
            if IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 {
                return false;
            }

            let class = window_class_name(fg);
            if matches!(
                class.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
                    | "MultitaskingViewFrame"
            ) {
                return false;
            }

            let Some((primary_hmon, primary_rect)) = primary_monitor_rect() else {
                return false;
            };
            let fg_hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            if fg_hmon as isize != primary_hmon {
                return false;
            }

            let mut fg_rect: RECT = std::mem::zeroed();
            if GetWindowRect(fg, &mut fg_rect) == 0 {
                return false;
            }

            let covers_monitor = fg_rect.left <= primary_rect.left + 1
                && fg_rect.top <= primary_rect.top + 1
                && fg_rect.right >= primary_rect.right - 1
                && fg_rect.bottom >= primary_rect.bottom - 1;

            if !covers_monitor {
                return false;
            }

            let style = GetWindowLongW(fg, GWL_STYLE) as u32;
            let has_caption_frame = (style & WS_CAPTION) == WS_CAPTION && (style & WS_THICKFRAME) != 0;
            if has_caption_frame {
                let oversized = fg_rect.left < primary_rect.left
                    && fg_rect.top < primary_rect.top
                    && fg_rect.right > primary_rect.right
                    && fg_rect.bottom > primary_rect.bottom;
                return oversized;
            }

            true
        }
    }
}

pub fn init_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<WindowController>();
    let offsets = state.config.lock().unwrap().offsets();

    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = win32::window_hwnd(&window) {
            state.hwnd_raw.store(hwnd as usize, Ordering::Relaxed);
            win32::set_hook_target(hwnd as usize, false);
        }
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Some(hwnd) = win32::window_hwnd(&win) {
                win32::exclude_from_capture_sync(hwnd);
                win32::apply_tool_window_style_sync(hwnd);
            }
            win32::anchor_bottom_left(&win, offsets, true);
        });
        win32::start_zorder_event_hook();
    }

    let _ = window.set_ignore_cursor_events(true);
    start_background_monitors(app.clone());
}

fn start_background_monitors(app: AppHandle) {
    let state = app.state::<WindowController>();
    if state.monitor_started.swap(true, Ordering::SeqCst) {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        let (fg_tx, fg_rx) = mpsc::sync_channel::<()>(4);
        win32::set_foreground_notifier(fg_tx);
        let fg_app = app.clone();
        thread::Builder::new()
            .name("island-gemini-fg".into())
            .spawn(move || {
                // Initial check
                if let Some(is_gem) = crate::launcher::check_foreground_gemini() {
                    crate::activity::update_gemini_active(&fg_app, is_gem);
                }
                while fg_rx.recv().is_ok() {
                    // Coalesce bursty title-change events.
                    thread::sleep(Duration::from_millis(60));
                    while fg_rx.try_recv().is_ok() {}
                    if let Some(is_gem) = crate::launcher::check_foreground_gemini() {
                        crate::activity::update_gemini_active(&fg_app, is_gem);
                    }
                }
            })
            .ok();
    }

    let expanded = Arc::clone(&state.expanded);
    let drag_active = Arc::clone(&state.drag_active);
    let pill_mode = Arc::clone(&state.pill_mode);
    let user_hidden = Arc::clone(&state.user_hidden);
    let fullscreen_hidden = Arc::clone(&state.fullscreen_hidden);
    let ready = Arc::clone(&state.ready);
    let hwnd_raw = Arc::clone(&state.hwnd_raw);
    let vol_popover = Arc::clone(&state.volume_popover);

    let hit_app = app.clone();
    thread::Builder::new()
        .name("island-hit-test".into())
        .spawn(move || loop {
            let is_hidden = !ready.load(Ordering::Relaxed)
                || user_hidden.load(Ordering::Relaxed)
                || fullscreen_hidden.load(Ordering::Relaxed);

            if is_hidden {
                thread::sleep(Duration::from_millis(200));
                continue;
            }

            #[cfg(target_os = "windows")]
            {
                let near_window = if let Some(window) = hit_app.get_webview_window("main") {
                    let is_drag = drag_active.load(Ordering::Relaxed);
                    let mode = if is_drag {
                        MODE_EXPANDED
                    } else if expanded.load(Ordering::Relaxed) {
                        let pm = pill_mode.load(Ordering::Relaxed);
                        if pm == MODE_EXPANDED_CALENDAR {
                            MODE_EXPANDED_CALENDAR
                        } else {
                            MODE_EXPANDED
                        }
                    } else {
                        pill_mode.load(Ordering::Relaxed)
                    };
                    let pop = *vol_popover.lock().unwrap();
                    let is_right = hit_app
                        .state::<WindowController>()
                        .config
                        .lock()
                        .unwrap()
                        .position_preset
                        .eq_ignore_ascii_case("bottom-right");
                    let (in_active, in_window) =
                        win32::hit_test_cursor(&window, mode, pop, is_drag, is_right);
                    // Always compare against live WS_EX_TRANSPARENT flag so lockups can never stick.
                    win32::sync_click_through(&window, in_active);
                    in_window
                } else {
                    false
                };

                let sleep_ms = if near_window { 16 } else { 45 };
                thread::sleep(Duration::from_millis(sleep_ms));
            }

            #[cfg(not(target_os = "windows"))]
            {
                let _ = (&hit_app, &expanded, &pill_mode);
                thread::sleep(Duration::from_millis(250));
            }
        })
        .ok();

    let fs_expanded = Arc::clone(&state.expanded);
    let fs_pill_mode = Arc::clone(&state.pill_mode);
    let fs_user_hidden = Arc::clone(&state.user_hidden);
    let fs_hidden = Arc::clone(&state.fullscreen_hidden);
    let fs_ready = Arc::clone(&state.ready);
    let fs_app = app;
    thread::Builder::new()
        .name("island-fullscreen".into())
        .spawn(move || {
            let mut z_tick: u32 = 0;
            loop {
                thread::sleep(Duration::from_millis(500));

                let is_ready = fs_ready.load(Ordering::Relaxed);
                let is_user_hidden = fs_user_hidden.load(Ordering::Relaxed);

                if !is_ready {
                    #[cfg(target_os = "windows")]
                    win32::set_hook_active(false);
                    continue;
                }

                #[cfg(target_os = "windows")]
                {
                    let is_fs = win32::is_foreground_fullscreen(hwnd_raw.load(Ordering::Relaxed));
                    let was_fs = fs_hidden.swap(is_fs, Ordering::Relaxed);

                    let should_be_visible = !is_fs && !is_user_hidden;
                    win32::set_hook_active(should_be_visible);

                    if let Some(window) = fs_app.get_webview_window("main") {
                        if is_fs != was_fs {
                            if is_fs {
                                fs_expanded.store(false, Ordering::Relaxed);
                                fs_pill_mode.store(MODE_IDLE, Ordering::Relaxed);
                                let _ = fs_app.emit("island-force-collapse", ());
                                let _ = window.hide();
                            } else if !is_user_hidden {
                                let offsets = fs_app
                                    .state::<WindowController>()
                                    .config
                                    .lock()
                                    .unwrap()
                                    .offsets();
                                win32::show_as_tool_window(&window, offsets.clone(), false);
                                let pop = *fs_app
                                    .state::<WindowController>()
                                    .volume_popover
                                    .lock()
                                    .unwrap();
                                let is_right = offsets
                                    .position_preset
                                    .eq_ignore_ascii_case("bottom-right");
                                let (in_active, _) = win32::hit_test_cursor(
                                    &window,
                                    fs_pill_mode.load(Ordering::Relaxed),
                                    pop,
                                    false,
                                    is_right,
                                );
                                win32::sync_click_through(&window, in_active);
                                let _ = fs_app.emit("island-refresh-backdrop", ());
                            }
                        } else if should_be_visible {
                            win32::ensure_tool_window_style(&window);
                            // Gentle ~1s Z-order sanity check: only re-assert if behind Shell_TrayWnd.
                            z_tick = z_tick.wrapping_add(1);
                            if z_tick % 2 == 0 {
                                if let Some(hwnd) = win32::window_hwnd(&window) {
                                    if win32::is_behind_taskbar(hwnd) {
                                        win32::reassert_topmost(hwnd);
                                    }
                                }
                            }
                        }
                    }
                }

                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (
                        &fs_app,
                        &fs_expanded,
                        &fs_pill_mode,
                        &fs_user_hidden,
                        &fs_hidden,
                        &hwnd_raw,
                        &mut z_tick,
                    );
                }
            }
        })
        .ok();
}

pub fn toggle_pill_visibility(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<WindowController>();
    let currently_hidden = state.user_hidden.load(Ordering::Relaxed);

    if currently_hidden {
        state.user_hidden.store(false, Ordering::Relaxed);
        if !state.fullscreen_hidden.load(Ordering::Relaxed) {
            let offsets = state.config.lock().unwrap().offsets();
            #[cfg(target_os = "windows")]
            {
                win32::show_as_tool_window(&window, offsets, false);
                win32::set_hook_active(true);
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = offsets;
                let _ = window.show();
            }
            let _ = app.emit("island-refresh-backdrop", ());
        }
    } else {
        state.user_hidden.store(true, Ordering::Relaxed);
        state.expanded.store(false, Ordering::Relaxed);
        state.pill_mode.store(MODE_IDLE, Ordering::Relaxed);
        #[cfg(target_os = "windows")]
        win32::set_hook_active(false);
        let _ = app.emit("island-force-collapse", ());
        let _ = window.hide();
    }
}

pub fn toggle_theme_from_tray(app: &AppHandle) {
    let next_theme = {
        let state = app.state::<WindowController>();
        let mut cfg = state.config.lock().unwrap();
        cfg.theme = if cfg.theme == "obsidian" {
            "glass".to_string()
        } else {
            "obsidian".to_string()
        };
        save_config(&cfg);
        cfg.theme.clone()
    };
    let _ = app.emit("island-theme-changed", next_theme);
}

pub fn open_position_editor(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<WindowController>();
    state.user_hidden.store(false, Ordering::Relaxed);
    state.expanded.store(true, Ordering::Relaxed);
    state.pill_mode.store(MODE_EXPANDED, Ordering::Relaxed);

    let offsets = state.config.lock().unwrap().offsets();
    let _ = window.set_ignore_cursor_events(false);
    #[cfg(target_os = "windows")]
    {
        win32::show_as_tool_window(&window, offsets.clone(), true);
        win32::set_hook_active(true);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app.emit("open-position-editor", offsets);
}

fn apply_memory_usage_level(window: &WebviewWindow, state: &WindowController, low: bool) {
    if state.low_memory_mode.swap(low, Ordering::Relaxed) == low {
        return;
    }
    #[cfg(target_os = "windows")]
    win32::set_webview_memory_usage_low(window, low);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

#[tauri::command]
pub fn set_memory_usage_low(
    low: bool,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    apply_memory_usage_level(&window, &state, low);
}

#[tauri::command]
pub fn capture_backdrop(window: WebviewWindow) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        return win32::capture_window_backdrop(&window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}

#[tauri::command]
pub fn capture_pill_backdrop(
    window: WebviewWindow,
    state: State<'_, WindowController>,
) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let is_right = state
            .config
            .lock()
            .unwrap()
            .position_preset
            .eq_ignore_ascii_case("bottom-right");
        return win32::capture_pill_strip_backdrop(&window, is_right);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, state);
        None
    }
}

#[tauri::command]
pub fn mark_ready(window: WebviewWindow, state: State<'_, WindowController>) {
    if state.ready.swap(true, Ordering::SeqCst) {
        return;
    }
    let offsets = state.config.lock().unwrap().offsets();
    if !state.user_hidden.load(Ordering::Relaxed)
        && !state.fullscreen_hidden.load(Ordering::Relaxed)
    {
        #[cfg(target_os = "windows")]
        {
            win32::show_as_tool_window(&window, offsets, false);
            win32::set_hook_active(true);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = offsets;
            let _ = window.show();
        }
    }
}

#[tauri::command]
pub fn set_expanded(
    expanded: bool,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    state.expanded.store(expanded, Ordering::Relaxed);
    if expanded {
        apply_memory_usage_level(&window, &state, false);
        state.pill_mode.store(MODE_EXPANDED, Ordering::Relaxed);
        let _ = window.set_ignore_cursor_events(false);
        let _ = window.set_focus();
    } else if state.pill_mode.load(Ordering::Relaxed) == MODE_EXPANDED {
        state.pill_mode.store(MODE_IDLE, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn set_drag_active(
    active: bool,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    state.drag_active.store(active, Ordering::Relaxed);
    if active {
        apply_memory_usage_level(&window, &state, false);
        state.expanded.store(true, Ordering::Relaxed);
        state.pill_mode.store(MODE_EXPANDED, Ordering::Relaxed);
        *state.volume_popover.lock().unwrap() = VolumePopoverRect::default();
        #[cfg(target_os = "windows")]
        {
            // Keep above Shell_TrayWnd and immediately accept drops without stealing focus from OLE drag source.
            win32::sync_click_through(&window, true);
            if let Some(hwnd) = win32::window_hwnd(&window) {
                win32::reassert_topmost(hwnd);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = window.set_ignore_cursor_events(false);
        }
    } else {
        // Re-sync hit-testing immediately against the current collapsed/expanded mode.
        #[cfg(target_os = "windows")]
        {
            let mode = if state.expanded.load(Ordering::Relaxed) {
                let pm = state.pill_mode.load(Ordering::Relaxed);
                if pm == MODE_EXPANDED_CALENDAR {
                    MODE_EXPANDED_CALENDAR
                } else {
                    MODE_EXPANDED
                }
            } else {
                state.pill_mode.load(Ordering::Relaxed)
            };
            let pop = *state.volume_popover.lock().unwrap();
            let is_right = state
                .config
                .lock()
                .unwrap()
                .position_preset
                .eq_ignore_ascii_case("bottom-right");
            let (in_active, _) = win32::hit_test_cursor(&window, mode, pop, false, is_right);
            win32::sync_click_through(&window, in_active);
        }
    }
}

#[tauri::command]
pub fn set_pill_mode(
    mode: String,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    let code = match mode.as_str() {
        "expanded_calendar" => MODE_EXPANDED_CALENDAR,
        "expanded" => MODE_EXPANDED,
        "media_pill" => MODE_MEDIA_PILL,
        "active_pill" => MODE_ACTIVE_PILL,
        _ => MODE_IDLE,
    };
    let is_expanded = code == MODE_EXPANDED || code == MODE_EXPANDED_CALENDAR;
    state.pill_mode.store(code, Ordering::Relaxed);
    state.expanded.store(is_expanded, Ordering::Relaxed);
    if is_expanded {
        apply_memory_usage_level(&window, &state, false);
        *state.volume_popover.lock().unwrap() = VolumePopoverRect::default();
        #[cfg(target_os = "windows")]
        win32::sync_click_through(&window, true);
        #[cfg(not(target_os = "windows"))]
        let _ = window.set_ignore_cursor_events(false);
        // Never steal focus during an active OLE file drag.
        if !state.drag_active.load(Ordering::Relaxed) {
            let _ = window.set_focus();
        }
    } else if !state.drag_active.load(Ordering::Relaxed) {
        #[cfg(target_os = "windows")]
        {
            let pop = *state.volume_popover.lock().unwrap();
            let is_right = state
                .config
                .lock()
                .unwrap()
                .position_preset
                .eq_ignore_ascii_case("bottom-right");
            let (in_active, _) = win32::hit_test_cursor(&window, code, pop, false, is_right);
            win32::sync_click_through(&window, in_active);
        }
    }
}

#[tauri::command]
pub fn set_volume_popover_open(
    open: bool,
    x_offset: f64,
    width: f64,
    height: f64,
    state: State<'_, WindowController>,
) {
    let mut pop = state.volume_popover.lock().unwrap();
    pop.open = open;
    if open {
        pop.x_offset = x_offset.max(0.0);
        pop.width = width.max(20.0);
        pop.height = height.max(0.0);
    }
}

#[tauri::command]
pub fn get_window_offsets(state: State<'_, WindowController>) -> WindowOffsets {
    state.config.lock().unwrap().offsets()
}

#[tauri::command]
pub fn set_window_offsets(
    margin_left: i32,
    margin_bottom: i32,
    position_preset: Option<String>,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) -> WindowOffsets {
    let updated = {
        let mut cfg = state.config.lock().unwrap();
        cfg.margin_left = margin_left.clamp(0, 400);
        cfg.margin_bottom = margin_bottom.clamp(0, 300);
        if let Some(preset) = position_preset {
            cfg.position_preset = normalize_position_preset(&preset);
        }
        save_config(&cfg);
        cfg.offsets()
    };
    #[cfg(target_os = "windows")]
    win32::anchor_bottom_left(&window, updated.clone(), true);
    let _ = &window;
    updated
}

#[tauri::command]
pub fn reset_window_offsets(
    window: WebviewWindow,
    state: State<'_, WindowController>,
) -> WindowOffsets {
    let defaults = {
        let mut cfg = state.config.lock().unwrap();
        cfg.margin_left = DEFAULT_MARGIN_LEFT;
        cfg.margin_bottom = DEFAULT_MARGIN_BOTTOM;
        cfg.position_preset = default_position_preset();
        save_config(&cfg);
        cfg.offsets()
    };
    #[cfg(target_os = "windows")]
    win32::anchor_bottom_left(&window, defaults.clone(), true);
    let _ = &window;
    defaults
}

#[tauri::command]
pub fn get_display_info(window: WebviewWindow) -> DisplayInfo {
    #[cfg(target_os = "windows")]
    {
        return win32::display_info(&window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        DisplayInfo {
            taskbar_height_px: 48,
            dpi_scale: 1.0,
            work_area_width: 1920,
            work_area_height: 1032,
        }
    }
}

#[tauri::command]
pub fn get_preferences(state: State<'_, WindowController>) -> AppPreferences {
    state.config.lock().unwrap().preferences()
}

#[tauri::command]
pub fn set_preferences(
    preferred_browser: Option<String>,
    show_antigravity_tab: Option<bool>,
    state: State<'_, WindowController>,
) -> AppPreferences {
    let mut cfg = state.config.lock().unwrap();
    if let Some(browser) = preferred_browser {
        cfg.preferred_browser = normalize_browser_pref(&browser);
    }
    if let Some(show_ag) = show_antigravity_tab {
        cfg.show_antigravity_tab = show_ag;
    }
    save_config(&cfg);
    cfg.preferences()
}

#[tauri::command]
pub fn get_theme(state: State<'_, WindowController>) -> String {
    state.config.lock().unwrap().theme.clone()
}

#[tauri::command]
pub fn set_theme(theme: String, state: State<'_, WindowController>) -> String {
    let normalized = normalize_theme(&theme);
    let mut cfg = state.config.lock().unwrap();
    cfg.theme = normalized.clone();
    save_config(&cfg);
    normalized
}
