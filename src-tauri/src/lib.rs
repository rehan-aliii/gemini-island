mod activity;
mod audio;
mod bluetooth;
mod calendar;
mod file_tools;
mod gmail;
mod hotkeys;
mod launcher;
mod lyrics;
mod media;
mod phone_transfer;
mod process;
mod reminders;
mod sand;
mod snip;
mod study;
mod updater;
mod weather;
mod window;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, WindowEvent,
};

static DEMO_MODE: AtomicBool = AtomicBool::new(false);
static DEMO_ALLOW_CAPTURE: AtomicBool = AtomicBool::new(false);
static ONBOARDING_FLAG: AtomicBool = AtomicBool::new(false);
static TEST_UPDATE_BANNER: AtomicBool = AtomicBool::new(false);
static DEMO_VIEW: OnceLock<Option<String>> = OnceLock::new();
static DEMO_POSITION: OnceLock<Option<String>> = OnceLock::new();

pub fn is_demo_mode() -> bool {
    DEMO_MODE.load(Ordering::Relaxed)
}

pub fn is_onboarding_flag() -> bool {
    ONBOARDING_FLAG.load(Ordering::Relaxed)
}

pub fn is_test_update_banner() -> bool {
    TEST_UPDATE_BANNER.load(Ordering::Relaxed)
}

pub fn demo_allow_capture() -> bool {
    is_demo_mode() && DEMO_ALLOW_CAPTURE.load(Ordering::Relaxed)
}

pub fn demo_position() -> Option<&'static str> {
    if !is_demo_mode() {
        return None;
    }
    DEMO_POSITION.get().and_then(|o| o.as_deref())
}

#[tauri::command]
fn get_demo_mode() -> bool {
    is_demo_mode()
}

