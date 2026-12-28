export const ISLAND_GEOMETRY = {
  idlePillWidth: 118,
  widgetPillWidth: 152,
  widgetEventPillWidth: 196,
  activePillWidth: 248,
  mediaPillWidth: 340,
  reminderPillWidth: 340,
  pillHeight: 40,
  pillBackdropStripWidth: 420,
  pillBackdropStripHeight: 44,
  panelWidth: 540,
  panelHeight: 275,
  calendarPanelWidth: 560,
  calendarPanelHeight: 345,
  padLeft: 12,
  padBottom: 4,
  padRight: 24,
  padTop: 24,
  windowWidth: 596,
  windowHeight: 373,
  onboardingCardWidth: 580,
  onboardingCardHeight: 420,
  onboardingShadowPad: 16,
} as const;

export type PillMode =
  | "idle"
  | "widget_pill"
  | "widget_event_pill"
  | "active_pill"
  | "media_pill"
  | "reminder_pill"
  | "expanded"
  | "expanded_calendar";

export type CollapsedWidgetMode =
  | "none"
  | "weather"
  | "next_event"
  | "battery"
  | "clock";

export type HotkeyActionId =
  | "toggle_pill"
  | "snip_tray"
  | "send_phone"
  | "toggle_lockin";

export interface HotkeyActionConfig {
  enabled: boolean;
  shortcut: string;
}

export interface HotkeysConfig {
  enabled: boolean;
  disableInFullscreen: boolean;
  togglePill: HotkeyActionConfig;
  snipTray: HotkeyActionConfig;
  sendPhone: HotkeyActionConfig;
  toggleLockin: HotkeyActionConfig;
}

export interface HotkeyActionStatus {
  registered: boolean;
  conflict: boolean;
  error: string | null;
}

export interface HotkeysStatus {
  suspendedFullscreen: boolean;
  capturing: boolean;
  actions: Partial<Record<HotkeyActionId, HotkeyActionStatus>>;
}

export const DEFAULT_HOTKEYS_CONFIG: HotkeysConfig = {
  enabled: false,
  disableInFullscreen: true,
  togglePill: { enabled: true, shortcut: "Alt+Space" },
  snipTray: { enabled: true, shortcut: "Alt+Shift+S" },
  sendPhone: { enabled: true, shortcut: "Alt+Shift+P" },
  toggleLockin: { enabled: true, shortcut: "Alt+Shift+L" },
};

export type ActivityMode = "idle" | "media" | "gemini";

export type AccentKind = "idle" | "gemini" | "spotify" | "youtube" | "audio";

export type IslandTheme = "glass" | "obsidian";

export type GlassPreset = "clear" | "smoked" | "frosted";

export interface GlassPresetSpec {
  id: GlassPreset;
  label: string;
  tagline: string;
  defaultBlur: number;
  defaultOpacity: number;
  baseRgb: string;
  washGradient: string;
  rimBorder: string;
  topHighlight: string;
  saturate: number;
  brightness: number;
}

export const GLASS_PRESETS: Record<GlassPreset, GlassPresetSpec> = {
  clear: {
    id: "clear",
    label: "Clear Crystal",
    tagline: "Pure neutral frost",
    defaultBlur: 10,
    defaultOpacity: 34,
    baseRgb: "24, 26, 30",
    washGradient:
      "linear-gradient(180deg, rgba(255,255,255,0.12) 0%, rgba(255,255,255,0.03) 38%, rgba(16,18,22,0.16) 100%)",
    rimBorder: "rgba(255, 255, 255, 0.22)",
    topHighlight:
      "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.22) 50%, transparent 100%)",
    saturate: 145,
    brightness: 0.84,
  },
  smoked: {
    id: "smoked",
    label: "Smoked Glass",
    tagline: "High-contrast dark tint",
    defaultBlur: 14,
    defaultOpacity: 56,
    baseRgb: "11, 12, 16",
    washGradient:
      "linear-gradient(180deg, rgba(255,255,255,0.07) 0%, rgba(10,11,15,0.24) 44%, rgba(6,7,10,0.42) 100%)",
    rimBorder: "rgba(255, 255, 255, 0.16)",
    topHighlight:
      "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.16) 50%, transparent 100%)",
    saturate: 125,
    brightness: 0.72,
  },
  frosted: {
    id: "frosted",
    label: "Frosted Ice",
    tagline: "Velvety heavy frost",
    defaultBlur: 22,
    defaultOpacity: 30,
    baseRgb: "28, 32, 38",
    washGradient:
      "linear-gradient(180deg, rgba(255,255,255,0.20) 0%, rgba(235,244,255,0.08) 42%, rgba(20,24,30,0.18) 100%)",
    rimBorder: "rgba(255, 255, 255, 0.34)",
    topHighlight:
      "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.42) 50%, transparent 100%)",
    saturate: 155,
    brightness: 0.90,
  },
};

