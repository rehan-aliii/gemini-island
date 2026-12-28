//! Real Windows SMTC (System Media Transport Controls) listener & transport controls.
//!
//! Uses `GlobalSystemMediaTransportControlsSessionManager` on a dedicated COM MTA thread
//! subscribed to session/property/playback/timeline events (zero busy polling).
//! Thumbnails are fetched and base64-encoded ONLY when the active track changes.

use serde::{Deserialize, Serialize};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Mutex;
use std::thread;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaTrack {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub source_app: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub duration_secs: u64,
    pub position_secs: u64,
    pub is_playing: bool,
    pub thumbnail_base64: Option<String>,
    pub accent_from: String,
    pub accent_to: String,
}

impl Default for MediaTrack {
    fn default() -> Self {
        Self {
            has_session: false,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            source: String::new(),
            source_app: String::new(),
            duration_ms: 0,
            position_ms: 0,
            duration_secs: 0,
            position_secs: 0,
            is_playing: false,
            thumbnail_base64: None,
            accent_from: "#6366F1".into(),
            accent_to: "#A855F7".into(),
        }
    }
}

enum MediaCmd {
    PlayPause,
    Next,
    Previous,
    Seek(u64), // position in ms
    Refresh,
}

pub struct MediaState {
    latest: Mutex<MediaTrack>,
    cmd_tx: Mutex<Option<SyncSender<MediaCmd>>>,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            latest: Mutex::new(MediaTrack::default()),
            cmd_tx: Mutex::new(None),
        }
    }
}

fn friendly_source_name(aumid: &str) -> (String, String, String) {
    let lower = aumid.to_ascii_lowercase();
    if lower.contains("spotify") {
        ("Spotify".into(), "#10B981".into(), "#34D399".into())
    } else if lower.contains("brave") {
        ("Brave".into(), "#F97316".into(), "#EF4444".into())
    } else if lower.contains("chrome") {
        ("Chrome".into(), "#EF4444".into(), "#F97316".into())
    } else if lower.contains("msedge") || lower.contains("edge") {
        ("Edge".into(), "#0EA5E9".into(), "#6366F1".into())
    } else if lower.contains("firefox") {
        ("Firefox".into(), "#F97316".into(), "#EC4899".into())
    } else if lower.contains("vlc") {
        ("VLC".into(), "#F97316".into(), "#FBBF24".into())
    } else if lower.contains("musicbee") {
        ("MusicBee".into(), "#F59E0B".into(), "#FBBF24".into())
    } else if lower.contains("tidal") {
        ("TIDAL".into(), "#38BDF8".into(), "#818CF8".into())
    } else if lower.contains("applemusic") || lower.contains("itunes") {
        ("Apple Music".into(), "#FB7185".into(), "#F43F5E".into())
    } else if lower.contains("zunemusic") || lower.contains("mediaplayer") {
        ("Media Player".into(), "#6366F1".into(), "#A855F7".into())
    } else if lower.contains("opera") {
        ("Opera".into(), "#EF4444".into(), "#F43F5E".into())
    } else if lower.contains("vivaldi") {
        ("Vivaldi".into(), "#EF4444".into(), "#EC4899".into())
    } else if let Some(stem) = aumid
        .split('!')
        .next()
        .and_then(|s| s.rsplit('\\').next())
        .map(|s| s.trim_end_matches(".exe").trim_end_matches(".EXE"))
        .filter(|s| !s.is_empty())
    {
        let short = stem
            .split('.')
            .last()
            .unwrap_or(stem)
            .chars()
            .take(18)
            .collect::<String>();
        let mut chars = short.chars();
        let label = match chars.next() {
            Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
            None => "Media".into(),
        };
        (label, "#6366F1".into(), "#A855F7".into())
    } else {
        ("Media".into(), "#6366F1".into(), "#A855F7".into())
    }
}

#[cfg(target_os = "windows")]
mod winrt {
    use super::*;
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    use std::time::Duration;
    use tauri::{Emitter, Manager};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as SessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
        MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs,
        TimelinePropertiesChangedEventArgs,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    struct ThumbCache {
        key: String,
        data_url: Option<String>,
    }

