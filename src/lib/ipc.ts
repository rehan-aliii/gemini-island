import { invoke } from "@tauri-apps/api/core";
import type {
  ActivityState,
  AiProviderId,
  AntigravitySnapshot,
  AppPreferences,
  AudioSnapshot,
  CalendarAgenda,
  CollapsedWidgetMode,
  ConvertResult,
  DisplayInfo,
  FileToolsCapabilities,
  FocusSandData,
  GlassPreset,
  GmailDraftResult,
  HotkeysConfig,
  HotkeysStatus,
  IslandTheme,
  LaunchResult,
  LockInClassItem,
  LyricsResult,
  MediaTrack,
  PhoneTransferSession,
  PillMode,
  PositionPreset,
  PowerStatus,
  PreferredBrowser,
  SnipResult,
  StudyData,
  TaskReminderPrefs,
  TrayFileItem,
  TrayStageResult,
  UpdaterActionResult,
  UpdaterStatus,
  WeatherConfig,
  WeatherData,
  WeatherLocation,
  WeatherUnit,
  WindowOffsets,
  WorkspaceToolId,
  WorkspaceToolStatus,
} from "../types";

export const markReady = (): Promise<void> => invoke("mark_ready");

export const setExpanded = (expanded: boolean): Promise<void> =>
  invoke("set_expanded", { expanded });

export const setDragActive = (active: boolean): Promise<void> =>
  invoke("set_drag_active", { active });

export const setPillMode = (mode: PillMode): Promise<void> =>
  invoke("set_pill_mode", { mode });

export const setVolumePopoverOpen = (
  open: boolean,
  xOffset: number,
  width: number,
  height: number,
): Promise<void> =>
  invoke("set_volume_popover_open", {
    open,
    xOffset,
    width,
    height,
  });

export const captureBackdrop = (): Promise<string | null> =>
  invoke("capture_backdrop");

export const capturePillBackdrop = (): Promise<string | null> =>
  invoke("capture_pill_backdrop");

export const setMemoryUsageLow = (low: boolean): Promise<void> =>
  invoke("set_memory_usage_low", { low });

export const getWindowOffsets = (): Promise<WindowOffsets> =>
  invoke("get_window_offsets");

export const setWindowOffsets = (
  marginLeft: number,
  marginBottom: number,
  positionPreset?: PositionPreset,
  marginTop?: number,
): Promise<WindowOffsets> =>
  invoke("set_window_offsets", {
    marginLeft,
    marginBottom,
    positionPreset: positionPreset ?? null,
    marginTop: marginTop ?? null,
  });

export const resetWindowOffsets = (): Promise<WindowOffsets> =>
  invoke("reset_window_offsets");

export const getDisplayInfo = (): Promise<DisplayInfo> =>
  invoke("get_display_info");

export const getPreferences = (): Promise<AppPreferences> =>
  invoke("get_preferences");

export const setPreferences = (patch: {
  preferredBrowser?: PreferredBrowser;
  showAntigravityTab?: boolean;
  aiProvider?: AiProviderId;
  customAiName?: string;
  customAiUrl?: string;
  workspaceTool?: WorkspaceToolId;
  customToolName?: string;
  customToolTarget?: string;
  glassPreset?: GlassPreset;
  blurStrength?: number;
  glassOpacity?: number;
  cursorSheenEnabled?: boolean;
  adaptiveAlbumGlow?: boolean;
  idleSleepEnabled?: boolean;
  collapsedWidget?: CollapsedWidgetMode;
  fullscreenAutoHide?: boolean;
  autoCheckUpdates?: boolean;
  hotkeys?: HotkeysConfig;
}): Promise<AppPreferences> =>
  invoke("set_preferences", {
    preferredBrowser: patch.preferredBrowser ?? null,
    showAntigravityTab: patch.showAntigravityTab ?? null,
    aiProvider: patch.aiProvider ?? null,
    customAiName: patch.customAiName ?? null,
    customAiUrl: patch.customAiUrl ?? null,
    workspaceTool: patch.workspaceTool ?? null,
    customToolName: patch.customToolName ?? null,
    customToolTarget: patch.customToolTarget ?? null,
    glassPreset: patch.glassPreset ?? null,
    blurStrength: patch.blurStrength ?? null,
    glassOpacity: patch.glassOpacity ?? null,
    cursorSheenEnabled: patch.cursorSheenEnabled ?? null,
    adaptiveAlbumGlow: patch.adaptiveAlbumGlow ?? null,
    idleSleepEnabled: patch.idleSleepEnabled ?? null,
    collapsedWidget: patch.collapsedWidget ?? null,
    fullscreenAutoHide: patch.fullscreenAutoHide ?? null,
    autoCheckUpdates: patch.autoCheckUpdates ?? null,
    hotkeys: patch.hotkeys ?? null,
  });

