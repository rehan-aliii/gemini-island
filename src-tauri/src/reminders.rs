//! Lightweight persistent Periodic Micro-Reminders (`%APPDATA%\gemini-island\reminders.json`).
//! Isolated cleanly in `--demo` mode (never touches personal `%APPDATA%` data).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

pub const DEFAULT_INTERVAL_MINUTES: u32 = 60;
const MIN_INTERVAL_MINUTES: u32 = 1;
const MAX_INTERVAL_MINUTES: u32 = 1440; // 24 hours

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderTask {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub remind_enabled: bool,
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
    #[serde(default)]
    pub next_remind_at: Option<u64>,
    #[serde(default)]
    pub created_at: u64,
}

fn default_interval() -> u32 {
    DEFAULT_INTERVAL_MINUTES
}

#[derive(Default)]
pub struct RemindersState {
    demo_tasks: Mutex<Option<Vec<ReminderTask>>>,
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

fn reminders_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("reminders.json"))
}

fn clamp_interval(minutes: u32) -> u32 {
    minutes.clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES)
}

fn build_demo_reminders() -> Vec<ReminderTask> {
    let now = now_unix_secs();
    vec![
        ReminderTask {
            id: "demo-rem-1".to_string(),
            title: "Stretch & rest eyes".to_string(),
            completed: false,
            remind_enabled: true,
            interval_minutes: 60,
            next_remind_at: Some(now + 1800),
            created_at: now.saturating_sub(3600),
        },
        ReminderTask {
            id: "demo-rem-2".to_string(),
            title: "Submit lab reflection".to_string(),
            completed: false,
            remind_enabled: true,
            interval_minutes: 120,
            next_remind_at: Some(now + 5400),
            created_at: now.saturating_sub(1800),
        },
        ReminderTask {
            id: "demo-rem-3".to_string(),
            title: "Push prototype screenshots".to_string(),
            completed: false,
            remind_enabled: false,
            interval_minutes: 60,
            next_remind_at: None,
            created_at: now.saturating_sub(900),
        },
    ]
}

fn load_from_disk_and_normalize() -> Vec<ReminderTask> {
    let Some(path) = reminders_path() else {
        return Vec::new();
    };
    let mut items: Vec<ReminderTask> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let now = now_unix_secs();
    let mut dirty = false;
    for item in &mut items {
        let clamped = clamp_interval(item.interval_minutes);
        if clamped != item.interval_minutes {
            item.interval_minutes = clamped;
            dirty = true;
        }
        if item.completed || !item.remind_enabled {
            if item.next_remind_at.is_some() {
                item.next_remind_at = None;
                dirty = true;
            }
        } else {
            // Recalculate cleanly on app launch so stale past-due timestamps don't ambush boot.
            match item.next_remind_at {
                None => {
                    item.next_remind_at = Some(now + u64::from(item.interval_minutes) * 60);
                    dirty = true;
                }
                Some(ts) if ts <= now => {
                    item.next_remind_at = Some(now + u64::from(item.interval_minutes) * 60);
                    dirty = true;
                }
                Some(_) => {}
            }
        }
    }

    if dirty {
        save_to_disk(&items);
    }
    items
}

fn save_to_disk(items: &[ReminderTask]) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = reminders_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = fs::write(path, json);
    }
}

fn read_all(state: &RemindersState) -> Vec<ReminderTask> {
    if crate::is_demo_mode() {
        let mut guard = state.demo_tasks.lock().unwrap();
        if guard.is_none() {
            *guard = Some(build_demo_reminders());
        }
        return guard.clone().unwrap_or_default();
    }
    load_from_disk_and_normalize()
}

fn write_all(state: &RemindersState, items: &[ReminderTask]) {
    if crate::is_demo_mode() {
        *state.demo_tasks.lock().unwrap() = Some(items.to_vec());
        return;
    }
    save_to_disk(items);
}