    struct SessionSubscription {
        session: Session,
        aumid: String,
        tok_props: i64,
        tok_playback: i64,
        tok_timeline: i64,
    }

    impl SessionSubscription {
        fn unsubscribe(self) {
            let _ = self.session.RemoveMediaPropertiesChanged(self.tok_props);
            let _ = self.session.RemovePlaybackInfoChanged(self.tok_playback);
            let _ = self.session.RemoveTimelinePropertiesChanged(self.tok_timeline);
        }
    }

    fn read_thumbnail_data_url(thumb_ref: &IRandomAccessStreamReference) -> Option<String> {
        let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > 4 * 1024 * 1024 {
            return None;
        }
        let content_type = stream
            .ContentType()
            .ok()
            .map(|h| h.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "image/jpeg".into());

        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let to_read = size as u32;
        let loaded = reader.LoadAsync(to_read).ok()?.join().ok()?;
        if loaded == 0 {
            return None;
        }
        let mut bytes = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        let _ = reader.Close();

        // Downscale oversized album art to max 200x200 and encode as compact JPEG.
        if let Ok(img) = image::load_from_memory(&bytes) {
            let resized = if img.width() > 200 || img.height() > 200 {
                img.thumbnail(200, 200)
            } else {
                img
            };
            let rgb = resized.to_rgb8();
            let mut jpg = Vec::with_capacity(8192);
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80);
            if enc
                .encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                .is_ok()
            {
                let encoded = BASE64.encode(&jpg);
                return Some(format!("data:image/jpeg;base64,{encoded}"));
            }
        }