export const getHotkeysStatus = (): Promise<HotkeysStatus> =>
  invoke("get_hotkeys_status");

export const setHotkeysCapturing = (capturing: boolean): Promise<void> =>
  invoke("set_hotkeys_capturing", { capturing });

export const getPowerStatus = (): Promise<PowerStatus> =>
  invoke("get_power_status");

export const getSystemIdleSecs = (): Promise<number> =>
  invoke("get_system_idle_secs");

export const getOnboardingActive = (): Promise<boolean> =>
  invoke("get_onboarding_active");

export const setOnboardingActive = (active: boolean): Promise<void> =>
  invoke("set_onboarding_active", { active });

export const completeOnboarding = (): Promise<void> =>
  invoke("complete_onboarding");

export const getAutostartEnabled = (): Promise<boolean> =>
  invoke("get_autostart_enabled");

export const setAutostartEnabled = (enabled: boolean): Promise<boolean> =>
  invoke("set_autostart_enabled", { enabled });

export const getDemoMode = (): Promise<boolean> => invoke("get_demo_mode");

export const getDemoView = (): Promise<string | null> => invoke("get_demo_view");

export const getTheme = (): Promise<IslandTheme> => invoke("get_theme");

export const setTheme = (theme: IslandTheme): Promise<IslandTheme> =>
  invoke("set_theme", { theme });

export const quitApp = (): Promise<void> => invoke("quit_app");

export const getActivityState = (): Promise<ActivityState> =>
  invoke("get_activity_state");

export const getAntigravitySnapshot = (): Promise<AntigravitySnapshot> =>
  invoke("get_antigravity_snapshot");

export const selectAntigravityWorkspace = (
  path: string,
): Promise<AntigravitySnapshot> =>
  invoke("select_antigravity_workspace", { path });

export const pickWorkspaceFolder = (): Promise<AntigravitySnapshot | null> =>
  invoke("pick_workspace_folder");

export const focusAntigravityWindow = (): Promise<boolean> =>
  invoke("focus_antigravity_window");

export const getWorkspaceToolStatus = (): Promise<WorkspaceToolStatus> =>
  invoke("get_workspace_tool_status");

export const focusOrLaunchWorkspaceTool = (): Promise<string> =>
  invoke("focus_or_launch_workspace_tool");

export const launchOrFocusGemini = (): Promise<LaunchResult> =>
  invoke("launch_or_focus_gemini");

export const launchOrFocusAi = (prompt?: string): Promise<LaunchResult> =>
  invoke("launch_or_focus_ai", { prompt: prompt ?? null });

export const getMediaState = (): Promise<MediaTrack> =>
  invoke("get_media_state");

export const mediaPlayPause = (): Promise<MediaTrack> =>
  invoke("media_play_pause");

export const mediaNext = (): Promise<MediaTrack> => invoke("media_next");

export const mediaPrevious = (): Promise<MediaTrack> =>
  invoke("media_previous");

export const mediaSeek = (positionMs: number): Promise<MediaTrack> =>
  invoke("media_seek", { positionMs: Math.round(positionMs) });

export const fetchTrackLyrics = (
  title: string,
  artist: string,
  durationSecs: number,
): Promise<LyricsResult> =>
  invoke("fetch_track_lyrics", {
    title,
    artist,
    durationSecs: Math.round(durationSecs),
  });

export const getAudioState = (): Promise<AudioSnapshot> =>
  invoke("get_audio_state");

export const setVolume = (percent: number): Promise<AudioSnapshot> =>
  invoke("set_volume", { percent: Math.round(percent) });

