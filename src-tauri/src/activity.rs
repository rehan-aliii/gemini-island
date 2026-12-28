//! Unified activity state coordinator.
//!
//! Combines active AI process detection (`process.rs`), foreground Gemini window
//! detection (`launcher.rs`), real Windows SMTC media state (`media.rs`), and
//! real-time WASAPI audio peak detection (`audio.rs`) into a single `activity_state`
//! event emitted only when state meaningfully changes.

use crate::media::MediaTrack;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActivityState {
    pub mode: String,          // "idle" | "media" | "gemini"
    pub title: String,         // "" | track/video title or app name | "Antigravity" / "Gemini"
    pub source_app: String,    // "Spotify" | "YouTube" | "Audio" | "Antigravity" | "Gemini" | ""
    pub accent_kind: String,   // "idle" | "gemini" | "spotify" | "youtube" | "audio"
    pub is_playing: bool,
    pub audio_active: bool,
    pub gemini_active: bool,
    pub process_active: bool,
    pub process_label: Option<String>,
    pub gemini_elapsed_secs: u64,
    pub media: Option<MediaTrack>,
}

impl Default for ActivityState {
    fn default() -> Self {
        Self {
            mode: "idle".into(),
            title: String::new(),
            source_app: String::new(),
            accent_kind: "idle".into(),
            is_playing: false,
            audio_active: false,
            gemini_active: false,
            process_active: false,
            process_label: None,
            gemini_elapsed_secs: 0,
            media: None,
        }
    }
}

struct ActivityInner {
    media: Option<MediaTrack>,
    audio_active: bool,
    gemini_active: bool,
    ai_label: String,
    process_label: Option<String>,
    session_started_at: Option<Instant>,
    last_emitted: Option<ActivityState>,
}

pub struct ActivityCoordinator {
    inner: Mutex<ActivityInner>,
    pub smtc_playing: AtomicBool,
    session_active_flag: AtomicBool,
    timer_running: AtomicBool,
}

impl Default for ActivityCoordinator {
    fn default() -> Self {
        Self {
            inner: Mutex::new(ActivityInner {
                media: None,
                audio_active: false,
                gemini_active: false,
                ai_label: "Gemini".into(),
                process_label: None,
                session_started_at: None,
                last_emitted: None,
            }),
            smtc_playing: AtomicBool::new(false),
            session_active_flag: AtomicBool::new(false),
            timer_running: AtomicBool::new(false),
        }
    }
}

fn classify_media_accent(track: &MediaTrack) -> &'static str {
    let source_lower = track.source_app.to_ascii_lowercase();
    let title_lower = track.title.to_ascii_lowercase();
    let artist_lower = track.artist.to_ascii_lowercase();

    if source_lower.contains("spotify") {
        "spotify"
    } else if source_lower.contains("youtube")
        || title_lower.contains("youtube")
        || artist_lower.contains("youtube")
        || artist_lower.ends_with("- topic")
        || source_lower.contains("netflix")
        || source_lower.contains("twitch")
    {
        "youtube"
    } else {
        "audio"
    }
}

fn build_snapshot(inner: &ActivityInner) -> ActivityState {
    let media_playing = inner.media.as_ref().map(|m| m.is_playing).unwrap_or(false);
    let audio_active = inner.audio_active;
    let gemini_active = inner.gemini_active;
    let process_label = inner.process_label.clone();
    let process_active = process_label.is_some();

    let elapsed_secs = if process_active || gemini_active {
        inner
            .session_started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0)
    } else {
        0
    };

    // Priority 1: Active AI process (e.g., Antigravity, Gemini CLI, Ollama, Llama Server).
    if let Some(ref label) = process_label {
        return ActivityState {
            mode: "gemini".into(),
            title: label.clone(),
            source_app: label.clone(),
            accent_kind: "gemini".into(),
            is_playing: media_playing,
            audio_active,
            gemini_active: true,
            process_active: true,
            process_label: Some(label.clone()),
            gemini_elapsed_secs: elapsed_secs,
            media: inner.media.clone(),
        };
    }

    // Priority 2: Installed AI desktop app (or matching AI browser tab) in foreground.
    if gemini_active {
        let label = if inner.ai_label.trim().is_empty() {
            "Gemini".to_string()
        } else {
            inner.ai_label.clone()
        };
        return ActivityState {
            mode: "gemini".into(),
            title: label.clone(),
            source_app: label,
            accent_kind: "gemini".into(),
            is_playing: media_playing,
            audio_active,
            gemini_active: true,
            process_active: false,
            process_label: None,
            gemini_elapsed_secs: elapsed_secs,
            media: inner.media.clone(),
        };
    }

    // Priority 3: SMTC media playback OR WASAPI system audio peak > 0.015.
    if media_playing || audio_active {
        if let Some(ref track) = inner.media {
            if track.has_session && (!track.title.is_empty() || track.is_playing) {
                let title = if !track.title.is_empty() {
                    track.title.clone()
                } else if !track.source_app.is_empty() {
                    track.source_app.clone()
                } else {
                    "Playing Audio".into()
                };
                return ActivityState {
                    mode: "media".into(),
                    title,
                    source_app: if track.source_app.is_empty() {
                        "Audio".into()
                    } else {
                        track.source_app.clone()
                    },
                    accent_kind: classify_media_accent(track).into(),
                    is_playing: track.is_playing,
                    audio_active,
                    gemini_active: false,
                    process_active: false,
                    process_label: None,
                    gemini_elapsed_secs: 0,
                    media: Some(track.clone()),
                };
            }
        }

        return ActivityState {
            mode: "media".into(),
            title: "System Audio".into(),
            source_app: "Audio".into(),
            accent_kind: "audio".into(),
            is_playing: false,
            audio_active: true,
            gemini_active: false,
            process_active: false,
            process_label: None,
            gemini_elapsed_secs: 0,
            media: inner.media.clone(),
        };
    }

    ActivityState {
        mode: "idle".into(),
        title: String::new(),
        source_app: String::new(),
        accent_kind: "idle".into(),
        is_playing: false,
        audio_active: false,
        gemini_active: false,
        process_active: false,
        process_label: None,
        gemini_elapsed_secs: 0,
        media: inner.media.clone(),
    }
}