        // Fallback only if original image is already tiny (<= 64 KB).
        if bytes.len() <= 64 * 1024 {
            let encoded = BASE64.encode(&bytes);
            Some(format!("data:{content_type};base64,{encoded}"))
        } else {
            None
        }
    }

    fn choose_best_session(manager: &SessionManager) -> Option<Session> {
        // First prefer an actively playing session (handles e.g. Spotify playing while browser tab paused).
        if let Ok(sessions) = manager.GetSessions() {
            if let Ok(count) = sessions.Size() {
                for i in 0..count {
                    if let Ok(s) = sessions.GetAt(i) {
                        if let Ok(info) = s.GetPlaybackInfo() {
                            if info.PlaybackStatus().ok() == Some(PlaybackStatus::Playing) {
                                return Some(s);
                            }
                        }
                    }
                }
            }
        }
        manager.GetCurrentSession().ok()
    }

    fn read_session_track(session: &Session, cache: &mut ThumbCache) -> MediaTrack {
        let aumid = session
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let (mut source_app, mut accent_from, mut accent_to) = friendly_source_name(&aumid);

        let is_playing = session
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .map(|s| s == PlaybackStatus::Playing)
            .unwrap_or(false);

        let mut title = String::new();
        let mut artist = String::new();
        let mut album = String::new();
        let mut thumbnail_base64: Option<String> = None;

        if let Ok(props_op) = session.TryGetMediaPropertiesAsync() {
            if let Ok(props) = props_op.join() {
                title = props.Title().map(|h| h.to_string()).unwrap_or_default();
                artist = props.Artist().map(|h| h.to_string()).unwrap_or_default();
                album = props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();

                let cache_key = format!("{aumid}|{title}|{artist}|{album}");
                if cache.key == cache_key {
                    thumbnail_base64 = cache.data_url.clone();
                } else {
                    let fetched = props
                        .Thumbnail()
                        .ok()
                        .and_then(|t| read_thumbnail_data_url(&t));
                    cache.key = cache_key;
                    cache.data_url = fetched.clone();
                    thumbnail_base64 = fetched;
                }
            }
        }

        // Detect YouTube inside browser sessions for nicer badge & rim accent.
        let lower_title = title.to_ascii_lowercase();
        let lower_artist = artist.to_ascii_lowercase();
        let lower_source = source_app.to_ascii_lowercase();
        if (lower_source == "chrome"
            || lower_source == "brave"
            || lower_source == "edge"
            || lower_source == "firefox"
            || lower_source == "opera"
            || lower_source == "vivaldi")
            && (lower_title.contains("youtube")
                || lower_artist.contains("youtube")
                || lower_artist.ends_with("- topic"))
        {
            source_app = "YouTube".into();
            accent_from = "#EF4444".into();
            accent_to = "#F43F5E".into();
        }

        let (duration_ms, position_ms) = session
            .GetTimelineProperties()
            .map(|tl| {
                let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
                let dur_100ns = end.saturating_sub(start).max(0) as u64;
                let pos_100ns = pos.saturating_sub(start).max(0) as u64;
                let dur_ms = dur_100ns / 10_000;
                let pos_ms = pos_100ns / 10_000;
                (dur_ms, if dur_ms > 0 { pos_ms.min(dur_ms) } else { pos_ms })
            })
            .unwrap_or((0, 0));

        MediaTrack {
            has_session: true,
            title,
            artist,
            album,
            source: source_app.clone(),
            source_app,
            duration_ms,
            position_ms,
            duration_secs: duration_ms / 1000,
            position_secs: position_ms / 1000,
            is_playing,
            thumbnail_base64,
            accent_from,
            accent_to,
        }
    }

    fn subscribe_session(session: &Session, tx: &SyncSender<MediaCmd>) -> Option<SessionSubscription> {
        let aumid = session
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();

        let tx_p = tx.clone();
        let tok_props = session
            .MediaPropertiesChanged(&TypedEventHandler::<
                Session,
                MediaPropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_p.try_send(MediaCmd::Refresh);
                Ok(())
            }))
            .ok()?;

        let tx_b = tx.clone();
        let Ok(tok_playback) = session.PlaybackInfoChanged(&TypedEventHandler::<
            Session,
            PlaybackInfoChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_b.try_send(MediaCmd::Refresh);
            Ok(())
        })) else {
            let _ = session.RemoveMediaPropertiesChanged(tok_props);
            return None;
        };

        let tx_t = tx.clone();
        let Ok(tok_timeline) = session.TimelinePropertiesChanged(&TypedEventHandler::<
            Session,
            TimelinePropertiesChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_t.try_send(MediaCmd::Refresh);
            Ok(())
        })) else {
            let _ = session.RemoveMediaPropertiesChanged(tok_props);
            let _ = session.RemovePlaybackInfoChanged(tok_playback);
            return None;
        };

        Some(SessionSubscription {
            session: session.clone(),
            aumid,
            tok_props,
            tok_playback,
            tok_timeline,
        })
    }

    fn publish(app: &AppHandle, track: MediaTrack) {
        {
            let st = app.state::<MediaState>();
            let mut latest = st.latest.lock().unwrap();
            *latest = track.clone();
        }
        let _ = app.emit("media_state", &track);
        crate::activity::update_media(app, track);
    }

    pub fn spawn_smtc_worker(app: AppHandle) {
        let (tx, rx) = mpsc::sync_channel::<MediaCmd>(64);
        {
            let st = app.state::<MediaState>();
            let mut guard = st.cmd_tx.lock().unwrap();
            *guard = Some(tx.clone());
        }

        thread::Builder::new()
            .name("island-smtc".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

                let Ok(manager_op) = SessionManager::RequestAsync() else {
                    return;
                };
                let Ok(manager) = manager_op.join() else {
                    return;
                };

                let tx_cur = tx.clone();
                let _tok_cur = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = tx_cur.try_send(MediaCmd::Refresh);
                    Ok(())
                }));

                let mut active_sub: Option<SessionSubscription> = None;
                let mut thumb_cache = ThumbCache {
                    key: String::new(),
                    data_url: None,
                };
                // Initial read
                let sync_session = |sub: &mut Option<SessionSubscription>,
                                    cache: &mut ThumbCache,
                                    app_handle: &AppHandle,
                                    tx_ref: &SyncSender<MediaCmd>|
                 -> Option<Session> {
                    let best = choose_best_session(&manager);
                    let best_aumid = best
                        .as_ref()
                        .and_then(|s| s.SourceAppUserModelId().ok())
                        .map(|h| h.to_string())
                        .unwrap_or_default();

                    let same = sub
                        .as_ref()
                        .map(|cur| cur.aumid == best_aumid && !best_aumid.is_empty())
                        .unwrap_or(best.is_none());

                    if !same {
                        if let Some(old) = sub.take() {
                            old.unsubscribe();
                        }
                        if let Some(ref s) = best {
                            *sub = subscribe_session(s, tx_ref);
                        }
                    }

                    if let Some(ref s) = best {
                        let track = read_session_track(s, cache);
                        publish(app_handle, track);
                    } else {
                        cache.key.clear();
                        cache.data_url = None;
                        crate::lyrics::clear_cache(app_handle);
                        publish(app_handle, MediaTrack::default());
                    }
                    best
                };

                let mut current = sync_session(&mut active_sub, &mut thumb_cache, &app, &tx);
                let mut last_playing = current
                    .as_ref()
                    .and_then(|s| s.GetPlaybackInfo().ok())
                    .and_then(|i| i.PlaybackStatus().ok())
                    .map(|p| p == PlaybackStatus::Playing)
                    .unwrap_or(false);

                loop {
                    let wait = if last_playing {
                        Duration::from_secs(2)
                    } else {
                        Duration::from_secs(5)
                    };

                    match rx.recv_timeout(wait) {
                        Ok(cmd) => {
                            let target = current.clone().or_else(|| choose_best_session(&manager));
                            match cmd {
                                MediaCmd::PlayPause => {
                                    if let Some(s) = target {
                                        if let Ok(op) = s.TryTogglePlayPauseAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    thread::sleep(Duration::from_millis(80));
                                }
                                MediaCmd::Next => {
                                    if let Some(s) = target {
                                        if let Ok(op) = s.TrySkipNextAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    thread::sleep(Duration::from_millis(120));
                                }
                                MediaCmd::Previous => {
                                    if let Some(s) = target {
                                        if let Ok(op) = s.TrySkipPreviousAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    thread::sleep(Duration::from_millis(120));
                                }
                                MediaCmd::Seek(pos_ms) => {
                                    if let Some(s) = target {
                                        let ticks = (pos_ms as i64).saturating_mul(10_000);
                                        if let Ok(op) = s.TryChangePlaybackPositionAsync(ticks) {
                                            let _ = op.join();
                                        }
                                    }
                                    thread::sleep(Duration::from_millis(60));
                                }
                                MediaCmd::Refresh => {}
                            }
                            // Drain queued rapid refreshes to avoid redundant reads.
                            while let Ok(MediaCmd::Refresh) = rx.try_recv() {}
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }

                    current = sync_session(&mut active_sub, &mut thumb_cache, &app, &tx);
                    last_playing = current
                        .as_ref()
                        .and_then(|s| s.GetPlaybackInfo().ok())
                        .and_then(|i| i.PlaybackStatus().ok())
                        .map(|p| p == PlaybackStatus::Playing)
                        .unwrap_or(false);
                }
            })
            .ok();
    }
}

