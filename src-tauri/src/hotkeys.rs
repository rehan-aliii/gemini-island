//! Lightweight native Win32 global hotkeys (`RegisterHotKey` / `UnregisterHotKey`).
//!
//! Runs a single zero-polling message-pump thread (`GetMessageW`). Whenever the master
//! toggle, an individual shortcut switch, fullscreen auto-hide suspend, or key-capture
//! pause changes, all affected shortcuts are cleanly unregistered from Windows so zero
//! keys are ever intercepted when disabled or while gaming/watching fullscreen video.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use tauri::{AppHandle, Emitter, Manager};

pub const ACTION_TOGGLE_PILL: &str = "toggle_pill";
pub const ACTION_SNIP_TRAY: &str = "snip_tray";
pub const ACTION_SEND_PHONE: &str = "send_phone";
pub const ACTION_TOGGLE_LOCKIN: &str = "toggle_lockin";

const ID_TOGGLE_PILL: i32 = 101;
const ID_SNIP_TRAY: i32 = 102;
const ID_SEND_PHONE: i32 = 103;
const ID_TOGGLE_LOCKIN: i32 = 104;

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyActionConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub shortcut: String,
}

fn default_hk_toggle_pill() -> HotkeyActionConfig {
    HotkeyActionConfig {
        enabled: true,
        shortcut: "Alt+Space".to_string(),
    }
}

fn default_hk_snip_tray() -> HotkeyActionConfig {
    HotkeyActionConfig {
        enabled: true,
        shortcut: "Alt+Shift+S".to_string(),
    }
}

fn default_hk_send_phone() -> HotkeyActionConfig {
    HotkeyActionConfig {
        enabled: true,
        shortcut: "Alt+Shift+P".to_string(),
    }
}

fn default_hk_toggle_lockin() -> HotkeyActionConfig {
    HotkeyActionConfig {
        enabled: true,
        shortcut: "Alt+Shift+L".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeysConfig {
    #[serde(default = "default_false")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub disable_in_fullscreen: bool,
    #[serde(default = "default_hk_toggle_pill")]
    pub toggle_pill: HotkeyActionConfig,
    #[serde(default = "default_hk_snip_tray")]
    pub snip_tray: HotkeyActionConfig,
    #[serde(default = "default_hk_send_phone")]
    pub send_phone: HotkeyActionConfig,
    #[serde(default = "default_hk_toggle_lockin")]
    pub toggle_lockin: HotkeyActionConfig,
}

impl Default for HotkeysConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            disable_in_fullscreen: true,
            toggle_pill: default_hk_toggle_pill(),
            snip_tray: default_hk_snip_tray(),
            send_phone: default_hk_send_phone(),
            toggle_lockin: default_hk_toggle_lockin(),
        }
    }
}

impl HotkeysConfig {
    pub fn normalized(&self) -> Self {
        let norm_action = |a: &HotkeyActionConfig, fallback: &str| {
            let trimmed = a.shortcut.trim();
            let shortcut = if let Some((_, _, canonical)) = parse_shortcut(trimmed) {
                canonical
            } else {
                fallback.to_string()
            };
            HotkeyActionConfig {
                enabled: a.enabled,
                shortcut,
            }
        };
        Self {
            enabled: self.enabled,
            disable_in_fullscreen: self.disable_in_fullscreen,
            toggle_pill: norm_action(&self.toggle_pill, "Alt+Space"),
            snip_tray: norm_action(&self.snip_tray, "Alt+Shift+S"),
            send_phone: norm_action(&self.send_phone, "Alt+Shift+P"),
            toggle_lockin: norm_action(&self.toggle_lockin, "Alt+Shift+L"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyActionStatus {
    pub registered: bool,
    pub conflict: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HotkeysStatus {
    pub suspended_fullscreen: bool,
    pub capturing: bool,
    pub actions: HashMap<String, HotkeyActionStatus>,
}

pub struct HotkeyManagerState {
    pub status: Mutex<HotkeysStatus>,
}

impl Default for HotkeyManagerState {
    fn default() -> Self {
        Self {
            status: Mutex::new(HotkeysStatus::default()),
        }
    }
}

static FULLSCREEN_SUSPENDED: AtomicBool = AtomicBool::new(false);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static HOTKEY_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static THREAD_STARTED: AtomicBool = AtomicBool::new(false);
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

#[cfg(target_os = "windows")]
const MOD_ALT_FLAG: u32 = 0x0001;
#[cfg(target_os = "windows")]
const MOD_CONTROL_FLAG: u32 = 0x0002;
#[cfg(target_os = "windows")]
const MOD_SHIFT_FLAG: u32 = 0x0004;
#[cfg(target_os = "windows")]
const MOD_WIN_FLAG: u32 = 0x0008;
#[cfg(target_os = "windows")]
const MOD_NOREPEAT_FLAG: u32 = 0x4000;

/// Parses a human-readable shortcut string such as `"Alt+Space"` or `"Ctrl+Shift+S"`
/// into `(win32_modifiers, virtual_key, canonical_label)`.
/// Requires at least one modifier key so normal typing keys cannot be hijacked globally.
pub fn parse_shortcut(raw: &str) -> Option<(u32, u32, String)> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut main_key: Option<(u32, String)> = None;

    for part in raw.split('+') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "win" | "meta" | "super" => win = true,
            other => {
                if main_key.is_some() {
                    return None;
                }
                main_key = parse_virtual_key(other);
            }
        }
    }

    if !ctrl && !alt && !shift && !win {
        return None;
    }
    let (vk, key_label) = main_key?;

    let mut mods: u32 = 0;
    let mut labels = Vec::with_capacity(5);
    if ctrl {
        mods |= 0x0002;
        labels.push("Ctrl".to_string());
    }
    if alt {
        mods |= 0x0001;
        labels.push("Alt".to_string());
    }
    if shift {
        mods |= 0x0004;
        labels.push("Shift".to_string());
    }
    if win {
        mods |= 0x0008;
        labels.push("Win".to_string());
    }
    labels.push(key_label);

    Some((mods, vk, labels.join("+")))
}

fn parse_virtual_key(lower: &str) -> Option<(u32, String)> {
    if lower.len() == 1 {
        let b = lower.as_bytes()[0];
        if b.is_ascii_alphabetic() {
            let up = b.to_ascii_uppercase();
            return Some((up as u32, (up as char).to_string()));
        }
        if b.is_ascii_digit() {
            return Some((b as u32, (b as char).to_string()));
        }
    }

    if let Some(num_str) = lower.strip_prefix('f') {
        if let Ok(n) = num_str.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some((0x70 + (n - 1), format!("F{n}")));
            }
        }
    }