export const toggleMute = (): Promise<AudioSnapshot> => invoke("toggle_mute");

export const refreshAudioBluetooth = (): Promise<AudioSnapshot> =>
  invoke("refresh_audio_bluetooth");

export const getTodayAgenda = (): Promise<CalendarAgenda> =>
  invoke("get_today_agenda");

export const fetchCalendarWeek = (
  weekStart?: string,
): Promise<CalendarAgenda> =>
  invoke("fetch_calendar_week", { weekStart: weekStart ?? null });

export const startGoogleSignIn = (
  clientId: string,
  clientSecret: string,
): Promise<CalendarAgenda> =>
  invoke("start_google_sign_in", { clientId, clientSecret });

export const reconnectGoogleForGmail = (): Promise<CalendarAgenda> =>
  invoke("reconnect_google_for_gmail");

export const cancelGoogleSignIn = (): Promise<CalendarAgenda> =>
  invoke("cancel_google_sign_in");

export const disconnectGoogleCalendar = (): Promise<CalendarAgenda> =>
  invoke("disconnect_google_calendar");

export const addCalendarTask = (
  title: string,
  date?: string,
): Promise<CalendarAgenda> =>
  invoke("add_calendar_task", {
    title,
    date: date ?? null,
  });

export const toggleCalendarTask = (id: string): Promise<CalendarAgenda> =>
  invoke("toggle_calendar_task", { id });

export const deleteCalendarTask = (id: string): Promise<CalendarAgenda> =>
  invoke("delete_calendar_task", { id });

export const openExternalUrl = (url: string): Promise<void> =>
  invoke("open_external_url", { url });

export const fetchLockInClasses = (
  forceRefresh = false,
  startDate?: string,
): Promise<LockInClassItem[]> =>
  invoke("fetch_lockin_classes", {
    forceRefresh,
    startDate: startDate?.trim() || null,
  });

export const saveLockInClasses = (
  items: LockInClassItem[],
): Promise<LockInClassItem[]> =>
  invoke("save_lockin_classes", { items });

export const loadFocusSand = (): Promise<FocusSandData> =>
  invoke("load_focus_sand");

export const recordFocusSandSession = (
  label: string,
  category: string,
  color: string,
  seconds: number,
): Promise<FocusSandData> =>
  invoke("record_focus_sand_session", {
    label,
    category,
    color,
    seconds: Math.round(seconds),
  });

export const resetFocusSand = (): Promise<FocusSandData> =>
  invoke("reset_focus_sand");

export const loadStudyData = (): Promise<StudyData> =>
  invoke("load_study_data");

export const saveStudyData = (data: StudyData): Promise<StudyData> =>
  invoke("save_study_data", { data });

export const openExternalTarget = (target: string): Promise<void> =>
  invoke("open_external_target", { target });

export const openSpotifyStudy = (target?: string): Promise<string> =>
  invoke("open_spotify_study", { target: target ?? null });

export const copyToClipboard = (text: string): Promise<void> =>
  invoke("copy_to_clipboard", { text });

export const loadTrayFiles = (): Promise<TrayFileItem[]> =>
  invoke("load_tray_files");

export const saveKeptTrayFiles = (
  newItems: TrayFileItem[],
): Promise<TrayFileItem[]> => invoke("save_kept_tray_files", { newItems });

export const removeTrayFile = (id: string): Promise<TrayFileItem[]> =>
  invoke("remove_tray_file", { id });

export const clearTrayFiles = (): Promise<TrayFileItem[]> =>
  invoke("clear_tray_files");

export const openTrayFile = (path: string): Promise<void> =>
  invoke("open_tray_file", { path });

export const revealTrayFile = (path: string): Promise<void> =>
  invoke("reveal_tray_file", { path });

export const openGmailDraftInBrave = (url: string): Promise<boolean> =>
  invoke("open_gmail_draft_in_brave", { url });

export const stageTrayFiles = (paths: string[]): Promise<TrayStageResult> =>
  invoke("stage_tray_files", { paths });

export const createGmailDraftInBrave = (
  paths: string[],
): Promise<GmailDraftResult> =>
  invoke("create_gmail_draft_in_brave", { paths });