pub fn start_media_monitor(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    winrt::spawn_smtc_worker(app.clone());
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

fn send_cmd(state: &State<'_, MediaState>, cmd: MediaCmd) {
    if let Some(ref tx) = *state.cmd_tx.lock().unwrap() {
        let _ = tx.try_send(cmd);
    }
}

#[tauri::command]
pub fn get_media_state(state: State<'_, MediaState>) -> MediaTrack {
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
pub fn media_play_pause(state: State<'_, MediaState>) -> MediaTrack {
    send_cmd(&state, MediaCmd::PlayPause);
    let mut latest = state.latest.lock().unwrap();
    if latest.has_session {
        latest.is_playing = !latest.is_playing;
    }
    latest.clone()
}

#[tauri::command]
pub fn media_next(state: State<'_, MediaState>) -> MediaTrack {
    send_cmd(&state, MediaCmd::Next);
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
pub fn media_previous(state: State<'_, MediaState>) -> MediaTrack {
    send_cmd(&state, MediaCmd::Previous);
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
pub fn media_seek(position_ms: u64, state: State<'_, MediaState>) -> MediaTrack {
    send_cmd(&state, MediaCmd::Seek(position_ms));
    let mut latest = state.latest.lock().unwrap();
    let clamped = if latest.duration_ms > 0 {
        position_ms.min(latest.duration_ms)
    } else {
        position_ms
    };
    latest.position_ms = clamped;
    latest.position_secs = clamped / 1000;
    latest.clone()
}
