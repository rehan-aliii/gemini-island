//! Unified Task Reminder preferences (`%APPDATA%\gemini-island\task_reminders.json`).
//!
//! Works directly with the app's single existing Calendar Tasks list — zero duplicate
//! task stores. Persists the global "Remind me" toggle (off by default), interval in
//! minutes (default 60), optional per-task mute list, and next scheduled peek time.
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
pub struct TaskReminderPrefs {
    /// Global "Remind me" pill toggle (OFF by default until turned on).
    #[serde(default)]
    pub enabled: bool,
    /// Interval between gentle pill peeks (minutes, default 60).
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
    /// Optional task IDs explicitly muted by the user via the per-task bell icon.
    #[serde(default)]
    pub muted_task_ids: Vec<String>,
    /// Epoch seconds when the next pill peek should fire.
    #[serde(default)]
    pub next_remind_at: Option<u64>,
}

fn default_interval() -> u32 {
    DEFAULT_INTERVAL_MINUTES
}

impl Default for TaskReminderPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_minutes: DEFAULT_INTERVAL_MINUTES,
            muted_task_ids: Vec::new(),
            next_remind_at: None,
        }
    }
}

/// Legacy v2.0-preview item shape (used solely to read uncompleted titles for safe migration).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyReminderItem {
    title: String,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    remind_enabled: bool,
    #[serde(default = "default_interval")]
    interval_minutes: u32,
}

#[derive(Default)]
pub struct RemindersState {
    demo_prefs: Mutex<Option<TaskReminderPrefs>>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn prefs_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("task_reminders.json"))
}

fn legacy_reminders_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("reminders.json"))
}

pub fn clamp_interval(minutes: u32) -> u32 {
    minutes.clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES)
}

fn demo_default_prefs() -> TaskReminderPrefs {
    TaskReminderPrefs {
        enabled: false,
        interval_minutes: DEFAULT_INTERVAL_MINUTES,
        muted_task_ids: Vec::new(),
        next_remind_at: None,
    }
}

fn load_from_disk_and_normalize() -> TaskReminderPrefs {
    let Some(path) = prefs_path() else {
        return TaskReminderPrefs::default();
    };
    let mut dirty = false;
    let mut prefs: TaskReminderPrefs = if path.exists() {
        fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    } else {
        // Carry over interval/enabled state once if a legacy reminders.json existed.
        let mut initial = TaskReminderPrefs::default();
        if let Some(leg_path) = legacy_reminders_path() {
            if let Ok(raw) = fs::read_to_string(&leg_path) {
                if let Ok(legacy) = serde_json::from_str::<Vec<LegacyReminderItem>>(&raw) {
                    if let Some(armed) = legacy.iter().find(|i| !i.completed && i.remind_enabled) {
                        initial.enabled = true;
                        initial.interval_minutes = clamp_interval(armed.interval_minutes);
                        initial.next_remind_at =
                            Some(now_unix_secs() + u64::from(initial.interval_minutes) * 60);
                    }
                    dirty = true;
                }
            }
        }
        initial
    };

    let now = now_unix_secs();
    let clamped = clamp_interval(prefs.interval_minutes);
    if clamped != prefs.interval_minutes {
        prefs.interval_minutes = clamped;
        dirty = true;
    }

    if !prefs.enabled {
        if prefs.next_remind_at.is_some() {
            prefs.next_remind_at = None;
            dirty = true;
        }
    } else {
        // Recalculate cleanly on app launch so stale past-due timestamps don't ambush boot.
        match prefs.next_remind_at {
            None => {
                prefs.next_remind_at = Some(now + u64::from(prefs.interval_minutes) * 60);
                dirty = true;
            }
            Some(ts) if ts <= now => {
                prefs.next_remind_at = Some(now + u64::from(prefs.interval_minutes) * 60);
                dirty = true;
            }
            Some(_) => {}
        }
    }

    if dirty {
        save_to_disk(&prefs);
    }
    prefs
}

fn load_raw_for_mutation(state: &RemindersState) -> TaskReminderPrefs {
    if crate::is_demo_mode() {
        let mut guard = state.demo_prefs.lock().unwrap();
        if guard.is_none() {
            *guard = Some(demo_default_prefs());
        }
        return guard.clone().unwrap_or_default();
    }
    let Some(path) = prefs_path() else {
        return TaskReminderPrefs::default();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_to_disk(prefs: &TaskReminderPrefs) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = prefs_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = fs::write(path, json);
    }
}

fn write_prefs(state: &RemindersState, prefs: &TaskReminderPrefs) {
    if crate::is_demo_mode() {
        *state.demo_prefs.lock().unwrap() = Some(prefs.clone());
        return;
    }
    save_to_disk(prefs);
}