export interface PowerStatus {
  onAc: boolean;
  batteryPercent: number | null;
  hasBattery: boolean;
  justPluggedIn: boolean;
}

export type SlideId =
  | "home"
  | "antigravity"
  | "music"
  | "weather"
  | "focus"
  | "study"
  | "tray"
  | "calendar"
  | "volume";

export const SLIDE_ORDER: SlideId[] = [
  "home",
  "antigravity",
  "music",
  "weather",
  "focus",
  "study",
  "tray",
  "calendar",
  "volume",
];

export type WeatherUnit = "F" | "C";

export interface WeatherLocation {
  name: string;
  region: string;
  country: string;
  lat: number;
  lon: number;
}

export interface WeatherConfig {
  active: WeatherLocation;
  pinned: WeatherLocation[];
  unit: WeatherUnit;
}

export interface WeatherHour {
  timeLabel: string; // e.g. "10 PM"
  tempF: number;
  iconKey: string;
  code: number;
  isDay: boolean;
}

export interface WeatherDay {
  dayLabel: string; // e.g. "Today", "Sun", "Mon"
  iconKey: string;
  code: number;
  precipChance: number;
  lowF: number;
  highF: number;
}

export interface WeatherData {
  locationLabel: string;
  location: WeatherLocation;
  currentTempF: number;
  feelsLikeF: number;
  condition: string;
  iconKey: string;
  code: number;
  isDay: boolean;
  highF: number;
  lowF: number;
  humidityPct: number;
  windMph: number;
  hourly: WeatherHour[];
  daily: WeatherDay[];
  provider: string;
  isCached: boolean;
  updatedAt: number;
}

export type WeatherSnapshot = WeatherData;

export type FocusNudgeKind = "break" | "water";

export interface FocusSettings {
  breakIntervalMin: number; // 0 = off, else 45 / 50 / 60
  waterIntervalMin: number; // 0 = off, else 30 / 45 / 60
}

export type FocusTagCategory = "class" | "extracurricular" | "general";

export interface FocusTag {
  label: string;
  category: FocusTagCategory;
  color: string;
}

export interface LockInClassItem {
  id: string;
  title: string;
  color: string;
  hidden: boolean;
  isCustom: boolean;
}

export interface ExtracurricularItem {
  id: string;
  title: string;
  color: string;
}

export interface SandTagEntry {
  label: string;
  category: FocusTagCategory;
  color: string;
  seconds: number;
}

export interface SandSessionLog {
  label: string;
  category: FocusTagCategory;
  color: string;
  seconds: number;
  timestamp: number;
}

export interface FocusSandData {
  totalSeconds: number;
  sessionCount?: number;
  byTag: Record<string, SandTagEntry>;
  sessions?: SandSessionLog[];
}

export interface FocusPersistedData {
  dateKey: string;
  todaySeconds: number;
  waterCount: number;
  settings: FocusSettings;
  extracurriculars?: ExtracurricularItem[];
  classStartDate?: string;
}

export interface StudyQuickLink {
  id: string;
  label: string;
  target: string;
}

export interface StudyDeadline {
  id: string;
  title: string;
  dueDate: string; // YYYY-MM-DD (local)
  classTag?: string | null;
}

export interface StudyData {
  notesByClass: Record<string, string>;
  linksByClass: Record<string, StudyQuickLink[]>;
  deadlines: StudyDeadline[];
  spotifyTarget: string;
}

export type PositionPreset =
  | "bottom-left"
  | "bottom-right"
  | "top-left"
  | "top-middle"
  | "top-right"
  | "left-side"
  | "right-side";

export const ALL_POSITION_PRESETS: PositionPreset[] = [
  "bottom-left",
  "bottom-right",
  "top-left",
  "top-middle",
  "top-right",
  "left-side",
  "right-side",
];

export function normalizePositionPreset(raw?: string | null): PositionPreset {
  switch (raw) {
    case "bottom-right":
    case "top-left":
    case "top-middle":
    case "top-right":
    case "left-side":
    case "right-side":
      return raw;
    default:
      return "bottom-left";
  }
}

export type PreferredBrowser = "default" | "brave" | "chrome" | "edge" | "firefox";

export type AiProviderId =
  | "gemini"
  | "chatgpt"
  | "claude"
  | "perplexity"
  | "grok"
  | "custom";