export const getWeatherConfig = (): Promise<WeatherConfig> =>
  invoke("get_weather_config");

export const getWeather = (location?: WeatherLocation): Promise<WeatherData> =>
  invoke("get_weather", { location: location ?? null });

export const searchWeatherLocations = (
  query: string,
): Promise<WeatherLocation[]> =>
  invoke("search_weather_locations", { query });

export const setActiveWeatherLocation = (
  location: WeatherLocation,
): Promise<WeatherConfig> =>
  invoke("set_active_weather_location", { location });

export const togglePinWeatherLocation = (
  location: WeatherLocation,
): Promise<WeatherConfig> =>
  invoke("toggle_pin_weather_location", { location });

export const removePinnedWeatherLocation = (
  location: WeatherLocation,
): Promise<WeatherConfig> =>
  invoke("remove_pinned_weather_location", { location });

export const setWeatherUnit = (unit: WeatherUnit): Promise<WeatherConfig> =>
  invoke("set_weather_unit", { unit });

// Instant Phone Transfer (ephemeral local HTTP + offline SVG QR)
export const pickTransferFiles = (): Promise<string[]> =>
  invoke("pick_transfer_files");

export const startPhoneTransferFiles = (
  paths: string[],
): Promise<PhoneTransferSession> =>
  invoke("start_phone_transfer_files", { paths });

export const startPhoneTransferText = (
  text: string,
): Promise<PhoneTransferSession> =>
  invoke("start_phone_transfer_text", { text });

export const startPhoneTransferClipboard = (): Promise<PhoneTransferSession> =>
  invoke("start_phone_transfer_clipboard");

export const startPhoneReceive = (): Promise<PhoneTransferSession> =>
  invoke("start_phone_receive");

export const stopPhoneTransfer = (): Promise<void> =>
  invoke("stop_phone_transfer");

// Unified Task Reminders (persisted prefs for existing Calendar Tasks)
export const loadTaskReminderPrefs = (): Promise<TaskReminderPrefs> =>
  invoke("load_task_reminder_prefs");

export const setTaskRemindersEnabled = (
  enabled: boolean,
): Promise<TaskReminderPrefs> =>
  invoke("set_task_reminders_enabled", { enabled });

export const setTaskReminderInterval = (
  intervalMinutes: number,
): Promise<TaskReminderPrefs> =>
  invoke("set_task_reminder_interval", { intervalMinutes });

export const toggleTaskReminderMute = (
  taskId: string,
): Promise<TaskReminderPrefs> =>
  invoke("toggle_task_reminder_mute", { taskId });

export const snoozeTaskReminders = (): Promise<TaskReminderPrefs> =>
  invoke("snooze_task_reminders");

export const popLegacyReminderTitles = (): Promise<string[]> =>
  invoke("pop_legacy_reminder_titles");

export const clearLegacyRemindersFile = (): Promise<void> =>
  invoke("clear_legacy_reminders_file");

// Native Win32 Snip-to-Tray screenshot (zero extra idle RAM)
export const startScreenSnip = (): Promise<SnipResult> =>
  invoke("start_screen_snip");

// Offline Multi-Format File Converter & Compressor
export const detectFileToolsCapabilities = (): Promise<FileToolsCapabilities> =>
  invoke("detect_file_tools_capabilities");

export const convertTrayFiles = (
  paths: string[],
  action: string,
): Promise<ConvertResult> =>
  invoke("convert_tray_files", { paths, action });

export const saveFileToDesktop = (path: string): Promise<string> =>
  invoke("save_file_to_desktop", { path });

// In-App One-Click GitHub Updater
export const getUpdaterStatus = (): Promise<UpdaterStatus> =>
  invoke("get_updater_status");

export const checkForUpdates = (manual = true): Promise<UpdaterStatus> =>
  invoke("check_for_updates", { manual });

export const installAvailableUpdate = (): Promise<UpdaterActionResult> =>
  invoke("install_available_update");

export const skipUpdateVersion = (version: string): Promise<UpdaterStatus> =>
  invoke("skip_update_version", { version });

export const dismissUpdatePeek = (): Promise<UpdaterStatus> =>
  invoke("dismiss_update_peek");
