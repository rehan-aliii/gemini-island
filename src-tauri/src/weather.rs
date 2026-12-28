//! Multi-provider Rust weather backend with zero API keys and automatic failover.
//!
//! Priority:
//!   1. US coordinates: NOAA / National Weather Service (`api.weather.gov`)
//!      with per-location cached grid URLs (`forecast` / `forecastHourly`).
//!   2. Outside US & Fallback #1: MET Norway (`api.met.no`).
//!   3. Fallback #2: Open-Meteo (`api.open-meteo.com`).
//!   4. Offline fallback: `%APPDATA%\gemini-island\weather_cache.json` (`isCached: true`).
//!
//! Location search:
//!   1. OpenStreetMap Nominatim (`nominatim.openstreetmap.org`).
//!   2. Fallback: Open-Meteo Geocoding (`geocoding-api.open-meteo.com`).
//!
//! All network calls run strictly inside Rust with a clean custom User-Agent
//! and 8-second timeout so WebView2 CSP and low-RAM browser flags can never block weather.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::State;

const USER_AGENT: &str = "GeminiIsland/1.0 (Windows Desktop Utility)";
const REQUEST_TIMEOUT_SECS: u64 = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherLocation {
    pub name: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

impl WeatherLocation {
    pub fn key(&self) -> String {
        format!("{:.3},{:.3}", self.lat, self.lon)
    }

    pub fn display_label(&self) -> String {
        let name = self.name.trim();
        let region = self.region.trim();
        let country = self.country.trim();
        if !region.is_empty() && country.eq_ignore_ascii_case("US") {
            let abbr = us_state_abbr(region).unwrap_or(region);
            format!("{name}, {abbr}")
        } else if !region.is_empty() && !region.eq_ignore_ascii_case(name) {
            format!("{name}, {region}")
        } else if !country.is_empty() {
            format!("{name}, {country}")
        } else {
            name.to_string()
        }
    }

    pub fn matches(&self, other: &WeatherLocation) -> bool {
        (self.lat - other.lat).abs() < 0.01 && (self.lon - other.lon).abs() < 0.01
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherConfig {
    pub active: WeatherLocation,
    #[serde(default)]
    pub pinned: Vec<WeatherLocation>,
    #[serde(default = "default_unit")]
    pub unit: String,
}

fn default_unit() -> String {
    "F".to_string()
}

fn seed_default_location() -> WeatherLocation {
    WeatherLocation {
        name: "New York".to_string(),
        region: "NY".to_string(),
        country: "US".to_string(),
        lat: 40.7128,
        lon: -74.0060,
    }
}

impl Default for WeatherConfig {
    fn default() -> Self {
        let seed = seed_default_location();
        Self {
            active: seed.clone(),
            pinned: vec![seed],
            unit: default_unit(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherHour {
    pub time_label: String, // e.g. "3 PM"
    pub temp_f: i32,
    pub icon_key: String,
    pub code: i32,
    pub is_day: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDay {
    pub day_label: String, // e.g. "Today", "Mon"
    pub icon_key: String,
    pub code: i32,
    pub precip_chance: i32,
    pub low_f: i32,
    pub high_f: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherData {
    pub location_label: String,
    pub location: WeatherLocation,
    pub current_temp_f: i32,
    pub feels_like_f: i32,
    pub condition: String,
    pub icon_key: String,
    pub code: i32,
    pub is_day: bool,
    pub high_f: i32,
    pub low_f: i32,
    pub humidity_pct: i32,
    pub wind_mph: i32,
    pub hourly: Vec<WeatherHour>,
    pub daily: Vec<WeatherDay>,
    pub provider: String,
    pub is_cached: bool,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
struct NwsGridUrls {
    forecast: String,
    forecast_hourly: String,
}

pub struct WeatherState {
    nws_grids: Mutex<HashMap<String, NwsGridUrls>>,
    config: Mutex<Option<WeatherConfig>>,
    cache: Mutex<Option<WeatherCacheFile>>,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self {
            nws_grids: Mutex::new(HashMap::new()),
            config: Mutex::new(None),
            cache: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WeatherCacheFile {
    #[serde(default)]
    entries: HashMap<String, WeatherData>,
}

fn app_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island"))
}

fn config_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("weather_config.json"))
}

fn cache_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("weather_cache.json"))
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn build_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn load_config_from_disk() -> WeatherConfig {
    if crate::is_demo_mode() {
        return WeatherConfig::default();
    }
    let Some(path) = config_path() else {
        return WeatherConfig::default();
    };
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<WeatherConfig>(&raw) {
            if cfg.unit != "C" && cfg.unit != "F" {
                cfg.unit = "F".to_string();
            }
            if cfg.active.name.trim().is_empty() {
                cfg.active = seed_default_location();
            }
            return cfg;
        }
    }
    WeatherConfig::default()
}

fn save_config_to_disk(cfg: &WeatherConfig) -> Result<(), String> {
    if crate::is_demo_mode() {
        return Ok(());
    }
    let Some(path) = config_path() else {
        return Err("APPDATA directory unavailable".to_string());
    };
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("Serialize error: {e}"))?;
    crate::window::write_atomic(&path, json.as_bytes()).map_err(|e| format!("Write config failed: {e}"))
}

fn load_cache_from_disk() -> WeatherCacheFile {
    if crate::is_demo_mode() {
        return WeatherCacheFile::default();
    }
    let Some(path) = cache_path() else {
        return WeatherCacheFile::default();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<WeatherCacheFile>(&raw).ok())
        .unwrap_or_default()
}

fn save_cache_to_disk(cache: &WeatherCacheFile) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = cache_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = crate::window::write_atomic(&path, json.as_bytes());
    }
}

fn get_or_load_config(state: &WeatherState) -> WeatherConfig {
    let mut guard = state.config.lock().unwrap();
    if let Some(cfg) = guard.as_ref() {
        return cfg.clone();
    }
    let cfg = load_config_from_disk();
    *guard = Some(cfg.clone());
    cfg
}

fn update_config(state: &WeatherState, cfg: WeatherConfig) -> Result<WeatherConfig, String> {
    save_config_to_disk(&cfg)?;
    let mut guard = state.config.lock().unwrap();
    *guard = Some(cfg.clone());
    Ok(cfg)
}

fn get_cached_weather(state: &WeatherState, loc_key: &str) -> Option<WeatherData> {
    let mut guard = state.cache.lock().unwrap();
    if guard.is_none() {
        *guard = Some(load_cache_from_disk());
    }
    guard
        .as_ref()
        .and_then(|c| c.entries.get(loc_key).cloned())
}

fn store_cached_weather(state: &WeatherState, loc_key: String, data: &WeatherData) {
    let snapshot = {
        let mut guard = state.cache.lock().unwrap();
        let file = guard.get_or_insert_with(load_cache_from_disk);
        // Keep cache compact (at most 12 locations)
        if file.entries.len() >= 12 && !file.entries.contains_key(&loc_key) {
            if let Some(oldest_key) = file
                .entries
                .iter()
                .min_by_key(|(_, v)| v.updated_at)
                .map(|(k, _)| k.clone())
            {
                file.entries.remove(&oldest_key);
            }
        }
        file.entries.insert(loc_key, data.clone());
        file.clone()
    };
    save_cache_to_disk(&snapshot);
}

// =============================================================================
// Date / time helpers (zero extra dependencies)
// =============================================================================

fn format_hour_12h(hour24: u32) -> String {
    let h = hour24 % 24;
    let period = if h >= 12 { "PM" } else { "AM" };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12} {period}")
}

/// Sakamoto's algorithm: returns 0=Sun, 1=Mon, ..., 6=Sat.
fn weekday_from_ymd(year: i32, month: u32, day: u32) -> u32 {
    let t = [0i32, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let m = month as usize;
    ((y + y / 4 - y / 100 + y / 400 + t[m - 1] + day as i32).rem_euclid(7)) as u32
}

fn short_day_name(year: i32, month: u32, day: u32) -> &'static str {
    match weekday_from_ymd(year, month, day) {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        _ => "Sat",
    }
}

fn parse_ymd(date_str: &str) -> Option<(i32, u32, u32)> {
    let s = date_str.get(0..10)?;
    let mut parts = s.split('-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    Some((y, m, d))
}

fn format_day_label(date_str: &str, idx: usize) -> String {
    if idx == 0 {
        return "Today".to_string();
    }
    if let Some((y, m, d)) = parse_ymd(date_str) {
        short_day_name(y, m, d).to_string()
    } else {
        "—".to_string()
    }
}

fn parse_iso_hour(iso: &str) -> u32 {
    iso.get(11..13)
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
}

/// Days from 1970-01-01 using Howard Hinnant's algorithm.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

/// Convert a UTC ISO-8601 string ("YYYY-MM-DDTHH:MM:SSZ") to local (date_str, hour24)
/// using the current Windows local timezone offset.
fn utc_iso_to_local_date_hour(iso: &str) -> Option<(String, u32)> {
    let (y, m, d) = parse_ymd(iso)?;
    let hh: i64 = iso.get(11..13)?.parse().ok()?;
    let mm: i64 = iso.get(14..16).and_then(|s| s.parse().ok()).unwrap_or(0);
    let days = days_from_civil(y, m, d);
    let utc_secs = days * 86_400 + hh * 3_600 + mm * 60;
    let local_offset_secs = current_local_offset_secs();
    let local_secs = utc_secs + local_offset_secs;
    let local_days = local_secs.div_euclid(86_400);
    let sec_of_day = local_secs.rem_euclid(86_400);
    let (ly, lm, ld) = civil_from_days(local_days);
    let lh = (sec_of_day / 3_600) as u32;
    Some((format!("{ly:04}-{lm:02}-{ld:02}"), lh))
}

#[cfg(windows)]
fn current_local_offset_secs() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    const TIME_ZONE_ID_STANDARD: u32 = 1;
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
    unsafe {
        let mut tzi: TIME_ZONE_INFORMATION = std::mem::zeroed();
        let id = GetTimeZoneInformation(&mut tzi);
        // Bias is in minutes: UTC = local + bias => local = UTC - bias
        let bias_min = match id {
            TIME_ZONE_ID_DAYLIGHT => tzi.Bias + tzi.DaylightBias,
            TIME_ZONE_ID_STANDARD => tzi.Bias + tzi.StandardBias,
            _ => tzi.Bias,
        };
        -(bias_min as i64) * 60
    }
}

#[cfg(not(windows))]
fn current_local_offset_secs() -> i64 {
    0
}

// =============================================================================
// Weather math & condition mapping helpers
// =============================================================================

fn c_to_f(c: f64) -> f64 {
    c * 9.0 / 5.0 + 32.0
}

fn ms_to_mph(ms: f64) -> f64 {
    ms * 2.23694
}

fn approx_feels_like_f(temp_f: f64, wind_mph: f64, humidity_pct: f64) -> i32 {
    if temp_f <= 50.0 && wind_mph >= 3.0 {
        let wc = 35.74 + 0.6215 * temp_f - 35.75 * wind_mph.powf(0.16)
            + 0.4275 * temp_f * wind_mph.powf(0.16);
        wc.round() as i32
    } else if temp_f >= 80.0 && humidity_pct >= 40.0 {
        let hi = -42.379
            + 2.04901523 * temp_f
            + 10.14333127 * humidity_pct
            - 0.22475541 * temp_f * humidity_pct
            - 0.00683783 * temp_f * temp_f
            - 0.05481717 * humidity_pct * humidity_pct
            + 0.00122874 * temp_f * temp_f * humidity_pct
            + 0.00085282 * temp_f * humidity_pct * humidity_pct
            - 0.00000199 * temp_f * temp_f * humidity_pct * humidity_pct;
        hi.round() as i32
    } else {
        temp_f.round() as i32
    }
}

fn is_us_location(loc: &WeatherLocation) -> bool {
    if loc.country.eq_ignore_ascii_case("US")
        || loc.country.eq_ignore_ascii_case("USA")
        || loc.country.eq_ignore_ascii_case("United States")
    {
        return true;
    }
    let lat = loc.lat;
    let lon = loc.lon;
    // Continental US
    if (24.3..=49.5).contains(&lat) && (-125.0..=-66.9).contains(&lon) {
        return true;
    }
    // Alaska
    if (51.0..=71.5).contains(&lat) && (-179.9..=-129.0).contains(&lon) {
        return true;
    }
    // Hawaii
    if (18.8..=22.4).contains(&lat) && (-160.5..=-154.6).contains(&lon) {
        return true;
    }
    // Puerto Rico / USVI
    if (17.6..=18.6).contains(&lat) && (-67.3..=-64.5).contains(&lon) {
        return true;
    }
    false
}

fn parse_nws_wind_mph(raw: &str) -> i32 {
    // Examples: "10 mph", "5 to 15 mph", "12 to 18 mph"
    let nums: Vec<f64> = raw
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if nums.is_empty() {
        return 0;
    }
    if nums.len() >= 2 {
        ((nums[0] + nums[1]) * 0.5).round() as i32
    } else {
        nums[0].round() as i32
    }
}

fn map_nws_condition(text: &str, is_day: bool) -> (String, i32) {
    let t = text.to_ascii_lowercase();
    if t.contains("thunder") || t.contains("t-storm") {
        ("thunderstorm".to_string(), 95)
    } else if t.contains("blizzard") || t.contains("snow") || t.contains("flurries") || t.contains("sleet") {
        ("snow".to_string(), 73)
    } else if t.contains("drizzle") {
        ("drizzle".to_string(), 53)
    } else if t.contains("rain") || t.contains("shower") {
        ("rain".to_string(), 63)
    } else if t.contains("fog") || t.contains("mist") || t.contains("haze") {
        ("fog".to_string(), 45)
    } else if t.contains("overcast") || t.contains("cloudy") && !t.contains("partly") && !t.contains("mostly clear") && !t.contains("mostly sunny") {
        ("cloudy".to_string(), 3)
    } else if t.contains("partly") || t.contains("mostly cloudy") {
        (
            if is_day { "partly_cloudy_day" } else { "partly_cloudy_night" }.to_string(),
            2,
        )
    } else {
        (
            if is_day { "clear_day" } else { "clear_night" }.to_string(),
            0,
        )
    }
}

fn map_met_symbol(symbol: &str, is_day_hint: bool) -> (String, String, i32, bool) {
    let s = symbol.to_ascii_lowercase();
    let is_day = if s.ends_with("_night") {
        false
    } else if s.ends_with("_day") {
        true
    } else {
        is_day_hint
    };
    let base = s
        .trim_end_matches("_day")
        .trim_end_matches("_night")
        .trim_end_matches("_polartwilight");

    let (key, label, code) = if base.contains("thunder") {
        ("thunderstorm", "Thunderstorm", 95)
    } else if base.contains("snow") || base.contains("sleet") {
        ("snow", "Snow", 73)
    } else if base.contains("drizzle") {
        ("drizzle", "Drizzle", 53)
    } else if base.contains("heavyrain") {
        ("rain", "Heavy Rain", 65)
    } else if base.contains("rain") {
        if base.contains("showers") {
            ("rain", "Showers", 80)
        } else {
            ("rain", "Rain", 61)
        }
    } else if base.contains("fog") {
        ("fog", "Foggy", 45)
    } else if base == "cloudy" {
        ("cloudy", "Cloudy", 3)
    } else if base == "partlycloudy" {
        (
            if is_day { "partly_cloudy_day" } else { "partly_cloudy_night" },
            "Partly Cloudy",
            2,
        )
    } else if base == "fair" {
        (
            if is_day { "clear_day" } else { "clear_night" },
            "Mostly Clear",
            1,
        )
    } else {
        (
            if is_day { "clear_day" } else { "clear_night" },
            "Clear",
            0,
        )
    };
    (key.to_string(), label.to_string(), code, is_day)
}

fn map_wmo_code(code: i32, is_day: bool) -> (String, String) {
    match code {
        0 => (if is_day { "clear_day" } else { "clear_night" }.to_string(), "Clear".to_string()),
        1 => (if is_day { "clear_day" } else { "clear_night" }.to_string(), "Mostly Clear".to_string()),
        2 => (if is_day { "partly_cloudy_day" } else { "partly_cloudy_night" }.to_string(), "Partly Cloudy".to_string()),
        3 => ("cloudy".to_string(), "Cloudy".to_string()),
        45 | 48 => ("fog".to_string(), "Foggy".to_string()),
        51..=55 => ("drizzle".to_string(), "Drizzle".to_string()),
        56 | 57 => ("drizzle".to_string(), "Freezing Drizzle".to_string()),
        61..=65 => ("rain".to_string(), "Rain".to_string()),
        66 | 67 => ("rain".to_string(), "Freezing Rain".to_string()),
        71..=77 => ("snow".to_string(), "Snow".to_string()),
        80..=82 => ("rain".to_string(), "Showers".to_string()),
        85 | 86 => ("snow".to_string(), "Snow Showers".to_string()),
        95..=99 => ("thunderstorm".to_string(), "Thunderstorm".to_string()),
        _ => (if is_day { "clear_day" } else { "clear_night" }.to_string(), "Clear".to_string()),
    }
}

fn us_state_abbr(state: &str) -> Option<&'static str> {
    if state.len() == 2 && state.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    match state.trim().to_ascii_lowercase().as_str() {
        "alabama" => Some("AL"),
        "alaska" => Some("AK"),
        "arizona" => Some("AZ"),
        "arkansas" => Some("AR"),
        "california" => Some("CA"),
        "colorado" => Some("CO"),
        "connecticut" => Some("CT"),
        "delaware" => Some("DE"),
        "district of columbia" => Some("DC"),
        "florida" => Some("FL"),
        "georgia" => Some("GA"),
        "hawaii" => Some("HI"),
        "idaho" => Some("ID"),
        "illinois" => Some("IL"),
        "indiana" => Some("IN"),
        "iowa" => Some("IA"),
        "kansas" => Some("KS"),
        "kentucky" => Some("KY"),
        "louisiana" => Some("LA"),
        "maine" => Some("ME"),
        "maryland" => Some("MD"),
        "massachusetts" => Some("MA"),
        "michigan" => Some("MI"),
        "minnesota" => Some("MN"),
        "mississippi" => Some("MS"),
        "missouri" => Some("MO"),
        "montana" => Some("MT"),
        "nebraska" => Some("NE"),
        "nevada" => Some("NV"),
        "new hampshire" => Some("NH"),
        "new jersey" => Some("NJ"),
        "new mexico" => Some("NM"),
        "new york" => Some("NY"),
        "north carolina" => Some("NC"),
        "north dakota" => Some("ND"),
        "ohio" => Some("OH"),
        "oklahoma" => Some("OK"),
        "oregon" => Some("OR"),
        "pennsylvania" => Some("PA"),
        "rhode island" => Some("RI"),
        "south carolina" => Some("SC"),
        "south dakota" => Some("SD"),
        "tennessee" => Some("TN"),
        "texas" => Some("TX"),
        "utah" => Some("UT"),
        "vermont" => Some("VT"),
        "virginia" => Some("VA"),
        "washington" => Some("WA"),
        "west virginia" => Some("WV"),
        "wisconsin" => Some("WI"),
        "wyoming" => Some("WY"),
        _ => None,
    }
}

// =============================================================================
// Provider 1: NOAA / National Weather Service (api.weather.gov)
// =============================================================================

#[derive(Deserialize)]
struct NwsPointsResponse {
    properties: NwsPointsProps,
}

#[derive(Deserialize)]
struct NwsPointsProps {
    forecast: String,
    #[serde(rename = "forecastHourly")]
    forecast_hourly: String,
}

#[derive(Deserialize)]
struct NwsForecastResponse {
    properties: NwsForecastProps,
}

#[derive(Deserialize)]
struct NwsForecastProps {
    periods: Vec<NwsPeriod>,
}

#[derive(Deserialize)]
struct NwsPeriod {
    #[serde(rename = "startTime")]
    start_time: String,
    #[serde(rename = "isDaytime")]
    is_daytime: bool,
    temperature: f64,
    #[serde(rename = "temperatureUnit")]
    temperature_unit: String,
    #[serde(rename = "windSpeed")]
    wind_speed: String,
    #[serde(rename = "shortForecast")]
    short_forecast: String,
    #[serde(rename = "probabilityOfPrecipitation")]
    probability_of_precipitation: Option<NwsValueObj>,
    #[serde(rename = "relativeHumidity")]
    relative_humidity: Option<NwsValueObj>,
}

#[derive(Deserialize)]
struct NwsValueObj {
    value: Option<f64>,
}

fn nws_temp_f(p: &NwsPeriod) -> f64 {
    if p.temperature_unit.eq_ignore_ascii_case("C") {
        c_to_f(p.temperature)
    } else {
        p.temperature
    }
}

fn fetch_nws(
    client: &reqwest::blocking::Client,
    state: &WeatherState,
    loc: &WeatherLocation,
) -> Result<WeatherData, String> {
    let key = loc.key();
    let cached_grid = state.nws_grids.lock().unwrap().get(&key).cloned();

    let grid = if let Some(g) = cached_grid {
        g
    } else {
        let points_url = format!("https://api.weather.gov/points/{:.4},{:.4}", loc.lat, loc.lon);
        let resp = client
            .get(&points_url)
            .header("Accept", "application/geo+json")
            .send()
            .map_err(|e| format!("NWS points request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("NWS points status {}", resp.status()));
        }
        let parsed: NwsPointsResponse = resp
            .json()
            .map_err(|e| format!("NWS points parse failed: {e}"))?;
        let g = NwsGridUrls {
            forecast: parsed.properties.forecast,
            forecast_hourly: parsed.properties.forecast_hourly,
        };
        state.nws_grids.lock().unwrap().insert(key.clone(), g.clone());
        g
    };

    let is_valid_nws_url = |u: &str| {
        url::Url::parse(u)
            .map(|p| p.scheme() == "https" && p.host_str().map(|h| h.eq_ignore_ascii_case("api.weather.gov")).unwrap_or(false))
            .unwrap_or(false)
    };
    if !is_valid_nws_url(&grid.forecast_hourly) || !is_valid_nws_url(&grid.forecast) {
        state.nws_grids.lock().unwrap().remove(&key);
        return Err("NWS returned an unexpected forecast URL.".to_string());
    }

    let hourly_resp = client
        .get(&grid.forecast_hourly)
        .header("Accept", "application/geo+json")
        .send()
        .map_err(|e| format!("NWS hourly request failed: {e}"))?;
    if !hourly_resp.status().is_success() {
        // Invalidate cached grid URL in case NWS changed grid endpoints.
        state.nws_grids.lock().unwrap().remove(&key);
        return Err(format!("NWS hourly status {}", hourly_resp.status()));
    }
    let hourly_data: NwsForecastResponse = hourly_resp
        .json()
        .map_err(|e| format!("NWS hourly parse failed: {e}"))?;

    let daily_resp = client
        .get(&grid.forecast)
        .header("Accept", "application/geo+json")
        .send()
        .map_err(|e| format!("NWS daily request failed: {e}"))?;
    if !daily_resp.status().is_success() {
        state.nws_grids.lock().unwrap().remove(&key);
        return Err(format!("NWS daily status {}", daily_resp.status()));
    }
    let daily_data: NwsForecastResponse = daily_resp
        .json()
        .map_err(|e| format!("NWS daily parse failed: {e}"))?;

    let current = hourly_data
        .properties
        .periods
        .first()
        .ok_or_else(|| "NWS returned empty hourly periods".to_string())?;

    let cur_temp = nws_temp_f(current);
    let cur_wind = parse_nws_wind_mph(&current.wind_speed);
    let cur_humidity = current
        .relative_humidity
        .as_ref()
        .and_then(|v| v.value)
        .unwrap_or(50.0)
        .round() as i32;
    let (cur_icon, cur_code) = map_nws_condition(&current.short_forecast, current.is_daytime);

    let hourly: Vec<WeatherHour> = hourly_data
        .properties
        .periods
        .iter()
        .skip(1)
        .take(6)
        .map(|p| {
            let (icon_key, code) = map_nws_condition(&p.short_forecast, p.is_daytime);
            WeatherHour {
                time_label: format_hour_12h(parse_iso_hour(&p.start_time)),
                temp_f: nws_temp_f(p).round() as i32,
                icon_key,
                code,
                is_day: p.is_daytime,
            }
        })
        .collect();

    // Group daily forecast periods by local calendar date (YYYY-MM-DD)
    struct DayAgg {
        date: String,
        low: f64,
        high: f64,
        precip: i32,
        icon_key: String,
        code: i32,
        has_day: bool,
    }
    let mut day_order: Vec<String> = Vec::new();
    let mut day_map: HashMap<String, DayAgg> = HashMap::new();
    for p in &daily_data.properties.periods {
        let Some(date_str) = p.start_time.get(0..10) else {
            continue;
        };
        let t = nws_temp_f(p);
        let pop = p
            .probability_of_precipitation
            .as_ref()
            .and_then(|v| v.value)
            .unwrap_or(0.0)
            .round() as i32;
        let (icon_key, code) = map_nws_condition(&p.short_forecast, p.is_daytime);

        if let Some(agg) = day_map.get_mut(date_str) {
            agg.low = agg.low.min(t);
            agg.high = agg.high.max(t);
            agg.precip = agg.precip.max(pop);
            if p.is_daytime && !agg.has_day {
                agg.icon_key = icon_key;
                agg.code = code;
                agg.has_day = true;
            }
        } else {
            if day_order.len() >= 4 {
                continue;
            }
            day_order.push(date_str.to_string());
            day_map.insert(
                date_str.to_string(),
                DayAgg {
                    date: date_str.to_string(),
                    low: t,
                    high: t,
                    precip: pop,
                    icon_key,
                    code,
                    has_day: p.is_daytime,
                },
            );
        }
    }

    let daily: Vec<WeatherDay> = day_order
        .into_iter()
        .enumerate()
        .filter_map(|(idx, date)| {
            let agg = day_map.remove(&date)?;
            Some(WeatherDay {
                day_label: format_day_label(&agg.date, idx),
                icon_key: agg.icon_key,
                code: agg.code,
                precip_chance: agg.precip.clamp(0, 100),
                low_f: agg.low.round() as i32,
                high_f: agg.high.round() as i32,
            })
        })
        .collect();

    let high_f = daily.first().map(|d| d.high_f).unwrap_or(cur_temp.round() as i32);
    let low_f = daily.first().map(|d| d.low_f).unwrap_or(cur_temp.round() as i32);

    Ok(WeatherData {
        location_label: loc.display_label(),
        location: loc.clone(),
        current_temp_f: cur_temp.round() as i32,
        feels_like_f: approx_feels_like_f(cur_temp, cur_wind as f64, cur_humidity as f64),
        condition: current.short_forecast.trim().to_string(),
        icon_key: cur_icon,
        code: cur_code,
        is_day: current.is_daytime,
        high_f,
        low_f,
        humidity_pct: cur_humidity.clamp(0, 100),
        wind_mph: cur_wind.max(0),
        hourly,
        daily,
        provider: "NWS".to_string(),
        is_cached: false,
        updated_at: now_epoch_ms(),
    })
}

// =============================================================================
// Provider 2: MET Norway (api.met.no)
// =============================================================================

#[derive(Deserialize)]
struct MetResponse {
    properties: MetProperties,
}

#[derive(Deserialize)]
struct MetProperties {
    timeseries: Vec<MetTimeseries>,
}

#[derive(Deserialize)]
struct MetTimeseries {
    time: String,
    data: MetData,
}

#[derive(Deserialize)]
struct MetData {
    instant: MetInstant,
    next_1_hours: Option<MetNext>,
    next_6_hours: Option<MetNext>,
}

#[derive(Deserialize)]
struct MetInstant {
    details: MetInstantDetails,
}

#[derive(Deserialize)]
struct MetInstantDetails {
    air_temperature: f64,
    relative_humidity: Option<f64>,
    wind_speed: Option<f64>,
}

#[derive(Deserialize)]
struct MetNext {
    summary: Option<MetSummary>,
    details: Option<MetNextDetails>,
}

#[derive(Deserialize)]
struct MetSummary {
    symbol_code: String,
}

#[derive(Deserialize)]
struct MetNextDetails {
    precipitation_amount: Option<f64>,
}

fn fetch_met_norway(
    client: &reqwest::blocking::Client,
    loc: &WeatherLocation,
) -> Result<WeatherData, String> {
    let url = format!(
        "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={:.4}&lon={:.4}",
        loc.lat, loc.lon
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("MET Norway request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MET Norway status {}", resp.status()));
    }
    let parsed: MetResponse = resp
        .json()
        .map_err(|e| format!("MET Norway parse failed: {e}"))?;

    let ts = &parsed.properties.timeseries;
    let first = ts
        .first()
        .ok_or_else(|| "MET Norway returned empty timeseries".to_string())?;

    let cur_temp_f = c_to_f(first.data.instant.details.air_temperature);
    let cur_hum = first
        .data
        .instant
        .details
        .relative_humidity
        .unwrap_or(50.0);
    let cur_wind_mph = ms_to_mph(first.data.instant.details.wind_speed.unwrap_or(0.0));
    let (_, cur_local_hour) = utc_iso_to_local_date_hour(&first.time)
        .unwrap_or_else(|| ("1970-01-01".to_string(), 12));
    let cur_is_day_hint = (6..20).contains(&cur_local_hour);
    let cur_symbol = first
        .data
        .next_1_hours
        .as_ref()
        .or(first.data.next_6_hours.as_ref())
        .and_then(|n| n.summary.as_ref())
        .map(|s| s.symbol_code.as_str())
        .unwrap_or("fair_day");
    let (cur_icon, cur_condition, cur_code, cur_is_day) =
        map_met_symbol(cur_symbol, cur_is_day_hint);

    let hourly: Vec<WeatherHour> = ts
        .iter()
        .skip(1)
        .take(6)
        .map(|entry| {
            let (_, lh) = utc_iso_to_local_date_hour(&entry.time)
                .unwrap_or_else(|| ("1970-01-01".to_string(), 12));
            let sym = entry
                .data
                .next_1_hours
                .as_ref()
                .or(entry.data.next_6_hours.as_ref())
                .and_then(|n| n.summary.as_ref())
                .map(|s| s.symbol_code.as_str())
                .unwrap_or("fair_day");
            let (icon_key, _, code, is_day) = map_met_symbol(sym, (6..20).contains(&lh));
            WeatherHour {
                time_label: format_hour_12h(lh),
                temp_f: c_to_f(entry.data.instant.details.air_temperature).round() as i32,
                icon_key,
                code,
                is_day,
            }
        })
        .collect();

    struct MetDayAgg {
        date: String,
        low_f: f64,
        high_f: f64,
        precip_mm: f64,
        icon_key: String,
        code: i32,
        picked_noon: bool,
    }
    let mut day_order: Vec<String> = Vec::new();
    let mut day_map: HashMap<String, MetDayAgg> = HashMap::new();

    for entry in ts {
        let Some((date_str, lh)) = utc_iso_to_local_date_hour(&entry.time) else {
            continue;
        };
        let t_f = c_to_f(entry.data.instant.details.air_temperature);
        let precip_mm = entry
            .data
            .next_1_hours
            .as_ref()
            .and_then(|n| n.details.as_ref())
            .and_then(|d| d.precipitation_amount)
            .unwrap_or(0.0);
        let sym = entry
            .data
            .next_1_hours
            .as_ref()
            .or(entry.data.next_6_hours.as_ref())
            .and_then(|n| n.summary.as_ref())
            .map(|s| s.symbol_code.as_str())
            .unwrap_or("fair_day");
        let (icon_key, _, code, _) = map_met_symbol(sym, (6..20).contains(&lh));

        if let Some(agg) = day_map.get_mut(&date_str) {
            agg.low_f = agg.low_f.min(t_f);
            agg.high_f = agg.high_f.max(t_f);
            agg.precip_mm += precip_mm;
            if !agg.picked_noon && (11..=15).contains(&lh) {
                agg.icon_key = icon_key;
                agg.code = code;
                agg.picked_noon = true;
            }
        } else {
            if day_order.len() >= 4 {
                continue;
            }
            day_order.push(date_str.clone());
            day_map.insert(
                date_str.clone(),
                MetDayAgg {
                    date: date_str,
                    low_f: t_f,
                    high_f: t_f,
                    precip_mm,
                    icon_key,
                    code,
                    picked_noon: (11..=15).contains(&lh),
                },
            );
        }
    }

    let daily: Vec<WeatherDay> = day_order
        .into_iter()
        .enumerate()
        .filter_map(|(idx, date)| {
            let agg = day_map.remove(&date)?;
            // MET Norway compact gives precipitation amount (mm), not probability %.
            let precip_chance = if agg.precip_mm >= 5.0 {
                80
            } else if agg.precip_mm >= 2.0 {
                60
            } else if agg.precip_mm >= 0.5 {
                35
            } else if agg.precip_mm >= 0.1 {
                20
            } else {
                0
            };
            Some(WeatherDay {
                day_label: format_day_label(&agg.date, idx),
                icon_key: agg.icon_key,
                code: agg.code,
                precip_chance,
                low_f: agg.low_f.round() as i32,
                high_f: agg.high_f.round() as i32,
            })
        })
        .collect();

    let high_f = daily.first().map(|d| d.high_f).unwrap_or(cur_temp_f.round() as i32);
    let low_f = daily.first().map(|d| d.low_f).unwrap_or(cur_temp_f.round() as i32);

    Ok(WeatherData {
        location_label: loc.display_label(),
        location: loc.clone(),
        current_temp_f: cur_temp_f.round() as i32,
        feels_like_f: approx_feels_like_f(cur_temp_f, cur_wind_mph, cur_hum),
        condition: cur_condition,
        icon_key: cur_icon,
        code: cur_code,
        is_day: cur_is_day,
        high_f,
        low_f,
        humidity_pct: cur_hum.round() as i32,
        wind_mph: cur_wind_mph.round() as i32,
        hourly,
        daily,
        provider: "MET Norway".to_string(),
        is_cached: false,
        updated_at: now_epoch_ms(),
    })
}

// =============================================================================
// Provider 3: Open-Meteo (api.open-meteo.com)
// =============================================================================

#[derive(Deserialize)]
struct OpenMeteoResponse {
    current: Option<OpenMeteoCurrent>,
    hourly: Option<OpenMeteoHourly>,
    daily: Option<OpenMeteoDaily>,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f64,
    relative_humidity_2m: f64,
    apparent_temperature: f64,
    is_day: i32,
    weather_code: i32,
    wind_speed_10m: f64,
    time: String,
}

#[derive(Deserialize)]
struct OpenMeteoHourly {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<i32>,
    is_day: Vec<i32>,
}

#[derive(Deserialize)]
struct OpenMeteoDaily {
    time: Vec<String>,
    weather_code: Vec<i32>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    precipitation_probability_max: Vec<f64>,
}

fn fetch_open_meteo(
    client: &reqwest::blocking::Client,
    loc: &WeatherLocation,
) -> Result<WeatherData, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&temperature_unit=fahrenheit&wind_speed_unit=mph&timezone=auto&forecast_days=5",
        loc.lat, loc.lon
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("Open-Meteo request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Open-Meteo status {}", resp.status()));
    }
    let parsed: OpenMeteoResponse = resp
        .json()
        .map_err(|e| format!("Open-Meteo parse failed: {e}"))?;

    let current = parsed
        .current
        .ok_or_else(|| "Open-Meteo missing current".to_string())?;
    let hourly_raw = parsed
        .hourly
        .ok_or_else(|| "Open-Meteo missing hourly".to_string())?;
    let daily_raw = parsed
        .daily
        .ok_or_else(|| "Open-Meteo missing daily".to_string())?;

    let cur_prefix = current.time.get(0..13).unwrap_or("");
    let start_idx = hourly_raw
        .time
        .iter()
        .position(|t| t.get(0..13).unwrap_or("") == cur_prefix)
        .map(|i| i + 1)
        .unwrap_or(0);

    let mut hourly = Vec::new();
    for i in start_idx..hourly_raw.time.len() {
        if hourly.len() >= 6 {
            break;
        }
        let is_day = hourly_raw.is_day.get(i).copied().unwrap_or(1) == 1;
        let code = hourly_raw
            .weather_code
            .get(i)
            .copied()
            .unwrap_or(current.weather_code);
        let (icon_key, _) = map_wmo_code(code, is_day);
        hourly.push(WeatherHour {
            time_label: format_hour_12h(parse_iso_hour(&hourly_raw.time[i])),
            temp_f: hourly_raw
                .temperature_2m
                .get(i)
                .copied()
                .unwrap_or(current.temperature_2m)
                .round() as i32,
            icon_key,
            code,
            is_day,
        });
    }

    let mut daily = Vec::new();
    for i in 0..daily_raw.time.len().min(4) {
        let code = daily_raw.weather_code.get(i).copied().unwrap_or(0);
        let (icon_key, _) = map_wmo_code(code, true);
        daily.push(WeatherDay {
            day_label: format_day_label(&daily_raw.time[i], i),
            icon_key,
            code,
            precip_chance: daily_raw
                .precipitation_probability_max
                .get(i)
                .copied()
                .unwrap_or(0.0)
                .round() as i32,
            low_f: daily_raw
                .temperature_2m_min
                .get(i)
                .copied()
                .unwrap_or(0.0)
                .round() as i32,
            high_f: daily_raw
                .temperature_2m_max
                .get(i)
                .copied()
                .unwrap_or(0.0)
                .round() as i32,
        });
    }

    let cur_is_day = current.is_day == 1;
    let (cur_icon, cur_condition) = map_wmo_code(current.weather_code, cur_is_day);
    let high_f = daily.first().map(|d| d.high_f).unwrap_or(current.temperature_2m.round() as i32);
    let low_f = daily.first().map(|d| d.low_f).unwrap_or(current.temperature_2m.round() as i32);

    Ok(WeatherData {
        location_label: loc.display_label(),
        location: loc.clone(),
        current_temp_f: current.temperature_2m.round() as i32,
        feels_like_f: current.apparent_temperature.round() as i32,
        condition: cur_condition,
        icon_key: cur_icon,
        code: current.weather_code,
        is_day: cur_is_day,
        high_f,
        low_f,
        humidity_pct: current.relative_humidity_2m.round() as i32,
        wind_mph: current.wind_speed_10m.round() as i32,
        hourly,
        daily,
        provider: "Open-Meteo".to_string(),
        is_cached: false,
        updated_at: now_epoch_ms(),
    })
}