export type WorkspaceToolId =
  | "antigravity"
  | "cursor"
  | "vscode"
  | "windsurf"
  | "terminal"
  | "custom"
  | "hidden";

export interface WindowOffsets {
  marginLeft: number;
  marginBottom: number;
  marginTop?: number;
  positionPreset?: PositionPreset;
}

export interface DisplayInfo {
  taskbarHeightPx: number;
  dpiScale: number;
  workAreaWidth: number;
  workAreaHeight: number;
}

export interface AppPreferences {
  preferredBrowser: PreferredBrowser;
  showAntigravityTab: boolean;
  aiProvider: AiProviderId;
  customAiName: string;
  customAiUrl: string;
  workspaceTool: WorkspaceToolId;
  customToolName: string;
  customToolTarget: string;
  glassPreset: GlassPreset;
  blurStrength: number;
  glassOpacity: number;
  cursorSheenEnabled: boolean;
  adaptiveAlbumGlow: boolean;
  idleSleepEnabled: boolean;
  collapsedWidget: CollapsedWidgetMode;
  fullscreenAutoHide: boolean;
  autoCheckUpdates: boolean;
  hotkeys: HotkeysConfig;
}

export type UpdaterRunState =
  | "idle"
  | "checking"
  | "up_to_date"
  | "available"
  | "downloading"
  | "verifying"
  | "installing"
  | "error";

export interface UpdaterStatus {
  currentVersion: string;
  state: UpdaterRunState;
  availableVersion: string | null;
  releaseUrl: string | null;
  releaseNotes: string | null;
  installMode: "installed" | "portable";
  assetName: string | null;
  assetSizeBytes: number | null;
  checksumAvailable: boolean;
  progressPercent: number;
  statusMessage: string | null;
  errorMessage: string | null;
  lastCheckedAt: number | null;
  peekVisible: boolean;
  isTestBanner: boolean;
  repoSlug: string;
}

export interface UpdaterProgressPayload {
  percent: number;
  downloadedBytes: number;
  totalBytes: number;
  phase: "downloading" | "verifying" | "launching";
  message: string;
}

export interface UpdaterActionResult {
  ok: boolean;
  simulated: boolean;
  message: string;
}

export const DEFAULT_VISUAL_PREFS = {
  glassPreset: "clear" as GlassPreset,
  blurStrength: 10,
  glassOpacity: 34,
  cursorSheenEnabled: true,
  adaptiveAlbumGlow: true,
  idleSleepEnabled: true,
  collapsedWidget: "none" as CollapsedWidgetMode,
} as const;

export interface LaunchResult {
  action: "focused" | "launched";
  target: string;
  provider?: string;
  displayName?: string;
  copiedToClipboard?: boolean;
  usedPrefill?: boolean;
}

export interface WorkspaceToolStatus {
  toolId: WorkspaceToolId;
  displayName: string;
  isRunning: boolean;
  isInstalled: boolean;
  windowTitle: string | null;
  projectName: string | null;
  targetPath: string | null;
  isUrl: boolean;
  claudeCliRunning: boolean;
}

export interface MediaTrack {
  hasSession: boolean;
  title: string;
  artist: string;
  album: string;
  source: string;
  sourceApp: string;
  durationMs: number;
  positionMs: number;
  durationSecs: number;
  positionSecs: number;
  isPlaying: boolean;
  thumbnailBase64: string | null;
  accentFrom: string;
  accentTo: string;
}

export interface LyricLine {
  timeMs: number;
  text: string;
}

export interface LyricsResult {
  found: boolean;
  synced: boolean;
  lines: LyricLine[];
}

export interface ActivityState {
  mode: ActivityMode;
  title: string;
  sourceApp: string;
  accentKind: AccentKind;
  isPlaying: boolean;
  audioActive: boolean;
  geminiActive: boolean;
  processActive?: boolean;
  processLabel?: string | null;
  geminiElapsedSecs: number;
  media: MediaTrack | null;
}

export interface AudioLevelPayload {
  peak: number;
  levels: [number, number, number, number, number];
}

export interface AudioSnapshot {
  volumePercent: number;
  muted: boolean;
  boostActive: boolean;
  boostAvailable: boolean;
  boostDb: number;
  boostStatus: string | null;
  deviceName: string;
  audioDeviceName?: string;
  audioDeviceBattery?: number | null;
}

export interface CalendarEvent {
  id: string;
  date: string; // YYYY-MM-DD (local)
  title: string;
  startTime: string;
  endTime: string;
  color: string;
  meetingUrl: string | null;
  isAllDay: boolean;
  startSortKey: number;
  endSortKey: number;
}

