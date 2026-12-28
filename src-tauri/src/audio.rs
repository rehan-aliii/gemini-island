//! Real Windows Core Audio (WASAPI) volume control, mute toggle, peak metering,
//! and real >100% Volume Boost via Equalizer APO.
//!
//! - Uses `IMMDeviceEnumerator` + `IAudioEndpointVolume` for real 0-100% system volume & mute.
//! - Uses Equalizer APO (`C:\Program Files\EqualizerAPO\config\config.txt` +
//!   `Include: gemini-island-boost.txt`) for real 100-150% boost (`0.0 dB` -> `+12.0 dB`).
//!   Resets cleanly to `Preamp: 0.0 dB` on <=100% and on app quit.
//! - Uses `IAudioMeterInformation::GetPeakValue()` to detect ANY active audio/video even when
//!   SMTC is silent, and streams `audio_level` events at ~24fps ONLY while sound/media is active.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, State};

pub const MAX_VOLUME_PERCENT: u32 = 150;
pub const MAX_BOOST_DB: f32 = 12.0;
pub const AUDIO_ACTIVE_THRESHOLD: f32 = 0.015;

const EQ_APO_CONFIG_PATH: &str = r"C:\Program Files\EqualizerAPO\config\config.txt";
const EQ_APO_BOOST_FILE: &str = r"C:\Program Files\EqualizerAPO\config\gemini-island-boost.txt";
const EQ_APO_INCLUDE_LINE: &str = "Include: gemini-island-boost.txt";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSnapshot {
    pub volume_percent: u32,
    pub muted: bool,
    pub boost_active: bool,
    pub boost_available: bool,
    pub boost_db: f32,
    pub boost_status: Option<String>,
    pub device_name: String,
    pub audio_device_name: String,
    pub audio_device_battery: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelPayload {
    pub peak: f32,
    pub levels: [f32; 5],
}

pub struct AudioState {
    inner: Mutex<AudioSnapshot>,
}

impl Default for AudioState {
    fn default() -> Self {
        let (available, status) = check_eq_apo_writable();
        Self {
            inner: Mutex::new(AudioSnapshot {
                volume_percent: 50,
                muted: false,
                boost_active: false,
                boost_available: available,
                boost_db: 0.0,
                boost_status: status,
                device_name: "Default Output".into(),
                audio_device_name: "Default Output".into(),
                audio_device_battery: None,
            }),
        }
    }
}

fn boost_db_for_percent(percent: u32) -> f32 {
    if percent <= 100 {
        0.0
    } else {
        let ratio = ((percent.min(MAX_VOLUME_PERCENT) - 100) as f32) / 50.0;
        (ratio * MAX_BOOST_DB).clamp(0.0, MAX_BOOST_DB)
    }
}

fn check_eq_apo_writable() -> (bool, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        let cfg_path = Path::new(EQ_APO_CONFIG_PATH);
        if !cfg_path.is_file() {
            return (false, Some("not_installed".into()));
        }
        // Test whether config.txt is accessible for reading and boost file can be written.
        let Ok(existing) = fs::read_to_string(cfg_path) else {
            return (false, Some("no_permission".into()));
        };
        let has_include = existing
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case(EQ_APO_INCLUDE_LINE));
        if !has_include {
            if fs::OpenOptions::new().append(true).open(cfg_path).is_err() {
                return (false, Some("no_permission".into()));
            }
        }
        let boost_path = Path::new(EQ_APO_BOOST_FILE);
        if boost_path.exists() {
            if fs::OpenOptions::new().write(true).open(boost_path).is_err() {
                return (false, Some("no_permission".into()));
            }
        }
        (true, None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        (false, Some("not_installed".into()))
    }
}

/// Safely ensures `gemini-island-boost.txt` exists with `Preamp: +X.X dB` AND ensures
/// `Include: gemini-island-boost.txt` is appended once to Equalizer APO's `config.txt`
/// without ever overwriting existing user rules.
pub fn write_eq_apo_boost(db: f32) -> (bool, f32, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        let cfg_path = Path::new(EQ_APO_CONFIG_PATH);
        if !cfg_path.is_file() {
            return (false, 0.0, Some("not_installed".into()));
        }

        let clamped_db = ((db.clamp(0.0, MAX_BOOST_DB)) * 10.0).round() / 10.0;
        let preamp_line = if clamped_db > 0.0 {
            format!("Preamp: +{clamped_db:.1} dB\n")
        } else {
            "Preamp: 0.0 dB\n".to_string()
        };

        // Always write boost include file FIRST so config.txt never points at a missing file.
        if fs::write(EQ_APO_BOOST_FILE, preamp_line).is_err() {
            return (false, 0.0, Some("no_permission".into()));
        }

        let Ok(existing) = fs::read_to_string(cfg_path) else {
            return (false, 0.0, Some("no_permission".into()));
        };

        let already_included = existing
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case(EQ_APO_INCLUDE_LINE));

        if !already_included {
            let mut updated = existing;
            if !updated.is_empty() && !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(EQ_APO_INCLUDE_LINE);
            updated.push('\n');
            if fs::write(cfg_path, updated).is_err() {
                return (false, 0.0, Some("no_permission".into()));
            }
        }

        (true, clamped_db, None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = db;
        (false, 0.0, Some("not_installed".into()))
    }
}

