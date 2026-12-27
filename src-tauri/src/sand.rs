//! Persistent cumulative Lock-In sand timer storage (`%APPDATA%\gemini-island\focus_sand.json`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandTagEntry {
    pub label: String,
    pub category: String, // "class" | "extracurricular" | "general"
    pub color: String,
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandSessionLog {
    pub label: String,
    pub category: String,
    pub color: String,
    pub seconds: u64,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSandData {
    #[serde(default)]
    pub total_seconds: u64,
    #[serde(default)]
    pub session_count: u64,
    #[serde(default)]
    pub by_tag: HashMap<String, SandTagEntry>,
    #[serde(default)]
    pub sessions: Vec<SandSessionLog>,
}

fn sand_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("focus_sand.json"))
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_sand_from_disk() -> FocusSandData {
    if crate::is_demo_mode() {
        return FocusSandData::default();
    }
    let Some(path) = sand_path() else {
        return FocusSandData::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<FocusSandData>(&raw).ok())
        .map(|mut data| {
            // Backfill session_count if upgrading from an older focus_sand.json without it.
            if data.session_count == 0 && !data.sessions.is_empty() {
                data.session_count = data.sessions.len() as u64;
            } else if data.session_count == 0 && data.total_seconds > 0 {
                data.session_count = data.by_tag.values().filter(|e| e.seconds > 0).count().max(1) as u64;
            }
            data
        })
        .unwrap_or_default()
}

fn save_sand_to_disk(data: &FocusSandData) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = sand_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = fs::write(path, json);
    }
}

#[tauri::command]
pub fn load_focus_sand() -> FocusSandData {
    load_sand_from_disk()
}

#[tauri::command]
pub fn record_focus_sand_session(
    label: String,
    category: String,
    color: String,
    seconds: u64,
) -> FocusSandData {
    let mut data = load_sand_from_disk();
    if seconds == 0 {
        return data;
    }

    let clean_label = {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            "General".to_string()
        } else {
            trimmed.to_string()
        }
    };
    let clean_cat = match category.trim().to_ascii_lowercase().as_str() {
        "class" => "class",
        "extracurricular" => "extracurricular",
        _ => "general",
    }
    .to_string();
    let clean_color = {
        let c = color.trim();
        if c.is_empty() {
            "#FFFFFF".to_string()
        } else {
            c.to_string()
        }
    };

    let key = format!("{}:{}", clean_cat, clean_label.to_lowercase());
    data.total_seconds = data.total_seconds.saturating_add(seconds);
    data.session_count = data.session_count.saturating_add(1);

    let entry = data.by_tag.entry(key).or_insert(SandTagEntry {
        label: clean_label.clone(),
        category: clean_cat.clone(),
        color: clean_color.clone(),
        seconds: 0,
    });
    entry.seconds = entry.seconds.saturating_add(seconds);
    if !clean_color.is_empty() {
        entry.color = clean_color.clone();
    }

    data.sessions.push(SandSessionLog {
        label: clean_label,
        category: clean_cat,
        color: clean_color,
        seconds,
        timestamp: now_unix_secs(),
    });
    // Keep log bounded to latest 500 sessions so the JSON stays tiny.
    if data.sessions.len() > 500 {
        let drain_count = data.sessions.len() - 500;
        data.sessions.drain(0..drain_count);
    }

    save_sand_to_disk(&data);
    data
}

#[tauri::command]
pub fn reset_focus_sand() -> FocusSandData {
    let empty = FocusSandData::default();
    save_sand_to_disk(&empty);
    empty
}