    match lower {
        "space" | "spacebar" => Some((0x20, "Space".to_string())),
        "tab" => Some((0x09, "Tab".to_string())),
        "enter" | "return" => Some((0x0D, "Enter".to_string())),
        "backspace" => Some((0x08, "Backspace".to_string())),
        "insert" | "ins" => Some((0x2D, "Insert".to_string())),
        "delete" | "del" => Some((0x2E, "Delete".to_string())),
        "home" => Some((0x24, "Home".to_string())),
        "end" => Some((0x23, "End".to_string())),
        "pageup" | "pgup" => Some((0x21, "PageUp".to_string())),
        "pagedown" | "pgdn" => Some((0x22, "PageDown".to_string())),
        "up" | "arrowup" => Some((0x26, "Up".to_string())),
        "down" | "arrowdown" => Some((0x28, "Down".to_string())),
        "left" | "arrowleft" => Some((0x25, "Left".to_string())),
        "right" | "arrowright" => Some((0x27, "Right".to_string())),
        "minus" | "-" => Some((0xBD, "-".to_string())),
        "equal" | "equals" | "=" => Some((0xBB, "=".to_string())),
        "bracketleft" | "[" => Some((0xDB, "[".to_string())),
        "bracketright" | "]" => Some((0xDD, "]".to_string())),
        "backslash" | "\\" => Some((0xDC, "\\".to_string())),
        "semicolon" | ";" => Some((0xBA, ";".to_string())),
        "quote" | "'" => Some((0xDE, "'".to_string())),
        "comma" | "," => Some((0xBC, ",".to_string())),
        "period" | "." => Some((0xBE, ".".to_string())),
        "slash" | "/" => Some((0xBF, "/".to_string())),
        "backquote" | "grave" | "`" => Some((0xC0, "`".to_string())),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
mod win32_hk {
    use super::*;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
    };

    pub const WM_APP_RECONCILE: u32 = WM_APP + 42;
    pub const WM_APP_SHUTDOWN: u32 = WM_APP + 43;

    pub fn notify_thread(msg: u32) {
        let tid = HOTKEY_THREAD_ID.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, msg, 0, 0);
            }
        }
    }

    fn action_entries(cfg: &HotkeysConfig) -> [(i32, &'static str, &HotkeyActionConfig); 4] {
        [
            (ID_TOGGLE_PILL, ACTION_TOGGLE_PILL, &cfg.toggle_pill),
            (ID_SNIP_TRAY, ACTION_SNIP_TRAY, &cfg.snip_tray),
            (ID_SEND_PHONE, ACTION_SEND_PHONE, &cfg.send_phone),
            (ID_TOGGLE_LOCKIN, ACTION_TOGGLE_LOCKIN, &cfg.toggle_lockin),
        ]
    }

    fn reconcile(app: &AppHandle, active_ids: &mut Vec<i32>) {
        // Always cleanly unregister every previously claimed hotkey first.
        for id in active_ids.drain(..) {
            unsafe {
                let _ = UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }

        let cfg = {
            let st = app.state::<crate::window::WindowController>();
            let locked = st.config.lock().unwrap();
            locked.hotkeys.clone()
        };

        let fs_suspended = FULLSCREEN_SUSPENDED.load(Ordering::Relaxed);
        let capturing = CAPTURING.load(Ordering::Relaxed);
        let should_register = !crate::is_demo_mode()
            && cfg.enabled
            && !capturing
            && !(cfg.disable_in_fullscreen && fs_suspended);

        let mut actions_status = HashMap::new();
        for (id, action_key, action_cfg) in action_entries(&cfg) {
            if !should_register || !action_cfg.enabled {
                actions_status.insert(
                    action_key.to_string(),
                    HotkeyActionStatus {
                        registered: false,
                        conflict: false,
                        error: None,
                    },
                );
                continue;
            }

            let Some((mods, vk, _)) = parse_shortcut(&action_cfg.shortcut) else {
                actions_status.insert(
                    action_key.to_string(),
                    HotkeyActionStatus {
                        registered: false,
                        conflict: true,
                        error: Some("Invalid shortcut — click to change".to_string()),
                    },
                );
                continue;
            };

            let win_mods = (mods & (MOD_ALT_FLAG | MOD_CONTROL_FLAG | MOD_SHIFT_FLAG | MOD_WIN_FLAG))
                | MOD_NOREPEAT_FLAG;
            let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, win_mods, vk) };
            if ok != 0 {
                active_ids.push(id);
                actions_status.insert(
                    action_key.to_string(),
                    HotkeyActionStatus {
                        registered: true,
                        conflict: false,
                        error: None,
                    },
                );
            } else {
                actions_status.insert(
                    action_key.to_string(),
                    HotkeyActionStatus {
                        registered: false,
                        conflict: true,
                        error: Some("In use — click to change".to_string()),
                    },
                );
            }
        }

        let status = HotkeysStatus {
            suspended_fullscreen: cfg.disable_in_fullscreen && fs_suspended,
            capturing,
            actions: actions_status,
        };
        if let Some(st) = app.try_state::<HotkeyManagerState>() {
            *st.status.lock().unwrap() = status.clone();
        }
        let _ = app.emit("hotkeys-status-changed", status);
    }

    fn dispatch_action(app: &AppHandle, id: i32) {
        let action = match id {
            ID_TOGGLE_PILL => ACTION_TOGGLE_PILL,
            ID_SNIP_TRAY => ACTION_SNIP_TRAY,
            ID_SEND_PHONE => ACTION_SEND_PHONE,
            ID_TOGGLE_LOCKIN => ACTION_TOGGLE_LOCKIN,
            _ => return,
        };
        // Extra defense: never fire during fullscreen auto-hide or active snip.
        let st = app.state::<crate::window::WindowController>();
        let disable_fs = st.config.lock().unwrap().hotkeys.disable_in_fullscreen;
        if disable_fs && st.fullscreen_hidden.load(Ordering::Relaxed) {
            return;
        }
        if crate::window::is_snip_active_public() {
            return;
        }
        // Make sure the window is visible if the user hid it via tray before toggling/expanding.
        if matches!(action, ACTION_TOGGLE_PILL | ACTION_SEND_PHONE | ACTION_TOGGLE_LOCKIN) {
            crate::window::ensure_visible_for_hotkey(app);
        }
        let _ = app.emit("hotkey-action", action);
    }

    pub fn spawn_thread(app: AppHandle) {
        if THREAD_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = APP_HANDLE.set(app.clone());
        thread::Builder::new()
            .name("island-hotkeys".into())
            .spawn(move || unsafe {
                let mut msg: MSG = std::mem::zeroed();
                // Force creation of the thread message queue before publishing our TID.
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                HOTKEY_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);

                let mut active_ids: Vec<i32> = Vec::with_capacity(4);
                reconcile(&app, &mut active_ids);

                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    match msg.message {
                        WM_HOTKEY => {
                            dispatch_action(&app, msg.wParam as i32);
                        }
                        WM_APP_RECONCILE => {
                            reconcile(&app, &mut active_ids);
                        }
                        WM_APP_SHUTDOWN => {
                            break;
                        }
                        _ => {}
                    }
                }

                for id in active_ids.drain(..) {
                    let _ = UnregisterHotKey(std::ptr::null_mut(), id);
                }
                HOTKEY_THREAD_ID.store(0, Ordering::SeqCst);
            })
            .ok();
    }
}

pub fn start_hotkey_listener(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    win32_hk::spawn_thread(app.clone());
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

pub fn sync_hotkeys() {
    #[cfg(target_os = "windows")]
    win32_hk::notify_thread(win32_hk::WM_APP_RECONCILE);
}

pub fn shutdown_hotkeys() {
    #[cfg(target_os = "windows")]
    win32_hk::notify_thread(win32_hk::WM_APP_SHUTDOWN);
}

pub fn set_fullscreen_suspended(suspended: bool) {
    if FULLSCREEN_SUSPENDED.swap(suspended, Ordering::Relaxed) != suspended {
        sync_hotkeys();
    }
}

#[tauri::command]
pub fn get_hotkeys_status(state: tauri::State<'_, HotkeyManagerState>) -> HotkeysStatus {
    state.status.lock().unwrap().clone()
}

#[tauri::command]
pub fn set_hotkeys_capturing(capturing: bool) {
    if CAPTURING.swap(capturing, Ordering::Relaxed) != capturing {
        sync_hotkeys();
    }
}