/// Resets `gemini-island-boost.txt` back to `Preamp: 0.0 dB` cleanly on app quit so audio
/// never stays stuck boosted after Gemini Island exits.
pub fn reset_eq_apo_boost_on_exit() {
    #[cfg(target_os = "windows")]
    {
        let boost_path = Path::new(EQ_APO_BOOST_FILE);
        if boost_path.is_file() {
            let _ = fs::write(boost_path, "Preamp: 0.0 dB\n");
        }
    }
}

#[cfg(target_os = "windows")]
mod wasapi {
    use super::*;
    use std::thread;
    use std::time::{Duration, Instant};
    use tauri::{Emitter, Manager};
    use windows::core::GUID;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };

    // PKEY_Device_ContainerId: {8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6C}, pid 2
    const PKEY_DEVICE_CONTAINER_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x8C7ED206_3F8A_4827_B3AB_AE9E1FAEFC6C),
        pid: 2,
    };

    struct EndpointHandles {
        device_name: String,
        container_id: Option<String>,
        volume: IAudioEndpointVolume,
        meter: IAudioMeterInformation,
    }

    fn read_endpoint_metadata(device: &IMMDevice) -> (String, Option<String>) {
        unsafe {
            let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
                return ("Default Output".into(), None);
            };
            let name = store
                .GetValue(&PKEY_Device_FriendlyName)
                .ok()
                .map(|v| v.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Default Output".into());
            let container_id = store
                .GetValue(&PKEY_DEVICE_CONTAINER_ID)
                .ok()
                .map(|v| v.to_string().trim().to_ascii_lowercase())
                .filter(|s| s.starts_with('{') && s.ends_with('}'));
            (name, container_id)
        }
    }

    fn open_default_endpoint() -> Option<EndpointHandles> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()?;
            let (device_name, container_id) = read_endpoint_metadata(&device);
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None).ok()?;
            Some(EndpointHandles {
                device_name,
                container_id,
                volume,
                meter,
            })
        }
    }

    fn query_bt_battery(ep: &EndpointHandles) -> Option<u8> {
        crate::bluetooth::query_battery_for_endpoint(&ep.device_name, ep.container_id.as_deref())
            .map(|m| m.percent)
    }

    struct ComInitGuard {
        should_uninit: bool,
    }

    impl ComInitGuard {
        fn new() -> Self {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self {
                should_uninit: hr.is_ok(),
            }
        }
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
            }
        }
    }

    pub fn read_system_snapshot(boost_override: Option<u32>) -> Option<AudioSnapshot> {
        let _com = ComInitGuard::new();
        unsafe {
            let ep = open_default_endpoint()?;
            let scalar = ep.volume.GetMasterVolumeLevelScalar().ok()?;
            let muted = ep.volume.GetMute().ok()?.as_bool();
            let hw_pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u32;
            let (boost_available, boost_status) = check_eq_apo_writable();
            let volume_percent = match boost_override {
                Some(b) if b > 100 && hw_pct >= 99 && !muted && boost_available => {
                    b.min(MAX_VOLUME_PERCENT)
                }
                _ => hw_pct,
            };
            let boost_active = !muted && volume_percent > 100 && boost_available;
            let boost_db = if boost_active {
                boost_db_for_percent(volume_percent)
            } else {
                0.0
            };
            let clean_name = crate::bluetooth::clean_device_name(&ep.device_name);
            let bt_battery = query_bt_battery(&ep);
            Some(AudioSnapshot {
                volume_percent,
                muted,
                boost_active,
                boost_available,
                boost_db,
                boost_status,
                device_name: ep.device_name,
                audio_device_name: clean_name,
                audio_device_battery: bt_battery,
            })
        }
    }

    pub fn write_system_volume(percent: u32, cached_battery: Option<u8>) -> Option<AudioSnapshot> {
        let _com = ComInitGuard::new();
        unsafe {
            let ep = open_default_endpoint()?;
            let requested = percent.min(MAX_VOLUME_PERCENT);

            let (boost_available, boost_db, boost_status) = if requested > 100 {
                write_eq_apo_boost(boost_db_for_percent(requested))
            } else {
                // Only touch APO file if it already exists or is installed.
                let (avail, status) = check_eq_apo_writable();
                if avail && Path::new(EQ_APO_BOOST_FILE).is_file() {
                    let _ = write_eq_apo_boost(0.0);
                }
                (avail, 0.0, status)
            };

            let effective_percent = if requested > 100 && !boost_available {
                100
            } else {
                requested
            };

            let hw_scalar = (effective_percent.min(100) as f32) / 100.0;
            let _ = ep.volume.SetMasterVolumeLevelScalar(hw_scalar, std::ptr::null());
            let mut muted = ep.volume.GetMute().ok().map(|b| b.as_bool()).unwrap_or(false);
            if effective_percent > 0 && muted {
                let _ = ep.volume.SetMute(false, std::ptr::null());
                muted = false;
            }
            let clean_name = crate::bluetooth::clean_device_name(&ep.device_name);
            Some(AudioSnapshot {
                volume_percent: effective_percent,
                muted,
                boost_active: !muted && effective_percent > 100 && boost_available,
                boost_available,
                boost_db: if muted { 0.0 } else { boost_db },
                boost_status,
                device_name: ep.device_name,
                audio_device_name: clean_name,
                audio_device_battery: cached_battery,
            })
        }
    }

    pub fn write_toggle_mute(current_boost: Option<u32>, cached_battery: Option<u8>) -> Option<AudioSnapshot> {
        let _com = ComInitGuard::new();
        unsafe {
            let ep = open_default_endpoint()?;
            let cur_muted = ep.volume.GetMute().ok().map(|b| b.as_bool()).unwrap_or(false);
            let next_muted = !cur_muted;
            let _ = ep.volume.SetMute(next_muted, std::ptr::null());
            let scalar = ep.volume.GetMasterVolumeLevelScalar().ok().unwrap_or(0.5);
            let hw_pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u32;
            let (boost_available, boost_status) = check_eq_apo_writable();
            let volume_percent = match current_boost {
                Some(b) if b > 100 && hw_pct >= 99 && boost_available => {
                    b.min(MAX_VOLUME_PERCENT)
                }
                _ => hw_pct,
            };
            let boost_active = !next_muted && volume_percent > 100 && boost_available;
            let boost_db = if boost_active {
                boost_db_for_percent(volume_percent)
            } else {
                0.0
            };
            let clean_name = crate::bluetooth::clean_device_name(&ep.device_name);
            Some(AudioSnapshot {
                volume_percent,
                muted: next_muted,
                boost_active,
                boost_available,
                boost_db,
                boost_status,
                device_name: ep.device_name,
                audio_device_name: clean_name,
                audio_device_battery: cached_battery,
            })
        }
    }

    pub fn spawn_meter_worker(app: AppHandle) {
        thread::Builder::new()
            .name("island-audio-meter".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

                let mut endpoint: Option<EndpointHandles> = open_default_endpoint();
                let mut smoothed_peak: f32 = 0.0;
                let mut bars = [0.0f32; 5];
                let mut phase: f32 = 0.0;
                let mut last_sound_at: Option<Instant> = None;
                let mut is_active_loop = false;
                let mut last_volume_sync = Instant::now();
                let mut last_endpoint_retry = Instant::now();
                let mut last_bt_poll = Instant::now();
                let mut cached_bt_battery: Option<u8> = None;

                let (boost_available, boost_status) = check_eq_apo_writable();
                if boost_available && Path::new(EQ_APO_BOOST_FILE).is_file() {
                    let _ = write_eq_apo_boost(0.0);
                }

                // Initial snapshot sync
                if let Some(ref ep) = endpoint {
                    cached_bt_battery = query_bt_battery(ep);
                    last_bt_poll = Instant::now();
                    if let (Ok(scalar), Ok(mute_b)) =
                        (ep.volume.GetMasterVolumeLevelScalar(), ep.volume.GetMute())
                    {
                        let snap = AudioSnapshot {
                            volume_percent: (scalar.clamp(0.0, 1.0) * 100.0).round() as u32,
                            muted: mute_b.as_bool(),
                            boost_active: false,
                            boost_available,
                            boost_db: 0.0,
                            boost_status,
                            device_name: ep.device_name.clone(),
                            audio_device_name: crate::bluetooth::clean_device_name(&ep.device_name),
                            audio_device_battery: cached_bt_battery,
                        };
                        let st = app.state::<AudioState>();
                        *st.inner.lock().unwrap() = snap.clone();
                        let _ = app.emit("audio_state", &snap);
                    }
                }

                loop {
                    if endpoint.is_none() && last_endpoint_retry.elapsed() > Duration::from_secs(3) {
                        endpoint = open_default_endpoint();
                        last_endpoint_retry = Instant::now();
                    }

                    let mut peak_opt: Option<f32> = None;
                    let mut endpoint_broken = false;

                    if let Some(ref ep) = endpoint {
                        match ep.meter.GetPeakValue() {
                            Ok(p) => peak_opt = Some(p.clamp(0.0, 1.0)),
                            Err(_) => endpoint_broken = true,
                        }
                    }

                    if endpoint_broken {
                        endpoint = None;
                        last_endpoint_retry = Instant::now();
                    }

                    let raw_peak = peak_opt.unwrap_or(0.0);
                    let smtc_playing = crate::activity::is_smtc_playing(&app);

                    if raw_peak > AUDIO_ACTIVE_THRESHOLD {
                        last_sound_at = Some(Instant::now());
                    }

                    let within_grace = last_sound_at
                        .map(|t| t.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);

                    let should_stream = within_grace || smtc_playing;

                    // Periodically sync external Windows volume/mute changes (~1.5s)
                    if last_volume_sync.elapsed() >= Duration::from_millis(1500) {
                        last_volume_sync = Instant::now();
                        if let Some(ref ep) = endpoint {
                            let endpoint_changed = {
                                let st = app.state::<AudioState>();
                                let cur = st.inner.lock().unwrap();
                                cur.device_name != ep.device_name
                            };
                            // Refresh Bluetooth battery ONLY when the default endpoint changes
                            // OR every 60s strictly while a Bluetooth audio device is connected.
                            let should_poll_bt = endpoint_changed
                                || (cached_bt_battery.is_some()
                                    && last_bt_poll.elapsed() >= Duration::from_secs(60));
                            if should_poll_bt {
                                cached_bt_battery = query_bt_battery(ep);
                                last_bt_poll = Instant::now();
                            }

                            if let (Ok(scalar), Ok(mute_b)) =
                                (ep.volume.GetMasterVolumeLevelScalar(), ep.volume.GetMute())
                            {
                                let hw_pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u32;
                                let muted = mute_b.as_bool();
                                let clean_name = crate::bluetooth::clean_device_name(&ep.device_name);
                                let st = app.state::<AudioState>();
                                let maybe_changed = {
                                    let mut guard = st.inner.lock().unwrap();
                                    let effective_pct = if guard.volume_percent > 100
                                        && hw_pct >= 99
                                        && guard.boost_available
                                    {
                                        guard.volume_percent
                                    } else {
                                        hw_pct
                                    };
                                    let boost = !muted && effective_pct > 100 && guard.boost_available;
                                    let boost_db = if boost {
                                        boost_db_for_percent(effective_pct)
                                    } else {
                                        0.0
                                    };
                                    if guard.volume_percent != effective_pct
                                        || guard.muted != muted
                                        || guard.boost_active != boost
                                        || guard.device_name != ep.device_name
                                        || guard.audio_device_name != clean_name
                                        || guard.audio_device_battery != cached_bt_battery
                                    {
                                        if effective_pct <= 100 && guard.boost_db > 0.0 {
                                            let _ = write_eq_apo_boost(0.0);
                                        }
                                        guard.volume_percent = effective_pct;
                                        guard.muted = muted;
                                        guard.boost_active = boost;
                                        guard.boost_db = boost_db;
                                        guard.device_name = ep.device_name.clone();
                                        guard.audio_device_name = clean_name;
                                        guard.audio_device_battery = cached_bt_battery;
                                        Some(guard.clone())
                                    } else {
                                        None
                                    }
                                };
                                if let Some(snap) = maybe_changed {
                                    let _ = app.emit("audio_state", &snap);
                                }
                            }
                        }
                    }

                    let sound_active = raw_peak > AUDIO_ACTIVE_THRESHOLD
                        || last_sound_at
                            .map(|t| t.elapsed() < Duration::from_millis(900))
                            .unwrap_or(false);
                    crate::activity::update_audio_active(&app, sound_active);

                    if should_stream {
                        is_active_loop = true;

                        let safe_peak = if raw_peak.is_finite() {
                            raw_peak.clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let target_peak = safe_peak.powf(0.72).clamp(0.0, 1.0);
                        if target_peak > smoothed_peak {
                            smoothed_peak = smoothed_peak * 0.35 + target_peak * 0.65;
                        } else {
                            smoothed_peak = smoothed_peak * 0.78 + target_peak * 0.22;
                        }

                        phase = (phase + 0.36) % (std::f32::consts::TAU * 100.0);
                        let weights = [0.68f32, 0.96, 1.08, 0.88, 0.62];
                        let freqs = [1.15f32, 1.65, 2.05, 1.45, 0.95];
                        let offsets = [0.0f32, 1.4, 2.7, 4.1, 5.2];

                        for i in 0..5 {
                            let shimmer = if smoothed_peak > 0.02 {
                                0.78 + 0.26 * (phase * freqs[i] + offsets[i]).sin()
                            } else {
                                0.0
                            };
                            let target = (smoothed_peak * weights[i] * shimmer).clamp(0.0, 1.0);
                            if target > bars[i] {
                                bars[i] = bars[i] * 0.38 + target * 0.62;
                            } else {
                                bars[i] = bars[i] * 0.72 + target * 0.28;
                            }
                        }

                        let _ = app.emit(
                            "audio_level",
                            AudioLevelPayload {
                                peak: smoothed_peak,
                                levels: bars,
                            },
                        );

                        thread::sleep(Duration::from_millis(42));
                    } else {
                        if is_active_loop {
                            smoothed_peak = 0.0;
                            bars = [0.0; 5];
                            let _ = app.emit(
                                "audio_level",
                                AudioLevelPayload {
                                    peak: 0.0,
                                    levels: [0.0; 5],
                                },
                            );
                            is_active_loop = false;
                        }
                        thread::sleep(Duration::from_millis(350));
                    }
                }
            })
            .ok();
    }
}