fn load_raw_for_mutation(state: &RemindersState) -> Vec<ReminderTask> {
    if crate::is_demo_mode() {
        return read_all(state);
    }
    let Some(path) = reminders_path() else {
        return Vec::new();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn load_reminders(state: State<'_, RemindersState>) -> Vec<ReminderTask> {
    read_all(&state)
}

#[tauri::command]
pub fn add_reminder(
    title: String,
    remind_enabled: Option<bool>,
    interval_minutes: Option<u32>,
    state: State<'_, RemindersState>,
) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let clean = title.trim();
    if clean.is_empty() {
        return items;
    }
    let now = now_unix_secs();
    let enabled = remind_enabled.unwrap_or(false);
    let interval = clamp_interval(interval_minutes.unwrap_or(DEFAULT_INTERVAL_MINUTES));
    let task = ReminderTask {
        id: format!("rem-{}", now_unix_ms()),
        title: clean.to_string(),
        completed: false,
        remind_enabled: enabled,
        interval_minutes: interval,
        next_remind_at: if enabled {
            Some(now + u64::from(interval) * 60)
        } else {
            None
        },
        created_at: now,
    };
    items.insert(0, task);
    write_all(&state, &items);
    items
}

#[tauri::command]
pub fn toggle_reminder_complete(id: String, state: State<'_, RemindersState>) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let now = now_unix_secs();
    if let Some(item) = items.iter_mut().find(|t| t.id == id) {
        item.completed = !item.completed;
        if item.completed {
            item.next_remind_at = None;
        } else if item.remind_enabled {
            item.next_remind_at = Some(now + u64::from(clamp_interval(item.interval_minutes)) * 60);
        }
        write_all(&state, &items);
    }
    items
}

#[tauri::command]
pub fn toggle_reminder_bell(id: String, state: State<'_, RemindersState>) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let now = now_unix_secs();
    if let Some(item) = items.iter_mut().find(|t| t.id == id) {
        item.remind_enabled = !item.remind_enabled;
        if item.remind_enabled && !item.completed {
            item.next_remind_at = Some(now + u64::from(clamp_interval(item.interval_minutes)) * 60);
        } else {
            item.next_remind_at = None;
        }
        write_all(&state, &items);
    }
    items
}

#[tauri::command]
pub fn set_reminder_interval(
    id: String,
    interval_minutes: u32,
    state: State<'_, RemindersState>,
) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let now = now_unix_secs();
    let interval = clamp_interval(interval_minutes);
    if let Some(item) = items.iter_mut().find(|t| t.id == id) {
        item.interval_minutes = interval;
        if item.remind_enabled && !item.completed {
            item.next_remind_at = Some(now + u64::from(interval) * 60);
        }
        write_all(&state, &items);
    }
    items
}

#[tauri::command]
pub fn snooze_reminder(id: String, state: State<'_, RemindersState>) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let now = now_unix_secs();
    if let Some(item) = items.iter_mut().find(|t| t.id == id) {
        if item.remind_enabled && !item.completed {
            item.next_remind_at = Some(now + u64::from(clamp_interval(item.interval_minutes)) * 60);
        }
        write_all(&state, &items);
    }
    items
}

#[tauri::command]
pub fn delete_reminder(id: String, state: State<'_, RemindersState>) -> Vec<ReminderTask> {
    let mut items = load_raw_for_mutation(&state);
    let before = items.len();
    items.retain(|t| t.id != id);
    if items.len() != before {
        write_all(&state, &items);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_intervals_safely() {
        assert_eq!(clamp_interval(0), 1);
        assert_eq!(clamp_interval(1), 1);
        assert_eq!(clamp_interval(60), 60);
        assert_eq!(clamp_interval(5000), 1440);
    }

    #[test]
    fn serializes_camel_case_schema() {
        let task = ReminderTask {
            id: "t1".to_string(),
            title: "Drink water".to_string(),
            completed: false,
            remind_enabled: true,
            interval_minutes: 60,
            next_remind_at: Some(1_800_000_000),
            created_at: 1_799_996_400,
        };
        let json = serde_json::to_string(&task).unwrap();
        assert!(json.contains("\"remindEnabled\":true"));
        assert!(json.contains("\"intervalMinutes\":60"));
        assert!(json.contains("\"nextRemindAt\":1800000000"));
        assert!(json.contains("\"createdAt\":1799996400"));
    }
}