#[tauri::command]
pub fn load_task_reminder_prefs(state: State<'_, RemindersState>) -> TaskReminderPrefs {
    if crate::is_demo_mode() {
        let mut guard = state.demo_prefs.lock().unwrap();
        if guard.is_none() {
            *guard = Some(demo_default_prefs());
        }
        return guard.clone().unwrap_or_default();
    }
    load_from_disk_and_normalize()
}

#[tauri::command]
pub fn set_task_reminders_enabled(
    enabled: bool,
    state: State<'_, RemindersState>,
) -> TaskReminderPrefs {
    let mut prefs = load_raw_for_mutation(&state);
    prefs.enabled = enabled;
    prefs.next_remind_at = if enabled {
        Some(now_unix_secs() + u64::from(clamp_interval(prefs.interval_minutes)) * 60)
    } else {
        None
    };
    write_prefs(&state, &prefs);
    prefs
}

#[tauri::command]
pub fn set_task_reminder_interval(
    interval_minutes: u32,
    state: State<'_, RemindersState>,
) -> TaskReminderPrefs {
    let mut prefs = load_raw_for_mutation(&state);
    let clamped = clamp_interval(interval_minutes);
    prefs.interval_minutes = clamped;
    prefs.next_remind_at = if prefs.enabled {
        Some(now_unix_secs() + u64::from(clamped) * 60)
    } else {
        None
    };
    write_prefs(&state, &prefs);
    prefs
}

#[tauri::command]
pub fn toggle_task_reminder_mute(
    task_id: String,
    state: State<'_, RemindersState>,
) -> TaskReminderPrefs {
    let mut prefs = load_raw_for_mutation(&state);
    let clean = task_id.trim();
    if !clean.is_empty() {
        if let Some(pos) = prefs.muted_task_ids.iter().position(|id| id == clean) {
            prefs.muted_task_ids.remove(pos);
        } else {
            prefs.muted_task_ids.push(clean.to_string());
        }
        // Keep bounded so JSON stays tiny over long periods.
        if prefs.muted_task_ids.len() > 200 {
            let drain = prefs.muted_task_ids.len() - 200;
            prefs.muted_task_ids.drain(0..drain);
        }
        write_prefs(&state, &prefs);
    }
    prefs
}

#[tauri::command]
pub fn snooze_task_reminders(state: State<'_, RemindersState>) -> TaskReminderPrefs {
    let mut prefs = load_raw_for_mutation(&state);
    if prefs.enabled {
        prefs.next_remind_at =
            Some(now_unix_secs() + u64::from(clamp_interval(prefs.interval_minutes)) * 60);
        write_prefs(&state, &prefs);
    }
    prefs
}

/// Returns uncompleted task titles from any legacy `reminders.json` so the frontend
/// can offer/complete one-time migration cleanly into the unified Calendar Tasks list
/// (preserving existing `%APPDATA%\gemini-island\reminders.json` untouched if offline).
#[tauri::command]
pub fn pop_legacy_reminder_titles() -> Vec<String> {
    if crate::is_demo_mode() {
        return Vec::new();
    }
    let Some(path) = legacy_reminders_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(items) = serde_json::from_str::<Vec<LegacyReminderItem>>(&raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter(|i| !i.completed && !i.title.trim().is_empty())
        .map(|i| i.title.trim().to_string())
        .collect()
}

/// Marks legacy `reminders.json` as migrated by removing it ONLY after its tasks
/// were confirmed saved in the unified Calendar Tasks list.
#[tauri::command]
pub fn clear_legacy_reminders_file() {
    if crate::is_demo_mode() {
        return;
    }
    if let Some(path) = legacy_reminders_path() {
        let _ = fs::remove_file(path);
    }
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
    fn defaults_off_with_60m_interval() {
        let prefs = TaskReminderPrefs::default();
        assert!(!prefs.enabled);
        assert_eq!(prefs.interval_minutes, 60);
        assert!(prefs.muted_task_ids.is_empty());
        assert!(prefs.next_remind_at.is_none());
    }

    #[test]
    fn serializes_camel_case_schema() {
        let prefs = TaskReminderPrefs {
            enabled: true,
            interval_minutes: 30,
            muted_task_ids: vec!["abc".to_string()],
            next_remind_at: Some(1_800_000_000),
        };
        let json = serde_json::to_string(&prefs).unwrap();
        assert!(json.contains("\"enabled\":true"));
        assert!(json.contains("\"intervalMinutes\":30"));
        assert!(json.contains("\"mutedTaskIds\":[\"abc\"]"));
        assert!(json.contains("\"nextRemindAt\":1800000000"));
    }
}