pub fn start_audio_monitor(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    wasapi::spawn_meter_worker(app.clone());
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

#[tauri::command]
pub fn get_audio_state(state: State<'_, AudioState>) -> AudioSnapshot {
    if crate::is_demo_mode() {
        return state.inner.lock().unwrap().clone();
    }
    #[cfg(target_os = "windows")]
    {
        let current_pct = state.inner.lock().unwrap().volume_percent;
        if let Some(live) = wasapi::read_system_snapshot(Some(current_pct)) {
            let mut inner = state.inner.lock().unwrap();
            *inner = live.clone();
            return live;
        }
    }
    state.inner.lock().unwrap().clone()
}

#[tauri::command]
pub fn set_volume(percent: u32, state: State<'_, AudioState>) -> AudioSnapshot {
    let clamped = percent.min(MAX_VOLUME_PERCENT);
    if !crate::is_demo_mode() {
        #[cfg(target_os = "windows")]
        {
            let cached_bt = state.inner.lock().unwrap().audio_device_battery;
            if let Some(live) = wasapi::write_system_volume(clamped, cached_bt) {
                let mut inner = state.inner.lock().unwrap();
                *inner = live.clone();
                return live;
            }
        }
    }
    let mut inner = state.inner.lock().unwrap();
    let effective = if clamped > 100 && !inner.boost_available {
        100
    } else {
        clamped
    };
    inner.volume_percent = effective;
    inner.boost_active = !inner.muted && effective > 100 && inner.boost_available;
    inner.boost_db = if inner.boost_active {
        boost_db_for_percent(effective)
    } else {
        0.0
    };
    if effective > 0 && inner.muted {
        inner.muted = false;
    }
    inner.clone()
}

#[tauri::command]
pub fn toggle_mute(state: State<'_, AudioState>) -> AudioSnapshot {
    if !crate::is_demo_mode() {
        #[cfg(target_os = "windows")]
        {
            let (current_pct, cached_bt) = {
                let g = state.inner.lock().unwrap();
                (g.volume_percent, g.audio_device_battery)
            };
            if let Some(live) = wasapi::write_toggle_mute(Some(current_pct), cached_bt) {
                let mut inner = state.inner.lock().unwrap();
                *inner = live.clone();
                return live;
            }
        }
    }
    let mut inner = state.inner.lock().unwrap();
    inner.muted = !inner.muted;
    inner.boost_active = !inner.muted && inner.volume_percent > 100 && inner.boost_available;
    inner.boost_db = if inner.boost_active {
        boost_db_for_percent(inner.volume_percent)
    } else {
        0.0
    };
    inner.clone()
}

#[tauri::command]
pub fn refresh_audio_bluetooth(state: State<'_, AudioState>) -> AudioSnapshot {
    get_audio_state(state)
}
