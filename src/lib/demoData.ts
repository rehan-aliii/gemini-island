import type {
  ActivityState,
  AntigravitySnapshot,
  AudioSnapshot,
  CalendarAgenda,
  ExtracurricularItem,
  FocusSandData,
  LockInClassItem,
  MediaTrack,
  WeatherConfig,
  WeatherData,
} from "../types";

function localDateOffset(daysDelta = 0): string {
  const dt = new Date();
  dt.setDate(dt.getDate() + daysDelta);
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function weekStartSunday(key: string): string {
  const [y, m, d] = key.split("-").map(Number);
  const dt = new Date(y, (m || 1) - 1, d || 1);
  dt.setDate(dt.getDate() - dt.getDay());
  return `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")}`;
}

export function buildDemoAgenda(): CalendarAgenda {
  const today = localDateOffset(0);
  const tomorrow = localDateOffset(1);
  const wk = weekStartSunday(today);
  return {
    connected: true,
    authInProgress: false,
    authError: null,
    syncError: null,
    savedClientId: null,
    savedClientSecret: null,
    nextEventLabel: "Thermodynamics II · 10:00 AM",
    todayDate: today,
    weekStart: wk,
    gmailScopeGranted: true,
    lastSyncedAt: Math.floor(Date.now() / 1000),
    events: [
      {
        id: "demo-evt-1",
        date: today,
        title: "Thermodynamics II",
        startTime: "10:00 AM",
        endTime: "11:15 AM",
        color: "#38BDF8",
        meetingUrl: null,
        isAllDay: false,
        startSortKey: 1000,
        endSortKey: 1115,
      },
      {
        id: "demo-evt-2",
        date: today,
        title: "CAD Lab",
        startTime: "1:30 PM",
        endTime: "3:20 PM",
        color: "#34D399",
        meetingUrl: null,
        isAllDay: false,
        startSortKey: 1330,
        endSortKey: 1520,
      },
      {
        id: "demo-evt-3",
        date: today,
        title: "Design Review",
        startTime: "4:30 PM",
        endTime: "5:15 PM",
        color: "#A78BFA",
        meetingUrl: null,
        isAllDay: false,
        startSortKey: 1630,
        endSortKey: 1715,
      },
      {
        id: "demo-evt-4",
        date: tomorrow,
        title: "Fluid Mechanics",
        startTime: "9:30 AM",
        endTime: "10:45 AM",
        color: "#FBBF24",
        meetingUrl: null,
        isAllDay: false,
        startSortKey: 930,
        endSortKey: 1045,
      },
    ],
    tasks: [
      {
        id: "demo-task-1",
        date: today,
        title: "Finish Problem Set 4",
        timeLabel: "Due today",
        completed: false,
      },
      {
        id: "demo-task-2",
        date: today,
        title: "Export CAD assembly STEP",
        timeLabel: "CAD Lab",
        completed: false,
      },
      {
        id: "demo-task-3",
        date: today,
        title: "Review lab safety notes",
        timeLabel: "Done",
        completed: true,
      },
    ],
  };
}

export const DEMO_MEDIA: MediaTrack = {
  hasSession: true,
  title: "Midnight Drive",
  artist: "Neon Drift",
  album: "Analog Horizons",
  source: "Spotify",
  sourceApp: "Spotify",
  durationMs: 236000,
  positionMs: 102000,
  durationSecs: 236,
  positionSecs: 102,
  isPlaying: true,
  thumbnailBase64: null,
  accentFrom: "#38BDF8",
  accentTo: "#A78BFA",
};

export const DEMO_ACTIVITY: ActivityState = {
  mode: "media",
  title: "Midnight Drive",
  sourceApp: "Spotify",
  accentKind: "spotify",
  isPlaying: true,
  audioActive: true,
  geminiActive: false,
  processActive: false,
  processLabel: null,
  geminiElapsedSecs: 0,
  media: DEMO_MEDIA,
};

export const DEMO_AUDIO: AudioSnapshot = {
  volumePercent: 72,
  muted: false,
  boostActive: false,
  boostAvailable: true,
  boostDb: 0,
  boostStatus: null,
  deviceName: "Sony WH-1000XM5 Stereo",
  audioDeviceName: "WH-1000XM5",
  audioDeviceBattery: 88,
};

export const DEMO_WEATHER_CONFIG: WeatherConfig = {
  active: {
    name: "Austin",
    region: "TX",
    country: "US",
    lat: 30.2672,
    lon: -97.7431,
  },
  pinned: [
    { name: "Austin", region: "TX", country: "US", lat: 30.2672, lon: -97.7431 },
    { name: "Seattle", region: "WA", country: "US", lat: 47.6062, lon: -122.3321 },
  ],
  unit: "F",
};

export function buildDemoWeather(): WeatherData {
  return {
    locationLabel: "Austin, TX",
    location: DEMO_WEATHER_CONFIG.active,
    currentTempF: 72,
    feelsLikeF: 72,
    condition: "Clear",
    iconKey: "clear_day",
    code: 0,
    isDay: true,
    highF: 78,
    lowF: 58,
    humidityPct: 42,
    windMph: 7,
    provider: "Demo",
    isCached: false,
    updatedAt: Date.now(),
    hourly: [
      { timeLabel: "3 PM", tempF: 74, iconKey: "clear_day", code: 0, isDay: true },
      { timeLabel: "4 PM", tempF: 76, iconKey: "clear_day", code: 0, isDay: true },
      { timeLabel: "5 PM", tempF: 77, iconKey: "partly_cloudy_day", code: 2, isDay: true },
      { timeLabel: "6 PM", tempF: 75, iconKey: "partly_cloudy_day", code: 2, isDay: true },
      { timeLabel: "7 PM", tempF: 71, iconKey: "clear_night", code: 0, isDay: false },
      { timeLabel: "8 PM", tempF: 68, iconKey: "clear_night", code: 0, isDay: false },
    ],
    daily: [
      { dayLabel: "Today", iconKey: "clear_day", code: 0, precipChance: 0, lowF: 58, highF: 78 },
      { dayLabel: "Mon", iconKey: "partly_cloudy_day", code: 2, precipChance: 10, lowF: 60, highF: 79 },
      { dayLabel: "Tue", iconKey: "clear_day", code: 0, precipChance: 0, lowF: 57, highF: 76 },
      { dayLabel: "Wed", iconKey: "rain", code: 61, precipChance: 40, lowF: 55, highF: 71 },
    ],
  };
}

export const DEMO_CLASSES: LockInClassItem[] = [
  { id: "demo-c1", title: "Thermodynamics II", color: "#38BDF8", hidden: false, isCustom: true },
  { id: "demo-c2", title: "CAD Lab", color: "#34D399", hidden: false, isCustom: true },
  { id: "demo-c3", title: "Fluid Mechanics", color: "#FBBF24", hidden: false, isCustom: true },
];

export const DEMO_EXTRACURRICULARS: ExtracurricularItem[] = [
  { id: "demo-e1", title: "Robotics Club", color: "#A78BFA" },
  { id: "demo-e2", title: "Design Review", color: "#F472B6" },
];

// 14h 20m = 51,600 seconds
export const DEMO_SAND: FocusSandData = {
  totalSeconds: 51600,
  sessionCount: 18,
  byTag: {
    "class:thermodynamics ii": {
      label: "Thermodynamics II",
      category: "class",
      color: "#38BDF8",
      seconds: 21600,
    },
    "class:cad lab": {
      label: "CAD Lab",
      category: "class",
      color: "#34D399",
      seconds: 14400,
    },
    "class:fluid mechanics": {
      label: "Fluid Mechanics",
      category: "class",
      color: "#FBBF24",
      seconds: 9600,
    },
    "extracurricular:robotics club": {
      label: "Robotics Club",
      category: "extracurricular",
      color: "#A78BFA",
      seconds: 6000,
    },
  },
  sessions: [],
};

export const DEMO_ANTIGRAVITY_SNAPSHOT: AntigravitySnapshot = {
  isRunning: true,
  statusLabel: "Antigravity",
  elapsedSecs: 94,
  activeWorkspace: "C:\\Projects\\gemini-island",
  workspaceName: "gemini-island",
  workspaces: [
    { path: "C:\\Projects\\gemini-island", name: "gemini-island", isActive: true, isCustom: false },
    { path: "C:\\Projects\\aero-sim", name: "aero-sim", isActive: false, isCustom: true },
  ],
  pipeline: { read: "done", edit: "done", run: "active", done: "pending" },
  changedFileCount: 3,
  diff: {
    fileName: "window.rs",
    relativePath: "src-tauri/src/window.rs",
    languageBadge: "RS",
    isGitDiff: true,
    isPreview: false,
    lines: [
      { lineNo: 421, kind: "context", text: "let Some((_, mon, work)) = primary_monitor_metrics() else {" },
      { lineNo: 422, kind: "del", text: "let x = mon.left + margin_left;" },
      { lineNo: 423, kind: "add", text: "let taskbar_h = ((mon.bottom - work.bottom) as f64 / scale);" },
      { lineNo: 424, kind: "add", text: "let x = anchor_x(&mon, offsets, win_w, scale);" },
    ],
  },
  activeCommand: "cargo build --release",
  commandStatus: "running",
  antigravityWindowFound: true,
  antigravityInstalled: true,
  gitAvailable: true,
};