#[tauri::command]
fn get_demo_view() -> Option<String> {
    if !is_demo_mode() {
        return None;
    }
    DEMO_VIEW.get().cloned().flatten()
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    hotkeys::shutdown_hotkeys();
    phone_transfer::shutdown_active_server(&app);
    if !is_demo_mode() {
        audio::reset_eq_apo_boost_on_exit();
    }
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|arg| arg == "--demo");
    DEMO_MODE.store(demo, Ordering::Relaxed);
    let onboarding_flag = args.iter().any(|arg| arg == "--onboarding");
    ONBOARDING_FLAG.store(onboarding_flag, Ordering::Relaxed);
    let test_update_banner = args.iter().any(|arg| arg == "--test-update-banner");
    TEST_UPDATE_BANNER.store(test_update_banner, Ordering::Relaxed);
    if demo {
        let allow_cap = args.iter().any(|arg| arg == "--demo-allow-capture");
        DEMO_ALLOW_CAPTURE.store(allow_cap, Ordering::Relaxed);
        let view = args
            .iter()
            .find_map(|arg| arg.strip_prefix("--demo-view=").map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty());
        let _ = DEMO_VIEW.set(view);
        let pos = args
            .iter()
            .find_map(|arg| arg.strip_prefix("--demo-position=").map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty());
        let _ = DEMO_POSITION.set(pos);
    } else {
        let _ = DEMO_VIEW.set(None);
        let _ = DEMO_POSITION.set(None);
    }

    let app = tauri::Builder::default()
        .manage(window::WindowController::default())
        .manage(activity::ActivityCoordinator::default())
        .manage(media::MediaState::default())
        .manage(audio::AudioState::default())
        .manage(calendar::CalendarState::default())
        .manage(process::AntigravityMonitorState::default())
        .manage(lyrics::LyricsCache::default())
        .manage(weather::WeatherState::default())
        .manage(phone_transfer::PhoneTransferState::default())
        .manage(reminders::RemindersState::default())
        .manage(hotkeys::HotkeyManagerState::default())
        .manage(updater::UpdaterState::default())
        .setup(|app| {
            window::init_window(app.handle());
            if !is_demo_mode() {
                hotkeys::start_hotkey_listener(app.handle());
                media::start_media_monitor(app.handle());
                audio::start_audio_monitor(app.handle());
                process::start_process_monitor(app.handle());
                calendar::kick_initial_sync(app.handle());
                updater::start_update_checker(app.handle());
            }

            let toggle_item =
                MenuItemBuilder::with_id("toggle", "Toggle Pill").build(app)?;
            let theme_item =
                MenuItemBuilder::with_id("theme", "Switch Glass / Obsidian").build(app)?;
            let offset_item =
                MenuItemBuilder::with_id("offset", "Settings").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;

            let menu = MenuBuilder::new(app)
                .item(&toggle_item)
                .item(&theme_item)
                .item(&offset_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let icon = app
                .default_window_icon()
                .cloned()
                .expect("default window icon should exist");

            let _tray = TrayIconBuilder::with_id("gemini-island-tray")
                .icon(icon)
                .tooltip("Gemini Island")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app_handle, event| match event.id().as_ref() {
                    "toggle" => window::toggle_pill_visibility(app_handle),
                    "theme" => window::toggle_theme_from_tray(app_handle),
                    "offset" => window::open_position_editor(app_handle),
                    "quit" => {
                        hotkeys::shutdown_hotkeys();
                        phone_transfer::shutdown_active_server(app_handle);
                        if !is_demo_mode() {
                            audio::reset_eq_apo_boost_on_exit();
                        }
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        window::toggle_pill_visibility(tray.app_handle());
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|win, event| match event {
            WindowEvent::Focused(false) => {
                let _ = win.app_handle().emit("island-blur", ());
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Moved(_) => {
                let _ = win.app_handle().emit("island-refresh-backdrop", ());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            // Window / anchor / offsets / theme / frosted backdrop / quit
            window::mark_ready,
            window::set_expanded,
            window::set_drag_active,
            window::set_pill_mode,
            window::set_volume_popover_open,
            window::get_window_offsets,
            window::set_window_offsets,
            window::reset_window_offsets,
            window::get_display_info,
            window::get_preferences,
            window::set_preferences,
            window::get_onboarding_active,
            window::set_onboarding_active,
            window::complete_onboarding,
            window::get_autostart_enabled,
            window::set_autostart_enabled,
            window::get_theme,
            window::set_theme,
            window::get_power_status,
            window::get_system_idle_secs,
            window::capture_backdrop,
            window::capture_pill_backdrop,
            window::set_memory_usage_low,
            get_demo_mode,
            get_demo_view,
            quit_app,
            // Unified activity state
            activity::get_activity_state,
            // Antigravity & swappable coding/agent tool monitor
            process::get_antigravity_snapshot,
            process::select_antigravity_workspace,
            process::pick_workspace_folder,
            process::focus_antigravity_window,
            process::get_workspace_tool_status,
            process::focus_or_launch_workspace_tool,
            // AI assistant launcher (Gemini, ChatGPT, Claude, Perplexity, Grok, Custom)
            launcher::launch_or_focus_gemini,
            launcher::launch_or_focus_ai,
            // Media, synced lyrics & volume (+ Equalizer APO boost)
            media::get_media_state,
            media::media_play_pause,
            media::media_next,
            media::media_previous,
            media::media_seek,
            lyrics::fetch_track_lyrics,
            audio::get_audio_state,
            audio::set_volume,
            audio::toggle_mute,
            audio::refresh_audio_bluetooth,
            // Real Google Calendar API v3 + OAuth2 loopback (DPAPI encrypted)
            calendar::get_today_agenda,
            calendar::fetch_calendar_week,
            calendar::start_google_sign_in,
            calendar::reconnect_google_for_gmail,
            calendar::cancel_google_sign_in,
            calendar::disconnect_google_calendar,
            calendar::add_calendar_task,
            calendar::toggle_calendar_task,
            calendar::delete_calendar_task,
            calendar::open_external_url,
            calendar::fetch_lockin_classes,
            calendar::save_lockin_classes,
            // File Tray staging, persistence & Gmail API blank draft upload in Brave
            gmail::load_tray_files,
            gmail::save_kept_tray_files,
            gmail::remove_tray_file,
            gmail::clear_tray_files,
            gmail::open_tray_file,
            gmail::reveal_tray_file,
            gmail::open_gmail_draft_in_brave,
            gmail::stage_tray_files,
            gmail::create_gmail_draft_in_brave,
            // Cumulative Lock-In sand timer persistence
            sand::load_focus_sand,
            sand::record_focus_sand_session,
            sand::reset_focus_sand,
            // Study tab persistence, zero-flash external launcher & clipboard
            study::load_study_data,
            study::save_study_data,
            study::open_external_target,
            study::open_spotify_study,
            study::copy_to_clipboard,
            // Multi-provider weather backend & location picker
            weather::get_weather_config,
            weather::get_weather,
            weather::search_weather_locations,
            weather::set_active_weather_location,
            weather::toggle_pin_weather_location,
            weather::remove_pinned_weather_location,
            weather::set_weather_unit,
            // Instant Phone Transfer (ephemeral local HTTP + offline SVG QR)
            phone_transfer::pick_transfer_files,
            phone_transfer::start_phone_transfer_files,
            phone_transfer::start_phone_transfer_text,
            phone_transfer::start_phone_transfer_clipboard,
            phone_transfer::start_phone_receive,
            phone_transfer::stop_phone_transfer,
            // Unified Task Reminders (prefs for existing Calendar Tasks + timed pill peek)
            reminders::load_task_reminder_prefs,
            reminders::set_task_reminders_enabled,
            reminders::set_task_reminder_interval,
            reminders::toggle_task_reminder_mute,
            reminders::snooze_task_reminders,
            reminders::pop_legacy_reminder_titles,
            reminders::clear_legacy_reminders_file,
            // Native Win32 Snip-to-Tray screenshot (zero extra idle RAM)
            snip::start_screen_snip,
            // Offline Multi-Format File Converter & Compressor
            file_tools::detect_file_tools_capabilities,
            file_tools::convert_tray_files,
            file_tools::save_file_to_desktop,
            // Toggleable native Win32 Global Hotkeys
            hotkeys::get_hotkeys_status,
            hotkeys::set_hotkeys_capturing,
            // In-App One-Click GitHub Updater
            updater::get_updater_status,
            updater::check_for_updates,
            updater::install_available_update,
            updater::skip_update_version,
            updater::dismiss_update_peek,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Gemini Island");

    app.run(|app_handle, event| {
        if let RunEvent::Exit | RunEvent::ExitRequested { .. } = event {
            hotkeys::shutdown_hotkeys();
            phone_transfer::shutdown_active_server(app_handle);
            if !is_demo_mode() {
                audio::reset_eq_apo_boost_on_exit();
            }
        }
    });
}