// =============================================================================
// Location Search: Nominatim + Open-Meteo Geocoding fallback
// =============================================================================

#[derive(Deserialize)]
struct NominatimResult {
    lat: String,
    lon: String,
    name: Option<String>,
    display_name: Option<String>,
    address: Option<NominatimAddress>,
}

#[derive(Deserialize)]
struct NominatimAddress {
    city: Option<String>,
    town: Option<String>,
    village: Option<String>,
    municipality: Option<String>,
    hamlet: Option<String>,
    county: Option<String>,
    state: Option<String>,
    country_code: Option<String>,
}

#[derive(Deserialize)]
struct OpenMeteoGeoResponse {
    results: Option<Vec<OpenMeteoGeoItem>>,
}

#[derive(Deserialize)]
struct OpenMeteoGeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country_code: Option<String>,
}

fn search_nominatim(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Result<Vec<WeatherLocation>, String> {
    let url = url::Url::parse_with_params(
        "https://nominatim.openstreetmap.org/search",
        &[
            ("format", "json"),
            ("addressdetails", "1"),
            ("limit", "5"),
            ("q", query),
        ],
    )
    .map_err(|e| format!("Nominatim URL error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Nominatim request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Nominatim status {}", resp.status()));
    }
    let items: Vec<NominatimResult> = resp
        .json()
        .map_err(|e| format!("Nominatim parse failed: {e}"))?;

    let mut out: Vec<WeatherLocation> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        let (Ok(lat), Ok(lon)) = (item.lat.parse::<f64>(), item.lon.parse::<f64>()) else {
            continue;
        };
        let addr = item.address.as_ref();
        let country = addr
            .and_then(|a| a.country_code.clone())
            .unwrap_or_default()
            .to_ascii_uppercase();
        let raw_region = addr.and_then(|a| a.state.clone()).unwrap_or_default();
        let region = if country == "US" {
            us_state_abbr(&raw_region)
                .map(|s| s.to_string())
                .unwrap_or(raw_region)
        } else {
            raw_region
        };
        let name = addr
            .and_then(|a| {
                a.city
                    .clone()
                    .or_else(|| a.town.clone())
                    .or_else(|| a.village.clone())
                    .or_else(|| a.municipality.clone())
                    .or_else(|| a.hamlet.clone())
                    .or_else(|| a.county.clone())
            })
            .or(item.name)
            .or_else(|| {
                item.display_name
                    .as_deref()
                    .and_then(|d| d.split(',').next())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();

        if name.trim().is_empty() {
            continue;
        }
        let loc = WeatherLocation {
            name: name.trim().to_string(),
            region,
            country,
            lat,
            lon,
        };
        let dedup = loc.display_label().to_ascii_lowercase();
        if seen.contains(&dedup) {
            continue;
        }
        seen.push(dedup);
        out.push(loc);
    }
    Ok(out)
}

fn search_open_meteo_geo(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Result<Vec<WeatherLocation>, String> {
    let url = url::Url::parse_with_params(
        "https://geocoding-api.open-meteo.com/v1/search",
        &[("name", query), ("count", "5"), ("language", "en"), ("format", "json")],
    )
    .map_err(|e| format!("Open-Meteo geo URL error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Open-Meteo geo request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Open-Meteo geo status {}", resp.status()));
    }
    let parsed: OpenMeteoGeoResponse = resp
        .json()
        .map_err(|e| format!("Open-Meteo geo parse failed: {e}"))?;

    let mut out = Vec::new();
    let mut seen = Vec::new();
    for item in parsed.results.unwrap_or_default() {
        let country = item.country_code.unwrap_or_default().to_ascii_uppercase();
        let raw_region = item.admin1.unwrap_or_default();
        let region = if country == "US" {
            us_state_abbr(&raw_region)
                .map(|s| s.to_string())
                .unwrap_or(raw_region)
        } else {
            raw_region
        };
        let loc = WeatherLocation {
            name: item.name,
            region,
            country,
            lat: item.latitude,
            lon: item.longitude,
        };
        let dedup = loc.display_label().to_ascii_lowercase();
        if seen.contains(&dedup) {
            continue;
        }
        seen.push(dedup);
        out.push(loc);
    }
    Ok(out)
}

// =============================================================================
// Tauri Commands
// =============================================================================

#[tauri::command]
pub fn get_weather_config(state: State<'_, WeatherState>) -> Result<WeatherConfig, String> {
    Ok(get_or_load_config(&state))
}

#[tauri::command]
pub async fn get_weather(
    location: Option<WeatherLocation>,
    state: State<'_, WeatherState>,
) -> Result<WeatherData, String> {
    if crate::is_demo_mode() {
        return Err("Weather network requests are disabled in demo mode.".into());
    }
    let target = location.unwrap_or_else(|| get_or_load_config(&state).active);
    let loc_key = target.key();

    let state_ref = state.inner();
    let res = tauri::async_runtime::spawn_blocking({
        let target = target.clone();
        let cached_grid = state_ref.nws_grids.lock().unwrap().get(&loc_key).cloned();
        let cached_fallback = get_cached_weather(state_ref, &loc_key);
        move || -> Result<(WeatherData, Option<NwsGridUrls>), String> {
            let client = build_client()?;
            let mut errors: Vec<String> = Vec::new();
            let temp_state = WeatherState {
                nws_grids: Mutex::new(
                    cached_grid
                        .into_iter()
                        .map(|g| (target.key(), g))
                        .collect(),
                ),
                config: Mutex::new(None),
                cache: Mutex::new(None),
            };

            if is_us_location(&target) {
                match fetch_nws(&client, &temp_state, &target) {
                    Ok(data) => {
                        let grid = temp_state.nws_grids.lock().unwrap().get(&target.key()).cloned();
                        return Ok((data, grid));
                    }
                    Err(e) => errors.push(e),
                }
            }

            match fetch_met_norway(&client, &target) {
                Ok(data) => {
                    let grid = temp_state.nws_grids.lock().unwrap().get(&target.key()).cloned();
                    return Ok((data, grid));
                }
                Err(e) => errors.push(e),
            }

            match fetch_open_meteo(&client, &target) {
                Ok(data) => {
                    let grid = temp_state.nws_grids.lock().unwrap().get(&target.key()).cloned();
                    return Ok((data, grid));
                }
                Err(e) => errors.push(e),
            }

            if let Some(mut stale) = cached_fallback {
                stale.is_cached = true;
                return Ok((stale, None));
            }

            Err(format!("All weather providers failed ({})", errors.join("; ")))
        }
    })
    .await
    .map_err(|e| format!("Weather task failed: {e}"))?;

    match res {
        Ok((data, new_grid)) => {
            if let Some(grid) = new_grid {
                state_ref.nws_grids.lock().unwrap().insert(loc_key.clone(), grid);
            }
            if !data.is_cached {
                store_cached_weather(state_ref, loc_key, &data);
            }
            Ok(data)
        }
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn search_weather_locations(query: String) -> Result<Vec<WeatherLocation>, String> {
    if crate::is_demo_mode() {
        return Ok(Vec::new());
    }
    let q = query.trim().to_string();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<WeatherLocation>, String> {
        let client = build_client()?;
        match search_nominatim(&client, &q) {
            Ok(results) if !results.is_empty() => Ok(results),
            _ => search_open_meteo_geo(&client, &q),
        }
    })
    .await
    .map_err(|e| format!("Location search task failed: {e}"))?
}

#[tauri::command]
pub fn set_active_weather_location(
    location: WeatherLocation,
    state: State<'_, WeatherState>,
) -> Result<WeatherConfig, String> {
    let mut cfg = get_or_load_config(&state);
    cfg.active = location;
    update_config(&state, cfg)
}

#[tauri::command]
pub fn toggle_pin_weather_location(
    location: WeatherLocation,
    state: State<'_, WeatherState>,
) -> Result<WeatherConfig, String> {
    let mut cfg = get_or_load_config(&state);
    if let Some(idx) = cfg.pinned.iter().position(|p| p.matches(&location)) {
        cfg.pinned.remove(idx);
    } else {
        cfg.pinned.push(location);
    }
    update_config(&state, cfg)
}

#[tauri::command]
pub fn remove_pinned_weather_location(
    location: WeatherLocation,
    state: State<'_, WeatherState>,
) -> Result<WeatherConfig, String> {
    let mut cfg = get_or_load_config(&state);
    cfg.pinned.retain(|p| !p.matches(&location));
    update_config(&state, cfg)
}

#[tauri::command]
pub fn set_weather_unit(
    unit: String,
    state: State<'_, WeatherState>,
) -> Result<WeatherConfig, String> {
    let mut cfg = get_or_load_config(&state);
    cfg.unit = if unit.eq_ignore_ascii_case("C") {
        "C".to_string()
    } else {
        "F".to_string()
    };
    update_config(&state, cfg)
}
