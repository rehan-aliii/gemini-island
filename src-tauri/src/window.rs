//! Native Windows 11 window anchoring, click-through hit-testing,
//! fullscreen auto-hide detection, in-memory GDI frosted backdrop capture,
//! Alt+Tab suppression (`WS_EX_TOOLWINDOW`), and persisted config (offsets + theme).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

// Logical geometry shared with the React layout (keep in sync with src/types.ts).
pub const IDLE_PILL_WIDTH: f64 = 118.0;
pub const WIDGET_PILL_WIDTH: f64 = 152.0;
pub const WIDGET_EVENT_PILL_WIDTH: f64 = 196.0;
pub const ACTIVE_PILL_WIDTH: f64 = 248.0;
pub const MEDIA_PILL_WIDTH: f64 = 340.0;
pub const REMINDER_PILL_WIDTH: f64 = 340.0;
pub const PILL_HEIGHT: f64 = 40.0;
pub const PILL_BACKDROP_STRIP_WIDTH: f64 = 420.0;
pub const PILL_BACKDROP_STRIP_HEIGHT: f64 = 44.0;
pub const PANEL_WIDTH: f64 = 540.0;
pub const PANEL_HEIGHT: f64 = 275.0;
pub const CALENDAR_PANEL_WIDTH: f64 = 560.0;
pub const CALENDAR_PANEL_HEIGHT: f64 = 345.0;

// Outer transparent margin inside the 596x373 native window for soft shadow & spring overshoot.
// Per-preset insets keep the window flush with whichever monitor edge/corner is anchored:
//   - Left / Right edges use PAD_EDGE (12px) on the anchored side and 24px slack on the opposite side.
//   - Center (Top Middle) uses symmetric 18px slack on both sides for the 560px Calendar panel.
//   - Top / Bottom edges use PAD_VERT_EDGE (4px) on the anchored edge and 24px slack on the opposite edge.
//   - Side middle (Left Side / Right Side) centers vertically with 14px slack top and bottom.
pub const PAD_LEFT: f64 = 12.0;
pub const PAD_BOTTOM: f64 = 4.0;
pub const PAD_RIGHT: f64 = 24.0;
pub const PAD_TOP: f64 = 24.0;
pub const PAD_EDGE: f64 = 12.0;
pub const PAD_VERT_EDGE: f64 = 4.0;

pub const WINDOW_WIDTH: f64 = PAD_LEFT + CALENDAR_PANEL_WIDTH + PAD_RIGHT; // 596
pub const WINDOW_HEIGHT: f64 = PAD_BOTTOM + CALENDAR_PANEL_HEIGHT + PAD_TOP; // 373

// Centered onboarding wizard geometry (580×420 logical card + 16px shadow margin per side).
pub const ONBOARDING_CARD_WIDTH: f64 = 580.0;
pub const ONBOARDING_CARD_HEIGHT: f64 = 420.0;
pub const ONBOARDING_SHADOW_PAD: f64 = 16.0;
pub const ONBOARDING_WINDOW_WIDTH: f64 = ONBOARDING_CARD_WIDTH + ONBOARDING_SHADOW_PAD * 2.0; // 612
pub const ONBOARDING_WINDOW_HEIGHT: f64 = ONBOARDING_CARD_HEIGHT + ONBOARDING_SHADOW_PAD * 2.0; // 452

pub const MODE_IDLE: u8 = 0;
pub const MODE_ACTIVE_PILL: u8 = 1;
pub const MODE_EXPANDED: u8 = 2;
pub const MODE_EXPANDED_CALENDAR: u8 = 3;
pub const MODE_MEDIA_PILL: u8 = 4;
pub const MODE_REMINDER_PILL: u8 = 5;
pub const MODE_WIDGET_PILL: u8 = 6;
pub const MODE_WIDGET_EVENT_PILL: u8 = 7;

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
pub const DEFAULT_MARGIN_TOP: i32 = 8;

fn default_margin_left() -> i32 {
    DEFAULT_MARGIN_LEFT
}

fn default_margin_bottom() -> i32 {
    DEFAULT_MARGIN_BOTTOM
}

fn default_margin_top() -> i32 {
    DEFAULT_MARGIN_TOP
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

fn default_ai_provider() -> String {
    "gemini".to_string()
}

fn default_workspace_tool() -> String {
    "antigravity".to_string()
}

fn default_onboarding_completed() -> bool {
    false
}

fn default_glass_preset() -> String {
    "clear".to_string()
}

fn default_blur_strength() -> u32 {
    10
}

fn default_glass_opacity() -> u32 {
    34
}

fn default_true() -> bool {
    true
}

fn default_collapsed_widget() -> String {
    "none".to_string()
}

pub fn normalize_collapsed_widget(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "weather" | "live_weather" | "live-weather" => "weather".to_string(),
        "next_event" | "next-event" | "event" | "calendar" => "next_event".to_string(),
        "battery" | "battery_pct" | "battery-percent" => "battery".to_string(),
        "clock" | "mini_clock" | "mini-clock" => "clock".to_string(),
        _ => "none".to_string(),
    }
}