export interface CalendarTask {
  id: string;
  date: string; // YYYY-MM-DD (local)
  title: string;
  timeLabel: string;
  completed: boolean;
}

export interface CalendarAgenda {
  connected: boolean;
  authInProgress: boolean;
  authError: string | null;
  syncError: string | null;
  savedClientId: string | null;
  savedClientSecret: string | null;
  nextEventLabel: string;
  todayDate: string;
  weekStart: string;
  events: CalendarEvent[];
  tasks: CalendarTask[];
  lastSyncedAt: number | null;
  gmailScopeGranted?: boolean;
}

export interface TrayFileItem {
  id: string;
  path: string;
  name: string;
  sizeBytes: number;
  mimeType: string;
  exists: boolean;
  addedAt: number;
}

export interface TrayStageResult {
  files: TrayFileItem[];
  totalBytes: number;
  overLimit: boolean;
  gmailConnected: boolean;
  gmailScopeGranted: boolean;
  hasSavedOAuthClient: boolean;
  error: string | null;
}

export interface TrayProgressPayload {
  phase: "stage" | "upload";
  percent: number;
  label: string;
}

export interface GmailDraftResult {
  ok: boolean;
  draftId: string | null;
  messageId: string | null;
  url: string | null;
  openedInBrave: boolean;
  browserLabel?: string;
  errorCode:
    | "over_limit"
    | "not_connected"
    | "missing_scope"
    | "file_missing"
    | "upload_failed"
    | "no_files"
    | null;
  errorMessage: string | null;
  fileNames: string[];
}

export type StepStatus = "pending" | "active" | "done";

export interface WorkspaceInfo {
  path: string;
  name: string;
  isActive: boolean;
  isCustom: boolean;
}

export interface PipelineState {
  read: StepStatus;
  edit: StepStatus;
  run: StepStatus;
  done: StepStatus;
}

export interface DiffLine {
  lineNo: number;
  kind: "add" | "del" | "context";
  text: string;
}

export interface FileDiffSnapshot {
  fileName: string;
  relativePath: string;
  languageBadge: string;
  isGitDiff: boolean;
  isPreview: boolean;
  lines: DiffLine[];
}

export interface AntigravitySnapshot {
  isRunning: boolean;
  statusLabel: string;
  elapsedSecs: number;
  activeWorkspace: string;
  workspaceName: string;
  workspaces: WorkspaceInfo[];
  pipeline: PipelineState;
  changedFileCount: number;
  diff: FileDiffSnapshot | null;
  activeCommand: string | null;
  commandStatus: "running" | "ready";
  antigravityWindowFound: boolean;
  antigravityInstalled?: boolean;
  gitAvailable: boolean;
}

export interface PhoneTransferSession {
  sessionId: number;
  kind: "file" | "files" | "url" | "text" | "receive";
  title: string;
  subtitle: string;
  url: string;
  qrSvg: string;
  lanIp: string;
  port: number;
  expiresInSecs: number;
  fileCount: number;
  totalBytes: number;
  previewText: string | null;
  demo: boolean;
}

export interface PhoneTransferStatusPayload {
  sessionId: number;
  state: "ready" | "connected" | "completed" | "expired" | "closed" | "error";
  downloadedCount: number;
  totalCount: number;
  message: string;
}

export interface ReceivedFileInfo {
  path: string;
  name: string;
  sizeBytes: number;
  mimeType: string;
}

export interface PhoneTransferReceivedPayload {
  sessionId: number;
  kind: "files" | "text";
  files: ReceivedFileInfo[];
  text: string | null;
  isUrl: boolean;
}

export interface TaskReminderPrefs {
  enabled: boolean;
  intervalMinutes: number;
  mutedTaskIds: string[];
  nextRemindAt: number | null;
}

export interface SnipResult {
  ok: boolean;
  cancelled: boolean;
  path: string | null;
  name: string | null;
  width: number;
  height: number;
  sizeBytes: number;
  copiedToClipboard: boolean;
  error: string | null;
}

export interface FileToolsCapabilities {
  ffmpegAvailable: boolean;
}

export interface ConvertResult {
  ok: boolean;
  outputFile: TrayFileItem | null;
  inputBytes: number;
  outputBytes: number;
  savedBytes: number;
  savedPercent: number;
  summary: string;
  error: string | null;
}

export interface TrayConvertBanner {
  summary: string;
  inputBytes: number;
  outputBytes: number;
  savedPercent: number;
  outputPath: string;
  savedToDesktop?: boolean;
}