fn emit_if_changed(app: &AppHandle, state: &ActivityCoordinator) {
    let to_emit = {
        let mut inner = state.inner.lock().unwrap();
        let next = build_snapshot(&inner);
        let changed = inner
            .last_emitted
            .as_ref()
            .map(|prev| {
                prev.mode != next.mode
                    || prev.title != next.title
                    || prev.source_app != next.source_app
                    || prev.accent_kind != next.accent_kind
                    || prev.is_playing != next.is_playing
                    || prev.audio_active != next.audio_active
                    || prev.gemini_active != next.gemini_active
                    || prev.process_active != next.process_active
                    || prev.process_label != next.process_label
                    || prev.gemini_elapsed_secs != next.gemini_elapsed_secs
                    || prev.media.as_ref().map(|m| {
                        (
                            &m.title,
                            &m.artist,
                            &m.source_app,
                            m.is_playing,
                            m.thumbnail_base64.is_some(),
                        )
                    }) != next.media.as_ref().map(|m| {
                        (
                            &m.title,
                            &m.artist,
                            &m.source_app,
                            m.is_playing,
                            m.thumbnail_base64.is_some(),
                        )
                    })
            })
            .unwrap_or(true);
        if changed {
            inner.last_emitted = Some(next.clone());
            Some(next)
        } else {
            None
        }
    };

    if let Some(payload) = to_emit {
        let _ = app.emit("activity_state", payload);
    }
}

fn ensure_session_timer(app: &AppHandle, state: &ActivityCoordinator, active: bool) {
    state.session_active_flag.store(active, Ordering::Relaxed);
    if active && !state.timer_running.swap(true, Ordering::SeqCst) {
        let timer_app = app.clone();
        thread::Builder::new()
            .name("activity-session-timer".into())
            .spawn(move || loop {
                thread::sleep(Duration::from_secs(1));
                let st = timer_app.state::<ActivityCoordinator>();
                if !st.session_active_flag.load(Ordering::Relaxed) {
                    st.timer_running.store(false, Ordering::SeqCst);
                    break;
                }
                emit_if_changed(&timer_app, &st);
            })
            .ok();
    }
}

pub fn current_state(app: &AppHandle) -> ActivityState {
    let state = app.state::<ActivityCoordinator>();
    let inner = state.inner.lock().unwrap();
    build_snapshot(&inner)
}

pub fn update_media(app: &AppHandle, track: MediaTrack) {
    let state = app.state::<ActivityCoordinator>();
    state.smtc_playing.store(track.is_playing, Ordering::Relaxed);
    {
        let mut inner = state.inner.lock().unwrap();
        inner.media = Some(track);
    }
    emit_if_changed(app, &state);
}

pub fn update_audio_active(app: &AppHandle, active: bool) {
    let state = app.state::<ActivityCoordinator>();
    let changed = {
        let mut inner = state.inner.lock().unwrap();
        if inner.audio_active != active {
            inner.audio_active = active;
            true
        } else {
            false
        }
    };
    if changed {
        emit_if_changed(app, &state);
    }
}

pub fn update_gemini_active(app: &AppHandle, active: bool, ai_label: &str) {
    let state = app.state::<ActivityCoordinator>();
    let (changed, any_session) = {
        let mut inner = state.inner.lock().unwrap();
        let was_any = inner.gemini_active || inner.process_label.is_some();
        let next_label = if ai_label.trim().is_empty() {
            "Gemini"
        } else {
            ai_label.trim()
        };
        let changed = inner.gemini_active != active || inner.ai_label != next_label;
        inner.gemini_active = active;
        inner.ai_label = next_label.to_string();
        let now_any = inner.gemini_active || inner.process_label.is_some();
        if now_any && !was_any {
            inner.session_started_at = Some(Instant::now());
        } else if !now_any {
            inner.session_started_at = None;
        }
        (changed, now_any)
    };

    ensure_session_timer(app, &state, any_session);
    if changed {
        emit_if_changed(app, &state);
    }
}

pub fn update_process_active(app: &AppHandle, label: Option<String>) {
    let state = app.state::<ActivityCoordinator>();
    let (changed, any_session) = {
        let mut inner = state.inner.lock().unwrap();
        let was_any = inner.gemini_active || inner.process_label.is_some();
        let changed = inner.process_label != label;
        let label_changed = changed && label.is_some();
        inner.process_label = label;
        let now_any = inner.gemini_active || inner.process_label.is_some();
        if now_any && (!was_any || label_changed) {
            inner.session_started_at = Some(Instant::now());
        } else if !now_any {
            inner.session_started_at = None;
        }
        (changed, now_any)
    };

    ensure_session_timer(app, &state, any_session);
    if changed {
        emit_if_changed(app, &state);
    }
}

pub fn is_smtc_playing(app: &AppHandle) -> bool {
    app.state::<ActivityCoordinator>()
        .smtc_playing
        .load(Ordering::Relaxed)
}

#[tauri::command]
pub fn get_activity_state(app: AppHandle) -> ActivityState {
    current_state(&app)
}