static FULLSCREEN_AUTO_HIDE_ENABLED: AtomicBool = AtomicBool::new(true);
static AUTO_CHECK_UPDATES_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn sync_fullscreen_auto_hide_atomic(enabled: bool) {
    FULLSCREEN_AUTO_HIDE_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn get_auto_check_updates() -> bool {
    AUTO_CHECK_UPDATES_ENABLED.load(Ordering::Relaxed)
}

pub fn sync_auto_check_updates_atomic(enabled: bool) {
    AUTO_CHECK_UPDATES_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn get_skipped_update_version() -> Option<String> {
    if crate::is_demo_mode() || crate::is_test_update_banner() {
        return None;
    }
    let path = config_path()?;
    let raw = fs::read_to_string(path).ok()?;
    let val = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    val.get("skippedUpdateVersion")
        .or_else(|| val.get("skipped_update_version"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn set_skipped_update_version(app: &AppHandle, version: Option<String>) {
    if crate::is_demo_mode() || crate::is_test_update_banner() {
        return;
    }
    let state = app.state::<WindowController>();
    let mut cfg = state.config.lock().unwrap();
    cfg.skipped_update_version = version.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    save_config(&cfg);
}

pub fn normalize_glass_preset(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "smoked" | "smoked-glass" | "smoked_glass" => "smoked".to_string(),
        "frosted" | "frosted-ice" | "frosted_ice" => "frosted".to_string(),
        _ => "clear".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerStatus {
    pub on_ac: bool,
    pub battery_percent: Option<u8>,
    pub has_battery: bool,
    pub just_plugged_in: bool,
}

pub fn normalize_ai_provider(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "chatgpt" | "openai" => "chatgpt".to_string(),
        "claude" | "anthropic" => "claude".to_string(),
        "perplexity" => "perplexity".to_string(),
        "grok" | "xai" => "grok".to_string(),
        "custom" | "other" => "custom".to_string(),
        _ => "gemini".to_string(),
    }
}

pub fn normalize_workspace_tool(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cursor" => "cursor".to_string(),
        "vscode" | "vs-code" | "code" => "vscode".to_string(),
        "windsurf" => "windsurf".to_string(),
        "terminal" | "claude-code" | "claudecode" => "terminal".to_string(),
        "custom" => "custom".to_string(),
        "hidden" | "off" | "none" => "hidden".to_string(),
        _ => "antigravity".to_string(),
    }
}

pub fn ai_provider_display_name(provider: &str, custom_name: &str) -> String {
    match provider {
        "chatgpt" => "ChatGPT".to_string(),
        "claude" => "Claude".to_string(),
        "perplexity" => "Perplexity".to_string(),
        "grok" => "Grok".to_string(),
        "custom" => {
            let trimmed = custom_name.trim();
            if trimmed.is_empty() {
                "Custom AI".to_string()
            } else {
                trimmed.to_string()
            }
        }
        _ => "Gemini".to_string(),
    }
}

static ACTIVE_WORKSPACE_TOOL_ANTIGRAVITY: AtomicBool = AtomicBool::new(true);

pub fn is_antigravity_tool_active() -> bool {
    ACTIVE_WORKSPACE_TOOL_ANTIGRAVITY.load(Ordering::Relaxed)
}

fn sync_workspace_tool_atomic(tool: &str) {
    ACTIVE_WORKSPACE_TOOL_ANTIGRAVITY.store(tool == "antigravity", Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertAlign {
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PositionPreset {
    BottomLeft = 0,
    BottomRight = 1,
    TopLeft = 2,
    TopMiddle = 3,
    TopRight = 4,
    LeftSide = 5,
    RightSide = 6,
}

impl PositionPreset {
    pub fn from_str(raw: &str) -> Self {
        let norm = raw.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match norm.as_str() {
            "bottom-right" => Self::BottomRight,
            "top-left" => Self::TopLeft,
            "top-middle" | "top-center" => Self::TopMiddle,
            "top-right" => Self::TopRight,
            "left-side" | "left" | "middle-left" => Self::LeftSide,
            "right-side" | "right" | "middle-right" => Self::RightSide,
            _ => Self::BottomLeft,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::BottomRight,
            2 => Self::TopLeft,
            3 => Self::TopMiddle,
            4 => Self::TopRight,
            5 => Self::LeftSide,
            6 => Self::RightSide,
            _ => Self::BottomLeft,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
            Self::TopLeft => "top-left",
            Self::TopMiddle => "top-middle",
            Self::TopRight => "top-right",
            Self::LeftSide => "left-side",
            Self::RightSide => "right-side",
        }
    }

    pub fn horiz_align(self) -> HorizAlign {
        match self {
            Self::BottomLeft | Self::TopLeft | Self::LeftSide => HorizAlign::Left,
            Self::BottomRight | Self::TopRight | Self::RightSide => HorizAlign::Right,
            Self::TopMiddle => HorizAlign::Center,
        }
    }

    pub fn vert_align(self) -> VertAlign {
        match self {
            Self::BottomLeft | Self::BottomRight => VertAlign::Bottom,
            Self::TopLeft | Self::TopMiddle | Self::TopRight => VertAlign::Top,
            Self::LeftSide | Self::RightSide => VertAlign::Middle,
        }
    }

    pub fn expands_downward(self) -> bool {
        matches!(self.vert_align(), VertAlign::Top)
    }
}

fn normalize_theme(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("obsidian") {
        "obsidian".to_string()
    } else {
        "glass".to_string()
    }
}

pub fn normalize_position_preset(raw: &str) -> String {
    PositionPreset::from_str(raw).as_str().to_string()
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
    #[serde(default = "default_margin_top")]
    pub margin_top: i32,
    #[serde(default = "default_position_preset")]
    pub position_preset: String,
}

impl Default for WindowOffsets {
    fn default() -> Self {
        Self {
            margin_left: DEFAULT_MARGIN_LEFT,
            margin_bottom: DEFAULT_MARGIN_BOTTOM,
            margin_top: DEFAULT_MARGIN_TOP,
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
    #[serde(default = "default_ai_provider")]
    pub ai_provider: String,
    #[serde(default)]
    pub custom_ai_name: String,
    #[serde(default)]
    pub custom_ai_url: String,
    #[serde(default = "default_workspace_tool")]
    pub workspace_tool: String,
    #[serde(default)]
    pub custom_tool_name: String,
    #[serde(default)]
    pub custom_tool_target: String,
    #[serde(default = "default_glass_preset")]
    pub glass_preset: String,
    #[serde(default = "default_blur_strength")]
    pub blur_strength: u32,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: u32,
    #[serde(default = "default_true")]
    pub cursor_sheen_enabled: bool,
    #[serde(default = "default_true")]
    pub adaptive_album_glow: bool,
    #[serde(default = "default_true")]
    pub idle_sleep_enabled: bool,
    #[serde(alias = "collapsed_widget", default = "default_collapsed_widget")]
    pub collapsed_widget: String,
    #[serde(alias = "fullscreen_auto_hide", default = "default_true")]
    pub fullscreen_auto_hide: bool,
    #[serde(alias = "auto_check_updates", default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub hotkeys: crate::hotkeys::HotkeysConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_margin_left")]
    pub margin_left: i32,
    #[serde(default = "default_margin_bottom")]
    pub margin_bottom: i32,
    #[serde(default = "default_margin_top")]
    pub margin_top: i32,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_position_preset")]
    pub position_preset: String,
    #[serde(default = "default_preferred_browser")]
    pub preferred_browser: String,
    #[serde(default = "default_show_antigravity_tab")]
    pub show_antigravity_tab: bool,
    #[serde(default = "default_ai_provider")]
    pub ai_provider: String,
    #[serde(default)]
    pub custom_ai_name: String,
    #[serde(default)]
    pub custom_ai_url: String,
    #[serde(default = "default_workspace_tool")]
    pub workspace_tool: String,
    #[serde(default)]
    pub custom_tool_name: String,
    #[serde(default)]
    pub custom_tool_target: String,
    #[serde(default = "default_onboarding_completed")]
    pub onboarding_completed: bool,
    #[serde(default = "default_glass_preset")]
    pub glass_preset: String,
    #[serde(default = "default_blur_strength")]
    pub blur_strength: u32,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: u32,
    #[serde(default = "default_true")]
    pub cursor_sheen_enabled: bool,
    #[serde(default = "default_true")]
    pub adaptive_album_glow: bool,
    #[serde(default = "default_true")]
    pub idle_sleep_enabled: bool,
    #[serde(alias = "collapsed_widget", default = "default_collapsed_widget")]
    pub collapsed_widget: String,
    #[serde(alias = "fullscreen_auto_hide", default = "default_true")]
    pub fullscreen_auto_hide: bool,
    #[serde(alias = "auto_check_updates", default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(alias = "skipped_update_version", default)]
    pub skipped_update_version: Option<String>,
    #[serde(default)]
    pub config_version: Option<u32>,
    #[serde(default)]
    pub hotkeys: crate::hotkeys::HotkeysConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            margin_left: DEFAULT_MARGIN_LEFT,
            margin_bottom: DEFAULT_MARGIN_BOTTOM,
            margin_top: DEFAULT_MARGIN_TOP,
            theme: default_theme(),
            position_preset: default_position_preset(),
            preferred_browser: default_preferred_browser(),
            show_antigravity_tab: default_show_antigravity_tab(),
            ai_provider: default_ai_provider(),
            custom_ai_name: String::new(),
            custom_ai_url: String::new(),
            workspace_tool: default_workspace_tool(),
            custom_tool_name: String::new(),
            custom_tool_target: String::new(),
            onboarding_completed: default_onboarding_completed(),
            glass_preset: default_glass_preset(),
            blur_strength: default_blur_strength(),
            glass_opacity: default_glass_opacity(),
            cursor_sheen_enabled: true,
            adaptive_album_glow: true,
            idle_sleep_enabled: true,
            collapsed_widget: default_collapsed_widget(),
            fullscreen_auto_hide: true,
            auto_check_updates: true,
            skipped_update_version: None,
            config_version: Some(2),
            hotkeys: crate::hotkeys::HotkeysConfig::default(),
        }
    }
}

impl AppConfig {
    fn offsets(&self) -> WindowOffsets {
        WindowOffsets {
            margin_left: self.margin_left,
            margin_bottom: self.margin_bottom,
            margin_top: self.margin_top,
            position_preset: self.position_preset.clone(),
        }
    }

    fn preferences(&self) -> AppPreferences {
        AppPreferences {
            preferred_browser: self.preferred_browser.clone(),
            show_antigravity_tab: self.workspace_tool != "hidden",
            ai_provider: self.ai_provider.clone(),
            custom_ai_name: self.custom_ai_name.clone(),
            custom_ai_url: self.custom_ai_url.clone(),
            workspace_tool: self.workspace_tool.clone(),
            custom_tool_name: self.custom_tool_name.clone(),
            custom_tool_target: self.custom_tool_target.clone(),
            glass_preset: self.glass_preset.clone(),
            blur_strength: self.blur_strength,
            glass_opacity: self.glass_opacity,
            cursor_sheen_enabled: self.cursor_sheen_enabled,
            adaptive_album_glow: self.adaptive_album_glow,
            idle_sleep_enabled: self.idle_sleep_enabled,
            collapsed_widget: self.collapsed_widget.clone(),
            fullscreen_auto_hide: self.fullscreen_auto_hide,
            auto_check_updates: self.auto_check_updates,
            hotkeys: self.hotkeys.clone(),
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
    pub onboarding_active: Arc<AtomicBool>,
    pub monitor_started: AtomicBool,
    pub low_memory_mode: AtomicBool,
}

impl Default for WindowController {
    fn default() -> Self {
        let cfg = load_config();
        sync_workspace_tool_atomic(&cfg.workspace_tool);
        sync_fullscreen_auto_hide_atomic(cfg.fullscreen_auto_hide);
        sync_auto_check_updates_atomic(cfg.auto_check_updates);
        let start_onboarding = crate::is_onboarding_flag()
            || (!crate::is_demo_mode() && !cfg.onboarding_completed);
        Self {
            expanded: Arc::new(AtomicBool::new(false)),
            drag_active: Arc::new(AtomicBool::new(false)),
            pill_mode: Arc::new(AtomicU8::new(MODE_IDLE)),
            user_hidden: Arc::new(AtomicBool::new(false)),
            fullscreen_hidden: Arc::new(AtomicBool::new(false)),
            ready: Arc::new(AtomicBool::new(false)),
            hwnd_raw: Arc::new(AtomicUsize::new(0)),
            volume_popover: Arc::new(Mutex::new(VolumePopoverRect::default())),
            config: Mutex::new(cfg),
            onboarding_active: Arc::new(AtomicBool::new(start_onboarding)),
            monitor_started: AtomicBool::new(false),
            low_memory_mode: AtomicBool::new(false),
        }
    }
}

fn app_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island"))
}

fn config_path() -> Option<PathBuf> {
    app_data_dir().map(|p| p.join("config.json"))
}

/// Detects saved data from an older version so existing users are never forced through onboarding.
fn has_existing_user_data() -> bool {
    let Some(dir) = app_data_dir() else {
        return false;
    };
    let legacy_files = [
        "config.json",
        "google_calendar.dpapi",
        "oauth_client.json",
        "study_data.json",
        "lockin_classes.json",
        "weather_config.json",
        "workspaces.json",
        "focus_sand.json",
        "tray_files.json",
    ];
    legacy_files.iter().any(|name| dir.join(name).is_file())
}

fn load_config() -> AppConfig {
    if crate::is_demo_mode() {
        let mut cfg = AppConfig::default();
        cfg.onboarding_completed = !crate::is_onboarding_flag();
        if let Some(pos) = crate::demo_position() {
            cfg.position_preset = normalize_position_preset(pos);
        }
        return cfg;
    }
    let Some(path) = config_path() else {
        return AppConfig::default();
    };
    let existing_data = has_existing_user_data();
    let loaded = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|val| {
            let has_onboarding_key = val
                .as_object()
                .map(|m| m.contains_key("onboardingCompleted") || m.contains_key("onboarding_completed"))
                .unwrap_or(false);
            let has_workspace_tool_key = val
                .as_object()
                .map(|m| m.contains_key("workspaceTool") || m.contains_key("workspace_tool"))
                .unwrap_or(false);
            let mut cfg = serde_json::from_value::<AppConfig>(val).ok()?;
            // Protect existing users upgrading from an older version lacking onboardingCompleted.
            if !has_onboarding_key {
                cfg.onboarding_completed = true;
            }
            // Migrate legacy showAntigravityTab: false -> workspaceTool: "hidden".
            if !has_workspace_tool_key && !cfg.show_antigravity_tab {
                cfg.workspace_tool = "hidden".to_string();
            }
            // One-time legacy migration: reset old 10px defaults only when upgrading from
            // configs saved before `configVersion` existed (never clobber intentional 10px offsets).
            if cfg.config_version.is_none() {
                if cfg.margin_left == 10 && cfg.margin_bottom == 10 {
                    cfg.margin_left = DEFAULT_MARGIN_LEFT;
                    cfg.margin_bottom = DEFAULT_MARGIN_BOTTOM;
                } else if cfg.margin_bottom == 10 {
                    cfg.margin_bottom = DEFAULT_MARGIN_BOTTOM;
                }
            }
            let workspace_tool = normalize_workspace_tool(&cfg.workspace_tool);
            Some(AppConfig {
                margin_left: cfg.margin_left.clamp(0, 400),
                margin_bottom: cfg.margin_bottom.clamp(0, 300),
                margin_top: cfg.margin_top.clamp(0, 300),
                theme: normalize_theme(&cfg.theme),
                position_preset: normalize_position_preset(&cfg.position_preset),
                preferred_browser: normalize_browser_pref(&cfg.preferred_browser),
                show_antigravity_tab: workspace_tool != "hidden",
                ai_provider: normalize_ai_provider(&cfg.ai_provider),
                custom_ai_name: cfg.custom_ai_name.trim().to_string(),
                custom_ai_url: cfg.custom_ai_url.trim().to_string(),
                workspace_tool,
                custom_tool_name: cfg.custom_tool_name.trim().to_string(),
                custom_tool_target: cfg.custom_tool_target.trim().to_string(),
                onboarding_completed: cfg.onboarding_completed,
                glass_preset: normalize_glass_preset(&cfg.glass_preset),
                blur_strength: cfg.blur_strength.clamp(0, 32),
                glass_opacity: cfg.glass_opacity.clamp(10, 90),
                cursor_sheen_enabled: cfg.cursor_sheen_enabled,
                adaptive_album_glow: cfg.adaptive_album_glow,
                idle_sleep_enabled: cfg.idle_sleep_enabled,
                collapsed_widget: normalize_collapsed_widget(&cfg.collapsed_widget),
                fullscreen_auto_hide: cfg.fullscreen_auto_hide,
                auto_check_updates: cfg.auto_check_updates,
                skipped_update_version: cfg
                    .skipped_update_version
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                config_version: Some(2),
                hotkeys: cfg.hotkeys.normalized(),
            })
        });

    match loaded {
        Some(cfg) => cfg,
        None => {
            let mut cfg = AppConfig::default();
            cfg.onboarding_completed = existing_data;
            cfg
        }
    }
}

/// Atomically writes bytes to `path` via a sibling temp file + fsync + rename,
/// preventing truncated config/credential/data files on crash or power loss.
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("data"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if fs::rename(&tmp_path, path).is_err() {
        // On Windows, `rename` fails if destination exists on some older FS configs; remove + retry.
        let _ = fs::remove_file(path);
        let res = fs::rename(&tmp_path, path);
        if res.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        return res;
    }
    Ok(())
}

/// Pure coordinate calculation for all 7 screen placements from `rcMonitor` bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MonitorBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_target_rect_pure(
    mon: MonitorBounds,
    preset: PositionPreset,
    margin_left: i32,
    margin_bottom: i32,
    margin_top: i32,
    scale: f64,
    taskbar_bounds: (i32, i32, i32), // (gap_below, tray_h, total_from_bottom)
    onboarding_active: bool,
) -> (i32, i32, i32, i32) {
    if onboarding_active {
        let win_w = (ONBOARDING_WINDOW_WIDTH * scale).round() as i32;
        let win_h = (ONBOARDING_WINDOW_HEIGHT * scale).round() as i32;
        let mon_w = mon.right - mon.left;
        let mon_h = mon.bottom - mon.top;
        let x = mon.left + (mon_w - win_w) / 2;
        let y = mon.top + (mon_h - win_h) / 2;
        return (x, y, win_w, win_h);
    }
    let win_w = (WINDOW_WIDTH * scale).round() as i32;
    let win_h = (WINDOW_HEIGHT * scale).round() as i32;
    let pad_edge = (PAD_EDGE * scale).round() as i32;
    let pad_vert = (PAD_VERT_EDGE * scale).round() as i32;
    let pill_h = (PILL_HEIGHT * scale).round() as i32;

    let x = match preset.horiz_align() {
        HorizAlign::Left => mon.left + (margin_left as f64 * scale).round() as i32 - pad_edge,
        HorizAlign::Right => {
            mon.right - (margin_left as f64 * scale).round() as i32 + pad_edge - win_w
        }
        HorizAlign::Center => {
            let mon_w = mon.right - mon.left;
            mon.left + (mon_w - win_w) / 2
        }
    };

    let y = match preset.vert_align() {
        VertAlign::Bottom => {
            let (gap_below, tray_h, total_from_bottom) = taskbar_bounds;
            let max_bottom = (total_from_bottom - pill_h).max(0);
            let effective_bottom = if margin_bottom == DEFAULT_MARGIN_BOTTOM {
                (gap_below + ((tray_h - pill_h) / 2).max(0)).clamp(0, max_bottom)
            } else {
                ((margin_bottom as f64 * scale).round() as i32).clamp(0, max_bottom)
            };
            mon.bottom - effective_bottom + pad_vert - win_h
        }
        VertAlign::Top => {
            let max_top = ((mon.bottom - mon.top) - win_h).max(0);
            let effective_top = ((margin_top as f64 * scale).round() as i32).clamp(0, max_top);
            mon.top + effective_top - pad_vert
        }
        VertAlign::Middle => {
            let mon_h = mon.bottom - mon.top;
            let centered = mon.top + (mon_h - win_h) / 2;
            centered.clamp(mon.top, (mon.bottom - win_h).max(mon.top))
        }
    };

    (x, y, win_w, win_h)
}

fn save_config(cfg: &AppConfig) {
    if crate::is_demo_mode() || crate::is_test_update_banner() {
        return;
    }
    let Some(path) = config_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = write_atomic(&path, json.as_bytes());
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
        SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HALFTONE, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
        SRCCOPY,
    };
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, RemoveWindowSubclass, SHQueryUserNotificationState, SetWindowSubclass,
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        QUERY_USER_NOTIFICATION_STATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetMessageW, GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
        RegisterWindowMessageW, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos,
        TranslateMessage, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_CAPTUREEND,
        EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HWND_TOPMOST, MSG,
        OBJID_WINDOW, SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER,
        WDA_EXCLUDEFROMCAPTURE, WINDOWPOS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY, WM_SETTINGCHANGE, WM_WINDOWPOSCHANGING,
        WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_THICKFRAME,
    };

    const WM_POWERBROADCAST: u32 = 0x0218;
    const PBT_APMRESUMESUSPEND: usize = 0x0007;
    const PBT_APMPOWERSTATUSCHANGE: usize = 0x000A;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const SUBCLASS_ID: usize = 0x4749_534C; // "GISL"

    static PENDING_POWER_EVENT: AtomicBool = AtomicBool::new(false);
    static PREV_AC_ONLINE: AtomicU8 = AtomicU8::new(2); // 0=battery, 1=AC, 2=unknown

    pub fn take_pending_power_event() -> bool {
        PENDING_POWER_EVENT.swap(false, Ordering::Relaxed)
    }

    pub fn read_power_status() -> PowerStatus {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        unsafe {
            let mut sps: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut sps) == 0 {
                return PowerStatus {
                    on_ac: true,
                    battery_percent: None,
                    has_battery: false,
                    just_plugged_in: false,
                };
            }
            let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
            let on_ac = sps.ACLineStatus != 0;
            let battery_percent = if has_battery && sps.BatteryLifePercent <= 100 {
                Some(sps.BatteryLifePercent)
            } else {
                None
            };
            let prev = PREV_AC_ONLINE.swap(if on_ac { 1 } else { 0 }, Ordering::Relaxed);
            let just_plugged_in = prev == 0 && on_ac;
            PowerStatus {
                on_ac,
                battery_percent,
                has_battery,
                just_plugged_in,
            }
        }
    }

    pub fn read_system_idle_secs() -> u32 {
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        unsafe {
            let mut lii = LASTINPUTINFO {
                cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if GetLastInputInfo(&mut lii) == 0 {
                return 0;
            }
            let now = GetTickCount();
            now.wrapping_sub(lii.dwTime) / 1000
        }
    }

    static HOOK_HWND: AtomicUsize = AtomicUsize::new(0);
    static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
    static SNIP_ACTIVE: AtomicBool = AtomicBool::new(false);
    static FG_TX: std::sync::OnceLock<mpsc::SyncSender<()>> = std::sync::OnceLock::new();

    pub fn set_snip_active(active: bool) {
        SNIP_ACTIVE.store(active, Ordering::SeqCst);
    }

    pub fn is_snip_active() -> bool {
        SNIP_ACTIVE.load(Ordering::SeqCst)
    }

    // Lock-free anchor parameters & expected target rect for zero-allocation drift guard
    // and WM_WINDOWPOSCHANGING enforcement.
    static ANCHOR_PRESET: AtomicU8 = AtomicU8::new(PositionPreset::BottomLeft as u8);
    static ANCHOR_MARGIN_LEFT: AtomicI32 = AtomicI32::new(DEFAULT_MARGIN_LEFT);
    static ANCHOR_MARGIN_BOTTOM: AtomicI32 = AtomicI32::new(DEFAULT_MARGIN_BOTTOM);
    static ANCHOR_MARGIN_TOP: AtomicI32 = AtomicI32::new(DEFAULT_MARGIN_TOP);
    static ONBOARDING_ACTIVE: AtomicBool = AtomicBool::new(false);

    pub fn set_onboarding_atomic(active: bool) {
        ONBOARDING_ACTIVE.store(active, Ordering::Relaxed);
    }

    pub fn is_onboarding_atomic() -> bool {
        ONBOARDING_ACTIVE.load(Ordering::Relaxed)
    }

    static TARGET_VALID: AtomicBool = AtomicBool::new(false);
    static TARGET_X: AtomicI32 = AtomicI32::new(0);
    static TARGET_Y: AtomicI32 = AtomicI32::new(0);
    static TARGET_W: AtomicI32 = AtomicI32::new(0);
    static TARGET_H: AtomicI32 = AtomicI32::new(0);

    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    static SUBCLASS_INSTALLED: AtomicBool = AtomicBool::new(false);
    static IN_SUBCLASS_REANCHOR: AtomicBool = AtomicBool::new(false);
    static PENDING_REANCHOR_TICKS: AtomicU32 = AtomicU32::new(0);
    static PENDING_BACKDROP_REFRESH: AtomicBool = AtomicBool::new(false);

    pub fn sync_anchor_atomics(offsets: &WindowOffsets) {
        let preset = PositionPreset::from_str(&offsets.position_preset);
        ANCHOR_PRESET.store(preset as u8, Ordering::Relaxed);
        ANCHOR_MARGIN_LEFT.store(offsets.margin_left, Ordering::Relaxed);
        ANCHOR_MARGIN_BOTTOM.store(offsets.margin_bottom, Ordering::Relaxed);
        ANCHOR_MARGIN_TOP.store(offsets.margin_top, Ordering::Relaxed);
    }

    pub fn current_preset() -> PositionPreset {
        PositionPreset::from_u8(ANCHOR_PRESET.load(Ordering::Relaxed))
    }

    pub fn take_pending_backdrop_refresh() -> bool {
        PENDING_BACKDROP_REFRESH.swap(false, Ordering::Relaxed)
    }

    pub fn dec_pending_reanchor_tick() -> bool {
        let mut cur = PENDING_REANCHOR_TICKS.load(Ordering::Relaxed);
        while cur > 0 {
            match PENDING_REANCHOR_TICKS.compare_exchange_weak(
                cur,
                cur - 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return true,
                Err(next) => cur = next,
            }
        }
        false
    }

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
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOACTIVATE
                    | SWP_NOSENDCHANGING
                    | SWP_NOOWNERZORDER,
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

        if !HOOK_ACTIVE.load(Ordering::Relaxed) || is_snip_active() {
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
                    SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_NOACTIVATE
                        | SWP_NOSENDCHANGING
                        | SWP_NOOWNERZORDER
                        | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// Subclass handler that:
    /// 1. Locks external `WM_WINDOWPOSCHANGING` layout passes to our saved target rect.
    /// 2. Immediately re-applies our exact `rcMonitor` + `Shell_TrayWnd` anchor + topmost Z-order
    ///    on `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE`, `WM_POWERBROADCAST` wake,
    ///    and Explorer's `TaskbarCreated` broadcast.
    unsafe extern "system" fn island_subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> LRESULT {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(island_subclass_proc), SUBCLASS_ID);
            SUBCLASS_INSTALLED.store(false, Ordering::Relaxed);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        if msg == WM_WINDOWPOSCHANGING && lparam != 0 && TARGET_VALID.load(Ordering::Relaxed) {
            let wp = &mut *(lparam as *mut WINDOWPOS);
            if (wp.flags & SWP_HIDEWINDOW) == 0 {
                let tx = TARGET_X.load(Ordering::Relaxed);
                let ty = TARGET_Y.load(Ordering::Relaxed);
                let tw = TARGET_W.load(Ordering::Relaxed);
                let th = TARGET_H.load(Ordering::Relaxed);
                if (wp.flags & SWP_NOMOVE) == 0 && (wp.x != tx || wp.y != ty) {
                    wp.x = tx;
                    wp.y = ty;
                }
                if (wp.flags & SWP_NOSIZE) == 0 && (wp.cx != tw || wp.cy != th) {
                    wp.cx = tw;
                    wp.cy = th;
                }
            }
        }

        if msg == WM_DPICHANGED {
            let new_dpi = (wparam & 0xFFFF) as u32;
            let new_scale = if new_dpi > 0 {
                new_dpi as f64 / 96.0
            } else {
                dpi_scale_for_hwnd(hwnd)
            };
            if let Some((tx, ty, tw, th)) = compute_target_rect_from_atomics(hwnd, Some(new_scale)) {
                TARGET_X.store(tx, Ordering::Relaxed);
                TARGET_Y.store(ty, Ordering::Relaxed);
                TARGET_W.store(tw, Ordering::Relaxed);
                TARGET_H.store(th, Ordering::Relaxed);
                TARGET_VALID.store(true, Ordering::Relaxed);
            }
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            if HOOK_ACTIVE.load(Ordering::Relaxed)
                && !IN_SUBCLASS_REANCHOR.swap(true, Ordering::Relaxed)
            {
                let _ = anchor_hwnd_from_atomics(hwnd, Some(new_scale), true);
                IN_SUBCLASS_REANCHOR.store(false, Ordering::Relaxed);
                PENDING_REANCHOR_TICKS.store(3, Ordering::Relaxed);
                PENDING_BACKDROP_REFRESH.store(true, Ordering::Relaxed);
            }
            return res;
        }

        let taskbar_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        let is_taskbar_created = taskbar_msg != 0 && msg == taskbar_msg;
        let is_display_change = msg == WM_DISPLAYCHANGE;
        let is_setting_change =
            msg == WM_SETTINGCHANGE && (wparam == SPI_SETWORKAREA as usize || wparam == 0);
        let is_power_wake = msg == WM_POWERBROADCAST
            && (wparam == PBT_APMRESUMEAUTOMATIC || wparam == PBT_APMRESUMESUSPEND);
        let is_power_status = msg == WM_POWERBROADCAST && wparam == PBT_APMPOWERSTATUSCHANGE;

        if is_power_status {
            PENDING_POWER_EVENT.store(true, Ordering::Relaxed);
        }

        if is_taskbar_created || is_display_change || is_setting_change || is_power_wake {
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            if HOOK_ACTIVE.load(Ordering::Relaxed)
                && !IN_SUBCLASS_REANCHOR.swap(true, Ordering::Relaxed)
            {
                let changed = anchor_hwnd_from_atomics(hwnd, None, true);
                IN_SUBCLASS_REANCHOR.store(false, Ordering::Relaxed);
                if is_taskbar_created || is_display_change || is_power_wake {
                    PENDING_REANCHOR_TICKS.store(4, Ordering::Relaxed);
                    PENDING_BACKDROP_REFRESH.store(true, Ordering::Relaxed);
                } else if changed {
                    PENDING_REANCHOR_TICKS.store(2, Ordering::Relaxed);
                    PENDING_BACKDROP_REFRESH.store(true, Ordering::Relaxed);
                }
            }
            return res;
        }

        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn install_window_subclass(hwnd: HWND) {
        if SUBCLASS_INSTALLED.swap(true, Ordering::Relaxed) {
            return;
        }
        unsafe {
            let msg_name = wide_str("TaskbarCreated");
            let msg_id = RegisterWindowMessageW(msg_name.as_ptr());
            if msg_id != 0 {
                TASKBAR_CREATED_MSG.store(msg_id, Ordering::Relaxed);
            }
            if SetWindowSubclass(hwnd, Some(island_subclass_proc), SUBCLASS_ID, 0) == 0 {
                SUBCLASS_INSTALLED.store(false, Ordering::Relaxed);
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
        show_as_tool_window_inner(window, offsets, focus, None);
    }

    pub fn show_as_tool_window_with_sync(
        window: &WebviewWindow,
        offsets: WindowOffsets,
        focus: bool,
        app: AppHandle,
        pill_mode: u8,
        volume_popover: VolumePopoverRect,
    ) {
        show_as_tool_window_inner(
            window,
            offsets,
            focus,
            Some((app, pill_mode, volume_popover)),
        );
    }

    fn show_as_tool_window_inner(
        window: &WebviewWindow,
        offsets: WindowOffsets,
        focus: bool,
        post_sync: Option<(AppHandle, u8, VolumePopoverRect)>,
    ) {
        sync_anchor_atomics(&offsets);
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Some(hwnd) = window_hwnd(&win) {
                install_window_subclass(hwnd);
                exclude_from_capture_sync(hwnd);
                apply_tool_window_style_sync(hwnd);
                anchor_window(&win, &offsets, true);
            }
            let _ = win.show();
            if let Some(hwnd) = window_hwnd(&win) {
                // Re-assert immediately after show so tao/Windows cannot restore a cached rect
                // or drop WS_EX_TOOLWINDOW / HWND_TOPMOST.
                apply_tool_window_style_sync(hwnd);
                exclude_from_capture_sync(hwnd);
                let _ = anchor_hwnd_from_atomics(hwnd, None, true);
            }
            if focus {
                let _ = win.set_focus();
            }
            if let Some((app, mode, pop)) = post_sync {
                let preset = PositionPreset::from_str(&offsets.position_preset);
                let (in_active, _) = hit_test_cursor(&win, mode, pop, false, preset);
                sync_click_through(&win, in_active || focus);
                let _ = app.emit("island-refresh-backdrop", ());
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

    fn dpi_scale_for_hwnd(hwnd: HWND) -> f64 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi > 0 {
            dpi as f64 / 96.0
        } else {
            1.0
        }
    }

    /// Reads the primary monitor's exact physical bounds strictly from `rcMonitor`
    /// (NEVER `rcWork` or `SPI_GETWORKAREA`, which shrink/shift during maximize, fullscreen,
    /// dock transitions, and Explorer startup).
    fn primary_monitor_rect(fallback_hwnd: Option<HWND>) -> Option<(isize, RECT)> {
        unsafe {
            let mut hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            if hmon.is_null() {
                if let Some(hwnd) = fallback_hwnd {
                    hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
                }
            }
            if hmon.is_null() {
                return None;
            }
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut info) == 0 {
                return None;
            }
            Some((hmon as isize, info.rcMonitor))
        }
    }

    /// Reads `Shell_TrayWnd`'s exact physical bottom-strip geometry from `GetWindowRect`
    /// relative to `rcMonitor.bottom`, returning `(gap_below_tray, tray_height, total_from_bottom)`.
    /// Falls back cleanly to `(0, 48 * scale, 48 * scale)` while Explorer is restarting,
    /// if the taskbar is auto-hidden, or if `Shell_TrayWnd` reports a bogus height on boot.
    fn taskbar_bounds_phys(mon: &RECT, scale: f64) -> (i32, i32, i32) {
        let fb_h = (48.0 * scale).round() as i32;
        let fallback = (0, fb_h, fb_h);
        let tray_class = wide_str("Shell_TrayWnd");
        unsafe {
            let tray = FindWindowW(tray_class.as_ptr(), std::ptr::null());
            if tray.is_null() {
                return fallback;
            }
            let mut tr: RECT = std::mem::zeroed();
            if GetWindowRect(tray, &mut tr) == 0 {
                return fallback;
            }
            // Reject invisible/uninitialized, off-monitor (auto-hidden), or non-bottom trays.
            let min_h = (20.0 * scale).round() as i32;
            let max_h = (120.0 * scale).round() as i32;
            let total_from_bottom = mon.bottom - tr.top;
            let tray_h = tr.bottom - tr.top;
            let gap_below = (mon.bottom - tr.bottom).max(0);
            let overlaps_x = tr.right > mon.left && tr.left < mon.right;
            let sits_at_bottom = tr.bottom <= mon.bottom + (12.0 * scale).round() as i32
                && tr.bottom >= mon.bottom - (16.0 * scale).round() as i32;
            if overlaps_x
                && sits_at_bottom
                && total_from_bottom >= min_h
                && total_from_bottom <= max_h
                && tray_h >= min_h
            {
                (gap_below, tray_h, total_from_bottom)
            } else {
                fallback
            }
        }
    }

    pub fn display_info(window: &WebviewWindow) -> DisplayInfo {
        let hwnd_opt = window_hwnd(window);
        let dpi_scale = hwnd_opt
            .map(|h| window_scale_factor(window, h))
            .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0));
        if let Some((_, mon)) = primary_monitor_rect(hwnd_opt) {
            let (_, _, total_phys) = taskbar_bounds_phys(&mon, dpi_scale);
            let taskbar_logical = (total_phys as f64 / dpi_scale).round() as i32;
            DisplayInfo {
                taskbar_height_px: taskbar_logical,
                dpi_scale,
                work_area_width: ((mon.right - mon.left) as f64 / dpi_scale).round() as i32,
                work_area_height: ((mon.bottom - mon.top) as f64 / dpi_scale).round() as i32,
            }
        } else {
            DisplayInfo {
                taskbar_height_px: 48,
                dpi_scale,
                work_area_width: 1920,
                work_area_height: 1080,
            }
        }
    }

    /// Computes exact `(x, y, win_w, win_h)` in physical pixels from `rcMonitor`,
    /// `Shell_TrayWnd` height (for bottom presets), DPI scale, and lock-free anchor atomics.
    /// Zero heap allocations.
    fn compute_target_rect(
        hwnd: HWND,
        preset: PositionPreset,
        margin_left: i32,
        margin_bottom: i32,
        margin_top: i32,
        scale_override: Option<f64>,
    ) -> Option<(i32, i32, i32, i32)> {
        let (_, mon) = primary_monitor_rect(Some(hwnd))?;
        let scale = scale_override.unwrap_or_else(|| dpi_scale_for_hwnd(hwnd));
        let bounds = MonitorBounds {
            left: mon.left,
            top: mon.top,
            right: mon.right,
            bottom: mon.bottom,
        };
        let tb = if preset.vert_align() == VertAlign::Bottom {
            taskbar_bounds_phys(&mon, scale)
        } else {
            (0, 0, 0)
        };
        Some(compute_target_rect_pure(
            bounds,
            preset,
            margin_left,
            margin_bottom,
            margin_top,
            scale,
            tb,
            ONBOARDING_ACTIVE.load(Ordering::Relaxed),
        ))
    }

    fn compute_target_rect_from_atomics(
        hwnd: HWND,
        scale_override: Option<f64>,
    ) -> Option<(i32, i32, i32, i32)> {
        compute_target_rect(
            hwnd,
            current_preset(),
            ANCHOR_MARGIN_LEFT.load(Ordering::Relaxed),
            ANCHOR_MARGIN_BOTTOM.load(Ordering::Relaxed),
            ANCHOR_MARGIN_TOP.load(Ordering::Relaxed),
            scale_override,
        )
    }

    /// Updates target-rect atomics and applies `SetWindowPos` with
    /// `SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_NOOWNERZORDER` so Windows cannot silently
    /// clamp the window above the taskbar. Returns `true` if the target rect changed.
    fn anchor_hwnd_from_atomics(
        hwnd: HWND,
        scale_override: Option<f64>,
        reassert_topmost: bool,
    ) -> bool {
        let Some((x, y, w, h)) = compute_target_rect_from_atomics(hwnd, scale_override) else {
            return false;
        };
        let prev_valid = TARGET_VALID.swap(true, Ordering::Relaxed);
        let prev_x = TARGET_X.swap(x, Ordering::Relaxed);
        let prev_y = TARGET_Y.swap(y, Ordering::Relaxed);
        let prev_w = TARGET_W.swap(w, Ordering::Relaxed);
        let prev_h = TARGET_H.swap(h, Ordering::Relaxed);
        let rect_changed = !prev_valid || prev_x != x || prev_y != y || prev_w != w || prev_h != h;

        unsafe {
            let (insert_after, flags) = if reassert_topmost {
                (
                    HWND_TOPMOST,
                    SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_NOOWNERZORDER,
                )
            } else {
                (
                    std::ptr::null_mut(),
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING | SWP_NOOWNERZORDER,
                )
            };
            SetWindowPos(hwnd, insert_after, x, y, w, h, flags);
        }
        rect_changed
    }

    /// Zero-allocation drift guard: reads live `GetWindowRect(hwnd)`, `WS_EX_TOPMOST`, and
    /// `Shell_TrayWnd` Z-order, comparing strictly against the computed `rcMonitor` target rect.
    /// ONLY calls `SetWindowPos` if X, Y, width, height, or topmost Z-order drifted (even by 1px).
    /// Zero window hide, zero backdrop flash. Returns `true` if a rect correction was needed.
    pub fn drift_guard_check(hwnd: HWND) -> bool {
        let Some((tx, ty, tw, th)) = compute_target_rect_from_atomics(hwnd, None) else {
            return false;
        };
        let prev_x = TARGET_X.swap(tx, Ordering::Relaxed);
        let prev_y = TARGET_Y.swap(ty, Ordering::Relaxed);
        let prev_w = TARGET_W.swap(tw, Ordering::Relaxed);
        let prev_h = TARGET_H.swap(th, Ordering::Relaxed);
        let target_changed =
            !TARGET_VALID.swap(true, Ordering::Relaxed) || prev_x != tx || prev_y != ty || prev_w != tw || prev_h != th;

        unsafe {
            let mut cur: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut cur) == 0 {
                return false;
            }
            let rect_drifted = cur.left != tx
                || cur.top != ty
                || (cur.right - cur.left) != tw
                || (cur.bottom - cur.top) != th;
            let is_topmost = (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST as i32) != 0;
            let behind_tray = is_behind_taskbar(hwnd);

            if rect_drifted {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    tx,
                    ty,
                    tw,
                    th,
                    SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_NOOWNERZORDER,
                );
                return target_changed;
            }
            if !is_topmost || behind_tray {
                reassert_topmost(hwnd);
            }
        }
        false
    }

    pub fn anchor_window(
        window: &WebviewWindow,
        offsets: &WindowOffsets,
        reassert_topmost: bool,
    ) {
        sync_anchor_atomics(offsets);
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        let scale = window_scale_factor(window, hwnd);
        let _ = anchor_hwnd_from_atomics(hwnd, Some(scale), reassert_topmost);
    }

    /// Computes the exact physical screen rect of a pill/panel element anchored inside the
    /// native window according to `preset`. Shared by hit-testing and backdrop strip capture.
    fn element_rect_phys(
        win_rect: &RECT,
        preset: PositionPreset,
        elem_w: f64,
        elem_h: f64,
        scale: f64,
    ) -> RECT {
        let w = (elem_w * scale).round() as i32;
        let h = (elem_h * scale).round() as i32;
        let pad_edge = (PAD_EDGE * scale).round() as i32;
        let pad_vert = (PAD_VERT_EDGE * scale).round() as i32;

        let (left, right) = match preset.horiz_align() {
            HorizAlign::Left => {
                let l = win_rect.left + pad_edge;
                (l, l + w)
            }
            HorizAlign::Right => {
                let r = win_rect.right - pad_edge;
                (r - w, r)
            }
            HorizAlign::Center => {
                let win_w = win_rect.right - win_rect.left;
                let l = win_rect.left + (win_w - w) / 2;
                (l, l + w)
            }
        };

        let (top, bottom) = match preset.vert_align() {
            VertAlign::Bottom => {
                let b = win_rect.bottom - pad_vert;
                (b - h, b)
            }
            VertAlign::Top => {
                let t = win_rect.top + pad_vert;
                (t, t + h)
            }
            VertAlign::Middle => {
                let win_h = win_rect.bottom - win_rect.top;
                let t = win_rect.top + (win_h - h) / 2;
                (t, t + h)
            }
        };

        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Returns `(in_active, in_window)` using strictly physical screen pixels for both
    /// `GetCursorPos` and `GetWindowRect` + live `GetDpiForWindow` scaling across all 7
    /// placement presets.
    /// While `GetAsyncKeyState(VK_LBUTTON) < 0` (possible file drag), widens the collapsed
    /// pill hit-test padding to `+14px` so `WS_EX_TRANSPARENT` clears before the cursor
    /// hits the pill edge and OLE Drag-and-Drop fires `enter` on the first try.
    /// While `drag_active` is true, covers the full expanded `540×275` card with generous
    /// padding so dropping anywhere inside succeeds reliably.
    pub fn hit_test_cursor(
        window: &WebviewWindow,
        mode: u8,
        vol_popover: VolumePopoverRect,
        drag_active: bool,
        preset: PositionPreset,
    ) -> (bool, bool) {
        if ONBOARDING_ACTIVE.load(Ordering::Relaxed) {
            return (true, true);
        }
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
                let d_pad = (14.0 * scale).round() as i32;
                let base = element_rect_phys(&rect, preset, PANEL_WIDTH, PANEL_HEIGHT, scale);
                let left = (base.left - d_pad).max(rect.left);
                let right = (base.right + d_pad).min(rect.right);
                let top = (base.top - d_pad).max(rect.top);
                let bottom = (base.bottom + d_pad).min(rect.bottom);
                let in_drop =
                    cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom;
                return (in_drop, true);
            }

            let collapsed_pad = if lbutton_down { 14.0 } else { 6.0 };
            let (active_w, active_h, pad_x, pad_top, pad_bot) = match mode {
                MODE_EXPANDED_CALENDAR => (CALENDAR_PANEL_WIDTH, CALENDAR_PANEL_HEIGHT, 6.0, 6.0, 6.0),
                MODE_EXPANDED => (PANEL_WIDTH, PANEL_HEIGHT, 6.0, 6.0, 6.0),
                MODE_MEDIA_PILL => (MEDIA_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                MODE_REMINDER_PILL => (REMINDER_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                MODE_ACTIVE_PILL => (ACTIVE_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                MODE_WIDGET_EVENT_PILL => (WIDGET_EVENT_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                MODE_WIDGET_PILL => (WIDGET_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
                _ => (IDLE_PILL_WIDTH, PILL_HEIGHT, collapsed_pad, collapsed_pad, collapsed_pad),
            };

            let base = element_rect_phys(&rect, preset, active_w, active_h, scale);
            let left = base.left - (pad_x * scale).round() as i32;
            let right = base.right + (pad_x * scale).round() as i32;
            let top = base.top - (pad_top * scale).round() as i32;
            let bottom = base.bottom + (pad_bot * scale).round() as i32;

            let in_pill =
                cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom;

            let in_popover = if vol_popover.open {
                let p_pad = 10.0;
                let pill_r = element_rect_phys(&rect, preset, MEDIA_PILL_WIDTH, PILL_HEIGHT, scale);
                let p_left = pill_r.left + ((vol_popover.x_offset - p_pad) * scale).round() as i32;
                let p_right = pill_r.left
                    + ((vol_popover.x_offset + vol_popover.width + p_pad) * scale).round() as i32;
                let (p_top, p_bottom) = if preset.expands_downward() {
                    // Top presets drop the volume slider downward with a bridge up into the pill.
                    (
                        pill_r.bottom - (10.0 * scale).round() as i32,
                        pill_r.bottom + ((vol_popover.height + p_pad) * scale).round() as i32,
                    )
                } else {
                    // Bottom & Side presets extend upward with a bridge down into the pill.
                    (
                        pill_r.top - ((vol_popover.height + p_pad) * scale).round() as i32,
                        pill_r.top + (10.0 * scale).round() as i32,
                    )
                };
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
                    SetBrushOrgEx(small_dc, 0, 0, std::ptr::null_mut());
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

    /// Captures ONLY the horizontal collapsed-pill strip (420x44 logical px) anchored to
    /// whichever of the 7 screen positions is active. Downscaled 6x-8x to a ~1-2 KB JPEG so
    /// it can stay permanently cached for blink-free idle <-> active <-> media width morphing.
    pub fn capture_pill_strip_backdrop(
        window: &WebviewWindow,
        preset: PositionPreset,
    ) -> Option<String> {
        let hwnd = window_hwnd(window)?;
        let scale = window_scale_factor(window, hwnd);
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return None;
            }
            let strip = element_rect_phys(
                &rect,
                preset,
                PILL_BACKDROP_STRIP_WIDTH,
                PILL_BACKDROP_STRIP_HEIGHT,
                scale,
            );
            capture_rect_as_jpeg_data_url(
                strip.left,
                strip.top,
                strip.right - strip.left,
                strip.bottom - strip.top,
                120.0,
                56,
                8,
            )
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

            // Multi-monitor friendly: only hide when the fullscreen app sits on the
            // exact same monitor the pill is anchored to.
            let Some((pill_hmon, pill_rect)) = primary_monitor_rect(Some(our_hwnd_raw as HWND)) else {
                return false;
            };
            let fg_hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            if fg_hmon as isize != pill_hmon {
                return false;
            }

            let mut fg_rect: RECT = std::mem::zeroed();
            if GetWindowRect(fg, &mut fg_rect) == 0 {
                return false;
            }

            let covers_monitor = fg_rect.left <= pill_rect.left + 1
                && fg_rect.top <= pill_rect.top + 1
                && fg_rect.right >= pill_rect.right - 1
                && fg_rect.bottom >= pill_rect.bottom - 1;

            let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
            if SHQueryUserNotificationState(&mut state) == 0 {
                if (state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
                    || state == QUNS_BUSY)
                    && covers_monitor
                {
                    return true;
                }
            }

            if !covers_monitor {
                return false;
            }

            // Ignore standard maximized windows (including auto-hidden taskbar setups where
            // maximized DWM frames slightly extend past rcMonitor).
            if IsZoomed(fg) != 0 {
                return false;
            }

            let style = GetWindowLongW(fg, GWL_STYLE) as u32;
            let has_caption_frame = (style & WS_CAPTION) == WS_CAPTION && (style & WS_THICKFRAME) != 0;
            if has_caption_frame {
                let oversized = fg_rect.left < pill_rect.left
                    && fg_rect.top < pill_rect.top
                    && fg_rect.right > pill_rect.right
                    && fg_rect.bottom > pill_rect.bottom;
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
    let start_onboarding = state.onboarding_active.load(Ordering::Relaxed);

    #[cfg(target_os = "windows")]
    {
        win32::set_onboarding_atomic(start_onboarding);
        win32::sync_anchor_atomics(&offsets);
        if let Some(hwnd) = win32::window_hwnd(&window) {
            state.hwnd_raw.store(hwnd as usize, Ordering::Relaxed);
            win32::set_hook_target(hwnd as usize, false);
        }
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Some(hwnd) = win32::window_hwnd(&win) {
                win32::install_window_subclass(hwnd);
                win32::exclude_from_capture_sync(hwnd);
                win32::apply_tool_window_style_sync(hwnd);
            }
            win32::anchor_window(&win, &offsets, true);
        });
        win32::start_zorder_event_hook();
        let _ = win32::read_power_status();
    }

    let _ = window.set_ignore_cursor_events(!start_onboarding);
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
                let check_fg = |app_h: &AppHandle| {
                    let (provider, custom_name) = {
                        let st = app_h.state::<WindowController>();
                        let cfg = st.config.lock().unwrap();
                        (cfg.ai_provider.clone(), cfg.custom_ai_name.clone())
                    };
                    if let Some(is_ai) =
                        crate::launcher::check_foreground_ai(&provider, &custom_name)
                    {
                        let label = ai_provider_display_name(&provider, &custom_name);
                        crate::activity::update_gemini_active(app_h, is_ai, &label);
                    }
                };
                // Initial check
                check_fg(&fg_app);
                while fg_rx.recv().is_ok() {
                    // Coalesce bursty title-change events.
                    thread::sleep(Duration::from_millis(60));
                    while fg_rx.try_recv().is_ok() {}
                    check_fg(&fg_app);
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
                if win32::take_pending_power_event() {
                    let ps = win32::read_power_status();
                    let _ = hit_app.emit("power-status-changed", ps);
                }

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
                    let preset = win32::current_preset();
                    let (in_active, in_window) =
                        win32::hit_test_cursor(&window, mode, pop, is_drag, preset);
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
            let mut ready_ticks: u64 = 0;
            let mut system_is_idle = false;
            loop {
                thread::sleep(Duration::from_millis(400));

                let is_ready = fs_ready.load(Ordering::Relaxed);
                let is_user_hidden = fs_user_hidden.load(Ordering::Relaxed);

                if !is_ready {
                    #[cfg(target_os = "windows")]
                    win32::set_hook_active(false);
                    continue;
                }

                ready_ticks = ready_ticks.saturating_add(1);

                // Lightweight idle sleep/wake check via Win32 GetLastInputInfo:
                // every ~10s (25 ticks) while awake, every ~1.2s (3 ticks) while asleep for instant wake.
                #[cfg(target_os = "windows")]
                {
                    let should_check_idle = if system_is_idle {
                        ready_ticks % 3 == 0
                    } else {
                        ready_ticks % 25 == 0
                    };
                    if should_check_idle && !fs_hidden.load(Ordering::Relaxed) {
                        let idle_secs = win32::read_system_idle_secs();
                        let next_idle = idle_secs >= 600;
                        if next_idle != system_is_idle {
                            system_is_idle = next_idle;
                            let _ = fs_app.emit("system-idle-changed", next_idle);
                        }
                    }
                }
                #[cfg(not(target_os = "windows"))]
                let _ = system_is_idle;

                #[cfg(target_os = "windows")]
                {
                    if win32::is_snip_active() {
                        win32::set_hook_active(false);
                        continue;
                    }
                    let is_onboarding = win32::is_onboarding_atomic();
                    let auto_hide_enabled = FULLSCREEN_AUTO_HIDE_ENABLED.load(Ordering::Relaxed);
                    // Poll native Win32 fullscreen state every 800ms (2 ticks) for near-zero CPU,
                    // or immediately clear if the user turned auto-hide off.
                    let is_fs = if is_onboarding || !auto_hide_enabled {
                        false
                    } else if ready_ticks == 1 || ready_ticks % 2 == 0 {
                        win32::is_foreground_fullscreen(hwnd_raw.load(Ordering::Relaxed))
                    } else {
                        fs_hidden.load(Ordering::Relaxed)
                    };
                    let was_fs = fs_hidden.swap(is_fs, Ordering::Relaxed);

                    let should_be_visible = !is_fs && !is_user_hidden;
                    win32::set_hook_active(should_be_visible);

                    if let Some(window) = fs_app.get_webview_window("main") {
                        if is_fs != was_fs {
                            crate::hotkeys::set_fullscreen_suspended(is_fs);
                            if is_fs {
                                let wc = fs_app.state::<WindowController>();
                                fs_expanded.store(false, Ordering::Relaxed);
                                fs_pill_mode.store(MODE_IDLE, Ordering::Relaxed);
                                wc.drag_active.store(false, Ordering::Relaxed);
                                *wc.volume_popover.lock().unwrap() = VolumePopoverRect::default();
                                apply_memory_usage_level(&window, &wc, true);
                                let _ = fs_app.emit("island-force-collapse", ());
                                let _ = fs_app.emit("island-fullscreen-changed", true);
                                let _ = window.hide();
                            } else {
                                let _ = fs_app.emit("island-fullscreen-changed", false);
                                if !is_user_hidden {
                                    let wc = fs_app.state::<WindowController>();
                                    let offsets = wc.config.lock().unwrap().offsets();
                                    let pop = *wc.volume_popover.lock().unwrap();
                                    win32::show_as_tool_window_with_sync(
                                        &window,
                                        offsets,
                                        false,
                                        fs_app.clone(),
                                        fs_pill_mode.load(Ordering::Relaxed),
                                        pop,
                                    );
                                }
                            }
                        } else if should_be_visible {
                            win32::ensure_tool_window_style(&window);

                            // Cold-startup staged re-anchor checks at ~0.8s, ~2.8s, and ~6s so the pill
                            // locks cleanly even if Explorer/DPI initializes after launch.
                            let is_cold_start_check =
                                ready_ticks == 2 || ready_ticks == 7 || ready_ticks == 15;
                            let pending_event_check = win32::dec_pending_reanchor_tick();
                            // Lightweight zero-allocation drift guard every ~1.6s when visible.
                            let periodic_drift_check = ready_ticks % 4 == 0;

                            if is_cold_start_check || pending_event_check || periodic_drift_check {
                                if let Some(hwnd) = win32::window_hwnd(&window) {
                                    let changed = win32::drift_guard_check(hwnd);
                                    if (is_cold_start_check && changed)
                                        || win32::take_pending_backdrop_refresh()
                                    {
                                        let _ = fs_app.emit("island-refresh-backdrop", ());
                                    }
                                }
                            } else if win32::take_pending_backdrop_refresh() {
                                let _ = fs_app.emit("island-refresh-backdrop", ());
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
                        ready_ticks,
                    );
                }
            }
        })
        .ok();
}

pub fn is_snip_active_public() -> bool {
    #[cfg(target_os = "windows")]
    {
        return win32::is_snip_active();
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn ensure_visible_for_hotkey(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<WindowController>();
    let was_user_hidden = state.user_hidden.swap(false, Ordering::Relaxed);
    if was_user_hidden && !state.fullscreen_hidden.load(Ordering::Relaxed) {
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
}

pub fn hide_pill_for_snip(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    {
        win32::set_snip_active(true);
        win32::set_hook_active(false);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

pub fn restore_pill_after_snip(app: &AppHandle, expand_to_tray: bool) {
    let Some(window) = app.get_webview_window("main") else {
        #[cfg(target_os = "windows")]
        win32::set_snip_active(false);
        return;
    };
    let state = app.state::<WindowController>();
    let user_hidden = state.user_hidden.load(Ordering::Relaxed);
    let fs_hidden = state.fullscreen_hidden.load(Ordering::Relaxed);

    if expand_to_tray {
        state.user_hidden.store(false, Ordering::Relaxed);
        state.expanded.store(true, Ordering::Relaxed);
        state.pill_mode.store(MODE_EXPANDED, Ordering::Relaxed);
    }

    let offsets = state.config.lock().unwrap().offsets();
    #[cfg(target_os = "windows")]
    {
        win32::set_snip_active(false);
        if expand_to_tray || (!user_hidden && !fs_hidden) {
            let pop = *state.volume_popover.lock().unwrap();
            let mode = state.pill_mode.load(Ordering::Relaxed);
            win32::set_hook_active(true);
            win32::show_as_tool_window_with_sync(
                &window,
                offsets,
                expand_to_tray,
                app.clone(),
                mode,
                pop,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (offsets, user_hidden, fs_hidden);
        if expand_to_tray || (!user_hidden && !fs_hidden) {
            let _ = window.show();
            if expand_to_tray {
                let _ = window.set_focus();
            }
        }
        let _ = app.emit("island-refresh-backdrop", ());
    }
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
        *state.volume_popover.lock().unwrap() = VolumePopoverRect::default();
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
pub fn capture_backdrop(
    window: WebviewWindow,
    state: State<'_, WindowController>,
) -> Option<String> {
    if state.fullscreen_hidden.load(Ordering::Relaxed)
        || state.user_hidden.load(Ordering::Relaxed)
        || is_snip_active_public()
    {
        return None;
    }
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
    if state.fullscreen_hidden.load(Ordering::Relaxed)
        || state.user_hidden.load(Ordering::Relaxed)
        || is_snip_active_public()
    {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let preset = PositionPreset::from_str(&state.config.lock().unwrap().position_preset);
        return win32::capture_pill_strip_backdrop(&window, preset);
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
    let start_onboarding = state.onboarding_active.load(Ordering::Relaxed);
    if !state.user_hidden.load(Ordering::Relaxed)
        && !state.fullscreen_hidden.load(Ordering::Relaxed)
    {
        #[cfg(target_os = "windows")]
        {
            win32::set_onboarding_atomic(start_onboarding);
            win32::show_as_tool_window(&window, offsets, start_onboarding);
            win32::set_hook_active(true);
            if start_onboarding {
                win32::sync_click_through(&window, true);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = offsets;
            let _ = window.show();
            if start_onboarding {
                let _ = window.set_focus();
            }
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
            let preset = win32::current_preset();
            let (in_active, _) = win32::hit_test_cursor(&window, mode, pop, false, preset);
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
        "reminder_pill" => MODE_REMINDER_PILL,
        "active_pill" => MODE_ACTIVE_PILL,
        "widget_event_pill" => MODE_WIDGET_EVENT_PILL,
        "widget_pill" => MODE_WIDGET_PILL,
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
            let preset = win32::current_preset();
            let (in_active, _) = win32::hit_test_cursor(&window, code, pop, false, preset);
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
    margin_top: Option<i32>,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) -> WindowOffsets {
    let updated = {
        let mut cfg = state.config.lock().unwrap();
        cfg.margin_left = margin_left.clamp(0, 400);
        cfg.margin_bottom = margin_bottom.clamp(0, 300);
        if let Some(top) = margin_top {
            cfg.margin_top = top.clamp(0, 300);
        }
        if let Some(preset) = position_preset {
            cfg.position_preset = normalize_position_preset(&preset);
        }
        save_config(&cfg);
        cfg.offsets()
    };
    #[cfg(target_os = "windows")]
    {
        if win32::is_onboarding_atomic() {
            win32::sync_anchor_atomics(&updated);
        } else {
            win32::anchor_window(&window, &updated, true);
        }
    }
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
        cfg.margin_top = DEFAULT_MARGIN_TOP;
        cfg.position_preset = default_position_preset();
        save_config(&cfg);
        cfg.offsets()
    };
    #[cfg(target_os = "windows")]
    win32::anchor_window(&window, &defaults, true);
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
    ai_provider: Option<String>,
    custom_ai_name: Option<String>,
    custom_ai_url: Option<String>,
    workspace_tool: Option<String>,
    custom_tool_name: Option<String>,
    custom_tool_target: Option<String>,
    glass_preset: Option<String>,
    blur_strength: Option<u32>,
    glass_opacity: Option<u32>,
    cursor_sheen_enabled: Option<bool>,
    adaptive_album_glow: Option<bool>,
    idle_sleep_enabled: Option<bool>,
    collapsed_widget: Option<String>,
    fullscreen_auto_hide: Option<bool>,
    auto_check_updates: Option<bool>,
    hotkeys: Option<crate::hotkeys::HotkeysConfig>,
    state: State<'_, WindowController>,
) -> AppPreferences {
    let mut hotkeys_dirty = false;
    let prefs = {
        let mut cfg = state.config.lock().unwrap();
        if let Some(browser) = preferred_browser {
            cfg.preferred_browser = normalize_browser_pref(&browser);
        }
        if let Some(tool) = workspace_tool {
            cfg.workspace_tool = normalize_workspace_tool(&tool);
            cfg.show_antigravity_tab = cfg.workspace_tool != "hidden";
        } else if let Some(show_ag) = show_antigravity_tab {
            cfg.show_antigravity_tab = show_ag;
            if !show_ag {
                cfg.workspace_tool = "hidden".to_string();
            } else if cfg.workspace_tool == "hidden" {
                cfg.workspace_tool = "antigravity".to_string();
            }
        }
        if let Some(ai) = ai_provider {
            cfg.ai_provider = normalize_ai_provider(&ai);
        }
        if let Some(name) = custom_ai_name {
            cfg.custom_ai_name = name.trim().to_string();
        }
        if let Some(url) = custom_ai_url {
            cfg.custom_ai_url = url.trim().to_string();
        }
        if let Some(name) = custom_tool_name {
            cfg.custom_tool_name = name.trim().to_string();
        }
        if let Some(target) = custom_tool_target {
            cfg.custom_tool_target = target.trim().to_string();
        }
        if let Some(preset) = glass_preset {
            cfg.glass_preset = normalize_glass_preset(&preset);
        }
        if let Some(blur) = blur_strength {
            cfg.blur_strength = blur.clamp(0, 32);
        }
        if let Some(opacity) = glass_opacity {
            cfg.glass_opacity = opacity.clamp(10, 90);
        }
        if let Some(sheen) = cursor_sheen_enabled {
            cfg.cursor_sheen_enabled = sheen;
        }
        if let Some(glow) = adaptive_album_glow {
            cfg.adaptive_album_glow = glow;
        }
        if let Some(sleep) = idle_sleep_enabled {
            cfg.idle_sleep_enabled = sleep;
        }
        if let Some(widget) = collapsed_widget {
            cfg.collapsed_widget = normalize_collapsed_widget(&widget);
        }
        if let Some(auto_hide) = fullscreen_auto_hide {
            cfg.fullscreen_auto_hide = auto_hide;
            sync_fullscreen_auto_hide_atomic(auto_hide);
            hotkeys_dirty = true;
        }
        if let Some(auto_upd) = auto_check_updates {
            cfg.auto_check_updates = auto_upd;
            sync_auto_check_updates_atomic(auto_upd);
        }
        if let Some(hk) = hotkeys {
            cfg.hotkeys = hk.normalized();
            hotkeys_dirty = true;
        }
        sync_workspace_tool_atomic(&cfg.workspace_tool);
        save_config(&cfg);
        cfg.preferences()
    };
    if hotkeys_dirty {
        crate::hotkeys::sync_hotkeys();
    }
    prefs
}

#[tauri::command]
pub fn get_onboarding_active(state: State<'_, WindowController>) -> bool {
    state.onboarding_active.load(Ordering::Relaxed)
}

fn apply_onboarding_mode(
    active: bool,
    app: &AppHandle,
    window: &WebviewWindow,
    state: &WindowController,
) {
    state.onboarding_active.store(active, Ordering::SeqCst);
    state.user_hidden.store(false, Ordering::Relaxed);
    let offsets = state.config.lock().unwrap().offsets();

    #[cfg(target_os = "windows")]
    {
        win32::set_onboarding_atomic(active);
        win32::sync_anchor_atomics(&offsets);
        if active {
            apply_memory_usage_level(window, state, false);
            state.expanded.store(false, Ordering::Relaxed);
            state.pill_mode.store(MODE_IDLE, Ordering::Relaxed);
            win32::sync_click_through(window, true);
            win32::show_as_tool_window(window, offsets, true);
            win32::set_hook_active(true);
        } else {
            state.expanded.store(false, Ordering::Relaxed);
            state.pill_mode.store(MODE_IDLE, Ordering::Relaxed);
            *state.volume_popover.lock().unwrap() = VolumePopoverRect::default();
            win32::anchor_window(window, &offsets, true);
            let preset = PositionPreset::from_str(&offsets.position_preset);
            let (in_active, _) =
                win32::hit_test_cursor(window, MODE_IDLE, VolumePopoverRect::default(), false, preset);
            win32::sync_click_through(window, in_active);
            win32::set_hook_active(true);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (offsets, state);
        if active {
            let _ = window.set_ignore_cursor_events(false);
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    let _ = app.emit("island-refresh-backdrop", ());
}

#[tauri::command]
pub fn set_onboarding_active(
    active: bool,
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    apply_onboarding_mode(active, &app, &window, &state);
}

#[tauri::command]
pub fn complete_onboarding(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, WindowController>,
) {
    {
        let mut cfg = state.config.lock().unwrap();
        if !cfg.onboarding_completed {
            cfg.onboarding_completed = true;
            save_config(&cfg);
        }
    }
    apply_onboarding_mode(false, &app, &window, &state);
}

#[cfg(target_os = "windows")]
const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const AUTOSTART_VALUE_NAME: &str = "Gemini Island";

#[tauri::command]
pub fn get_autostart_enabled() -> bool {
    if crate::is_demo_mode() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ,
        };
        let subkey: Vec<u16> = OsStr::new(AUTOSTART_RUN_SUBKEY)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let name: Vec<u16> = OsStr::new(AUTOSTART_VALUE_NAME)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut size: u32 = 0;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        rc == 0 && size > 2
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[tauri::command]
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    if crate::is_demo_mode() {
        return Ok(enabled);
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        };
        let subkey: Vec<u16> = OsStr::new(AUTOSTART_RUN_SUBKEY)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let name: Vec<u16> = OsStr::new(AUTOSTART_VALUE_NAME)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut hkey: HKEY = std::ptr::null_mut();
        let open_rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if open_rc != 0 || hkey.is_null() {
            return Err(format!("Registry open failed ({open_rc})"));
        }

        let res = if enabled {
            match std::env::current_exe() {
                Ok(exe) => {
                    let quoted = format!("\"{}\"", exe.display());
                    let data: Vec<u16> = OsStr::new(&quoted)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    let byte_len = (data.len() * std::mem::size_of::<u16>()) as u32;
                    let rc = unsafe {
                        RegSetValueExW(
                            hkey,
                            name.as_ptr(),
                            0,
                            REG_SZ,
                            data.as_ptr() as *const u8,
                            byte_len,
                        )
                    };
                    if rc == 0 {
                        Ok(true)
                    } else {
                        Err(format!("Failed to write startup entry ({rc})"))
                    }
                }
                Err(e) => Err(format!("Failed to resolve executable path: {e}")),
            }
        } else {
            // ERROR_FILE_NOT_FOUND == 2 means already disabled.
            let rc = unsafe { RegDeleteValueW(hkey, name.as_ptr()) };
            if rc == 0 || rc == 2 {
                Ok(false)
            } else {
                Err(format!("Failed to remove startup entry ({rc})"))
            }
        };

        unsafe {
            RegCloseKey(hkey);
        }
        res
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(enabled)
    }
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

#[tauri::command]
pub fn get_power_status() -> PowerStatus {
    #[cfg(target_os = "windows")]
    {
        return win32::read_power_status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        PowerStatus {
            on_ac: true,
            battery_percent: None,
            has_battery: false,
            just_plugged_in: false,
        }
    }
}

#[tauri::command]
pub fn get_system_idle_secs() -> u32 {
    #[cfg(target_os = "windows")]
    {
        return win32::read_system_idle_secs();
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_all_seven_placements_from_rc_monitor_across_dpis() {
        let presets = [
            PositionPreset::BottomLeft,
            PositionPreset::BottomRight,
            PositionPreset::TopLeft,
            PositionPreset::TopMiddle,
            PositionPreset::TopRight,
            PositionPreset::LeftSide,
            PositionPreset::RightSide,
        ];
        for (mon, scales) in [
            (
                MonitorBounds { left: 0, top: 0, right: 1920, bottom: 1080 },
                &[1.0, 1.25, 1.5, 2.0][..],
            ),
            (
                MonitorBounds { left: -1920, top: 0, right: 0, bottom: 1080 },
                &[1.0, 1.5][..],
            ),
        ] {
            for &scale in scales {
                let win_w = (WINDOW_WIDTH * scale).round() as i32;
                let win_h = (WINDOW_HEIGHT * scale).round() as i32;
                let pad_edge = (PAD_EDGE * scale).round() as i32;
                let pad_vert = (PAD_VERT_EDGE * scale).round() as i32;
                let pill_h = (PILL_HEIGHT * scale).round() as i32;
                let tray_h = (48.0 * scale).round() as i32;
                let tb = (0, tray_h, tray_h);

                for preset in presets {
                    let (x, y, w, h) = compute_target_rect_pure(
                        mon,
                        preset,
                        DEFAULT_MARGIN_LEFT,
                        DEFAULT_MARGIN_BOTTOM,
                        DEFAULT_MARGIN_TOP,
                        scale,
                        tb,
                        false,
                    );
                    assert_eq!((w, h), (win_w, win_h));
                    match preset {
                        PositionPreset::BottomLeft => {
                            assert_eq!(x, mon.left + (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 - pad_edge);
                            assert_eq!(y + h - pad_vert, mon.bottom - ((tray_h - pill_h) / 2).max(0));
                        }
                        PositionPreset::BottomRight => {
                            assert_eq!(x + w, mon.right - (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 + pad_edge);
                            assert_eq!(y + h - pad_vert, mon.bottom - ((tray_h - pill_h) / 2).max(0));
                        }
                        PositionPreset::TopLeft => {
                            assert_eq!(x, mon.left + (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 - pad_edge);
                            assert_eq!(y, mon.top + (DEFAULT_MARGIN_TOP as f64 * scale).round() as i32 - pad_vert);
                        }
                        PositionPreset::TopMiddle => {
                            assert_eq!(x, mon.left + ((mon.right - mon.left) - win_w) / 2);
                            assert_eq!(y, mon.top + (DEFAULT_MARGIN_TOP as f64 * scale).round() as i32 - pad_vert);
                        }
                        PositionPreset::TopRight => {
                            assert_eq!(x + w, mon.right - (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 + pad_edge);
                            assert_eq!(y, mon.top + (DEFAULT_MARGIN_TOP as f64 * scale).round() as i32 - pad_vert);
                        }
                        PositionPreset::LeftSide => {
                            assert_eq!(x, mon.left + (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 - pad_edge);
                            assert_eq!(y, mon.top + ((mon.bottom - mon.top) - win_h) / 2);
                        }
                        PositionPreset::RightSide => {
                            assert_eq!(x + w, mon.right - (DEFAULT_MARGIN_LEFT as f64 * scale).round() as i32 + pad_edge);
                            assert_eq!(y, mon.top + ((mon.bottom - mon.top) - win_h) / 2);
                        }
                    }
                }
            }
        }

        // Onboarding centers on rcMonitor regardless of preset.
        let mon = MonitorBounds { left: 0, top: 0, right: 2560, bottom: 1440 };
        let (ox, oy, ow, oh) = compute_target_rect_pure(mon, PositionPreset::TopRight, 12, 4, 8, 1.0, (0, 48, 48), true);
        assert_eq!((ow, oh), (ONBOARDING_WINDOW_WIDTH as i32, ONBOARDING_WINDOW_HEIGHT as i32));
        assert_eq!(ox, (2560 - ow) / 2);
        assert_eq!(oy, (1440 - oh) / 2);
    }

    #[test]
    fn clamps_custom_bottom_margin_strictly_inside_taskbar_strip() {
        let mon = MonitorBounds { left: 0, top: 0, right: 1920, bottom: 1080 };
        let tb = (0, 48, 48);
        let (_, y, _, h) = compute_target_rect_pure(mon, PositionPreset::BottomLeft, 12, 200, 8, 1.0, tb, false);
        let pill_bottom_from_mon = mon.bottom - (y + h - PAD_VERT_EDGE as i32);
        assert_eq!(pill_bottom_from_mon, 48 - PILL_HEIGHT as i32);
    }

    #[test]
    fn position_preset_aliases_and_fallback() {
        assert_eq!(PositionPreset::from_str("top-center"), PositionPreset::TopMiddle);
        assert_eq!(PositionPreset::from_str("middle-left"), PositionPreset::LeftSide);
        assert_eq!(PositionPreset::from_str("middle-right"), PositionPreset::RightSide);
        assert_eq!(PositionPreset::from_str("unknown"), PositionPreset::BottomLeft);
    }
}
