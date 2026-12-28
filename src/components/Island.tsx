import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent,
  type WheelEvent,
} from "react";
import { AnimatePresence, MotionConfig, motion } from "framer-motion";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Bell,
  BookOpen,
  Calendar,
  Check,
  ChevronRight,
  CloudSun,
  Crop,
  Download,
  Droplets,
  Home,
  Inbox,
  Moon,
  MoreHorizontal,
  Music2,
  Pause,
  Play,
  Power,
  RefreshCw,
  Settings,
  SkipBack,
  SkipForward,
  Sparkles,
  Timer,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";
import { AiProviderIcon, getAiOpenLabel } from "./AiProviderIcon";
import { getWorkspaceToolIcon, getWorkspaceToolLabel } from "./WorkspaceToolMeta";
import {
  CompanionEyes,
  type CompanionReaction,
  type EyeExpression,
  type SleepPhase,
} from "./CompanionFace";
import {
  CollapsedMicroWidget,
  resolveCollapsedWidgetAvailability,
} from "./CollapsedMicroWidget";
import { extractAlbumAccent, type AlbumAccent } from "../lib/albumAccent";
import { AudioVisualizer } from "./AudioVisualizer";
import { HomeSlide } from "./HomeSlide";
import { AntigravitySlide } from "./AntigravitySlide";
import { MediaSlide } from "./MediaSlide";
import { WeatherSlide } from "./WeatherSlide";
import { FocusSlide } from "./FocusSlide";
import { StudySlide } from "./StudySlide";
import {
  TraySlide,
  formatBytes,
  type TrayErrorState,
  type TrayStage,
} from "./TraySlide";
import { CalendarSlide } from "./CalendarSlide";
import { VolumeSlide } from "./VolumeSlide";
import { PositionEditor } from "./PositionEditor";

const OnboardingWizard = lazy(() => import("./OnboardingWizard"));
import {
  DEMO_ACTIVITY,
  DEMO_ANTIGRAVITY_SNAPSHOT,
  DEMO_AUDIO,
  DEMO_MEDIA,
  DEMO_TRAY_FILES,
  DEMO_WEATHER_CONFIG,
  buildDemoAgenda,
  buildDemoWeather,
} from "../lib/demoData";
import * as ipc from "../lib/ipc";
import { formatElapsedClock } from "../lib/time";
import { WEATHER_REFRESH_MS } from "../lib/weather";
import { useFocusMode } from "../lib/useFocusMode";
import { useTaskReminders } from "../lib/useReminders";
import {
  DEFAULT_HOTKEYS_CONFIG,
  DEFAULT_VISUAL_PREFS,
  GLASS_PRESETS,
  ISLAND_GEOMETRY,
  SLIDE_ORDER,
  normalizePositionPreset,
  type ActivityState,
  type AntigravitySnapshot,
  type AppPreferences,
  type AudioLevelPayload,
  type AudioSnapshot,
  type CalendarAgenda,
  type DisplayInfo,
  type HotkeyActionId,
  type HotkeysStatus,
  type IslandTheme,
  type MediaTrack,
  type PhoneTransferReceivedPayload,
  type PhoneTransferSession,
  type PhoneTransferStatusPayload,
  type PillMode,
  type PositionPreset,
  type PowerStatus,
  type SlideId,
  type TrayConvertBanner,
  type TrayFileItem,
  type TrayProgressPayload,
  type UpdaterProgressPayload,
  type UpdaterStatus,
  type WeatherConfig,
  type WeatherData,
  type WeatherLocation,
  type WeatherUnit,
  type WindowOffsets,
  type WorkspaceToolStatus,
} from "../types";

// Silky, critically-damped fluid curves ("zero sharp animations" pass).
const SPRING_MORPH = {
  type: "spring" as const,
  stiffness: 260,
  damping: 28,
  mass: 0.9,
};

const SPRING_HOVER = {
  type: "spring" as const,
  stiffness: 280,
  damping: 26,
};

const SPRING_TAB = {
  type: "spring" as const,
  stiffness: 280,
  damping: 29,
  mass: 0.9,
};

const CONTENT_TRANSITION = {
  duration: 0.28,
  ease: [0.22, 1, 0.36, 1] as const,
};

const SLIDE_VARIANTS = {
  enter: (direction: number) => ({
    x: direction >= 0 ? 5 : -5,
    opacity: 0,
  }),
  center: {
    x: 0,
    opacity: 1,
    transition: {
      duration: 0.28,
      ease: [0.22, 1, 0.36, 1] as const,
      delay: 0.025,
    },
  },
  exit: (direction: number) => ({
    x: direction >= 0 ? -5 : 5,
    opacity: 0,
    transition: {
      duration: 0.16,
      ease: [0.22, 1, 0.36, 1] as const,
    },
  }),
};

const NAV_ITEMS: { id: SlideId; label: string; icon: typeof Home; glanceX: number }[] = [
  { id: "home", label: "Home", icon: Home, glanceX: 0 },
  { id: "antigravity", label: "Antigravity", icon: Sparkles, glanceX: 0.35 },
  { id: "music", label: "Music", icon: Music2, glanceX: 0.1 },
  { id: "weather", label: "Weather", icon: CloudSun, glanceX: 0.2 },
  { id: "focus", label: "Lock-In", icon: Timer, glanceX: 0 },
  { id: "study", label: "Study", icon: BookOpen, glanceX: -0.1 },
  { id: "tray", label: "Tray", icon: Inbox, glanceX: -0.18 },
  { id: "calendar", label: "Calendar", icon: Calendar, glanceX: -0.25 },
  { id: "volume", label: "Volume", icon: Volume2, glanceX: 0.4 },
];

// Ultra-subtle neutral SVG grain for clear frosted glass realism.
const NOISE_SVG_DATA_URL =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='120' height='120' viewBox='0 0 120 120'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.85' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='120' height='120' filter='url(%23n)' opacity='1'/%3E%3C/svg%3E\")";

const CALENDAR_POLL_MS = 5 * 60 * 1000;
const SHRINK_GRACE_MS = 2500;

function formatElapsed(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const min = Math.floor(s / 60);
  const rem = s % 60;
  return `${min}:${rem.toString().padStart(2, "0")}`;
}

function localTodayKey(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function weekStartSunday(key: string): string {
  const [y, m, d] = key.split("-").map(Number);
  const dt = new Date(y, (m || 1) - 1, d || 1);
  dt.setDate(dt.getDate() - dt.getDay());
  return `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")}`;
}

function baseNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function makeInitialAgenda(): CalendarAgenda {
  const todayDate = localTodayKey();
  return {
    connected: false,
    authInProgress: false,
    authError: null,
    syncError: null,
    savedClientId: null,
    hasSavedClientSecret: false,
    nextEventLabel: "Calendar",
    todayDate,
    weekStart: weekStartSunday(todayDate),
    events: [],
    tasks: [],
    lastSyncedAt: null,
  };
}

const EMPTY_MEDIA: MediaTrack = {
  hasSession: false,
  title: "",
  artist: "",
  album: "",
  source: "",
  sourceApp: "",
  durationMs: 0,
  positionMs: 0,
  durationSecs: 0,
  positionSecs: 0,
  isPlaying: false,
  thumbnailBase64: null,
  accentFrom: "#6366F1",
  accentTo: "#A855F7",
};

const EMPTY_ACTIVITY: ActivityState = {
  mode: "idle",
  title: "",
  sourceApp: "",
  accentKind: "idle",
  isPlaying: false,
  audioActive: false,
  geminiActive: false,
  geminiElapsedSecs: 0,
  media: null,
};

const DEFAULT_AUDIO: AudioSnapshot = {
  volumePercent: 50,
  muted: false,
  boostActive: false,
  boostAvailable: false,
  boostDb: 0,
  boostStatus: null,
  deviceName: "Default Output",
  audioDeviceName: "Default Output",
  audioDeviceBattery: null,
};

const ZERO_LEVELS: [number, number, number, number, number] = [0, 0, 0, 0, 0];

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

interface RimStyle {
  border: string;
  outerGlow: string;
}

/**
 * Low-tone glass rim styling:
 * - Gemini / Antigravity active: understated translucent Gemini rainbow rim + whisper-thin glow.
 * - Everything else (Idle, Media, Weather, Calendar, Volume, Lock-In): simple low-tone white glass cast.
 */
function rimStyleForState(
  geminiRimActive: boolean,
  isGlass: boolean,
): RimStyle {
  if (geminiRimActive) {
    return {
      border: "rgba(255, 255, 255, 0.14)",
      outerGlow:
        "0 0 18px rgba(96, 165, 250, 0.12), 0 0 12px rgba(167, 139, 250, 0.10), 0 0 8px rgba(244, 114, 182, 0.08)",
    };
  }
  return {
    border: isGlass ? "rgba(255, 255, 255, 0.22)" : "rgba(255, 255, 255, 0.14)",
    outerGlow: "0 0 0 0px rgba(255,255,255,0)",
  };
}

export function Island() {
  const [expanded, setExpanded] = useState(false);
  const [activeSlide, setActiveSlide] = useState<SlideId>("home");
  const [slideDirection, setSlideDirection] = useState(0);
  const [editingPosition, setEditingPosition] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [theme, setTheme] = useState<IslandTheme>("glass");
  const [backdropUrl, setBackdropUrl] = useState<string | null>(null);
  const [pillBackdropUrl, setPillBackdropUrl] = useState<string | null>(null);
  const [calendarLoading, setCalendarLoading] = useState(false);

  const [agenda, setAgenda] = useState<CalendarAgenda>(makeInitialAgenda);
  const [activity, setActivity] = useState<ActivityState>(EMPTY_ACTIVITY);
  const [displayedActivity, setDisplayedActivity] = useState<ActivityState>(EMPTY_ACTIVITY);
  const [agSnapshot, setAgSnapshot] = useState<AntigravitySnapshot | null>(null);
  const [toolStatus, setToolStatus] = useState<WorkspaceToolStatus | null>(null);
  const [agLoading, setAgLoading] = useState(false);
  const [pillActiveVisible, setPillActiveVisible] = useState(false);
  const [media, setMedia] = useState<MediaTrack>(EMPTY_MEDIA);
  const [audio, setAudio] = useState<AudioSnapshot>(DEFAULT_AUDIO);
  const [audioPeak, setAudioPeak] = useState(0);
  const [audioLevels, setAudioLevels] = useState<[number, number, number, number, number]>(
    ZERO_LEVELS,
  );
  const [offsets, setOffsets] = useState<WindowOffsets>({
    marginLeft: 12,
    marginBottom: 4,
    marginTop: 8,
    positionPreset: "bottom-left",
  });
  const [displayInfo, setDisplayInfo] = useState<DisplayInfo | null>(null);
  const [preferences, setPreferences] = useState<AppPreferences>({
    preferredBrowser: "default",
    showAntigravityTab: true,
    aiProvider: "gemini",
    customAiName: "",
    customAiUrl: "",
    workspaceTool: "antigravity",
    customToolName: "",
    customToolTarget: "",
    ...DEFAULT_VISUAL_PREFS,
    fullscreenAutoHide: true,
    autoCheckUpdates: true,
    hotkeys: DEFAULT_HOTKEYS_CONFIG,
  });
  const [hotkeysStatus, setHotkeysStatus] = useState<HotkeysStatus | null>(null);
  const [updaterStatus, setUpdaterStatus] = useState<UpdaterStatus | null>(null);
  const [fullscreenHidden, setFullscreenHidden] = useState(false);
  const fullscreenHiddenRef = useRef(false);
  fullscreenHiddenRef.current = fullscreenHidden;
  const [widgetNowMs, setWidgetNowMs] = useState(() => Date.now());
  const [albumAccent, setAlbumAccent] = useState<AlbumAccent | null>(null);
  const [powerStatus, setPowerStatus] = useState<PowerStatus>({
    onAc: true,
    batteryPercent: null,
    hasBattery: false,
    justPluggedIn: false,
  });
  const [pluggedInPulse, setPluggedInPulse] = useState(false);
  const pluggedInTimerRef = useRef<number | undefined>(undefined);
  const [sleepPhase, setSleepPhase] = useState<SleepPhase>("awake");
  const [wakeKey, setWakeKey] = useState(0);
  const sleepPhaseRef = useRef<SleepPhase>("awake");
  sleepPhaseRef.current = sleepPhase;
  const drowsyTimerRef = useRef<number | undefined>(undefined);
  const idleSleepEnabledRef = useRef(true);
  idleSleepEnabledRef.current = preferences.idleSleepEnabled;
  const [dragProximity, setDragProximity] = useState(0);
  const [volumeReactActive, setVolumeReactActive] = useState(false);
  const volumeReactTimerRef = useRef<number | undefined>(undefined);
  const sheenRef = useRef<HTMLDivElement>(null);
  const [panelHovered, setPanelHovered] = useState(false);
  const [demoMode, setDemoMode] = useState(false);
  const [demoView, setDemoView] = useState<string | null>(null);
  const [demoExpression, setDemoExpression] = useState<EyeExpression | undefined>(undefined);
  const [onboardingActive, setOnboardingActive] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState(0);

  // Multi-provider Rust weather state (persisted active location, pinned cities, °F/°C)
  const [weather, setWeather] = useState<WeatherData | null>(null);
  const [weatherConfig, setWeatherConfig] = useState<WeatherConfig | null>(null);
  const [weatherLoading, setWeatherLoading] = useState(false);
  const [weatherError, setWeatherError] = useState<string | null>(null);

  // Lock-In / Focus Mode state (zero idle bloat, persisted totals & reminder intervals)
  const focus = useFocusMode(demoMode);

  // Tray drag-and-drop swallow & Gmail state
  const [trayStage, setTrayStage] = useState<TrayStage>("empty");
  const [dragFileCount, setDragFileCount] = useState(1);
  const [stagedFiles, setStagedFiles] = useState<TrayFileItem[]>([]);
  const [keptFiles, setKeptFiles] = useState<TrayFileItem[]>([]);
  const [trayProgressPct, setTrayProgressPct] = useState(0);
  const [trayProgressPopped, setTrayProgressPopped] = useState(false);
  const [trayProgressLabel, setTrayProgressLabel] = useState("");
  const [lastSentUrl, setLastSentUrl] = useState<string | null>(null);
  const [lastSentBrave, setLastSentBrave] = useState(true);
  const [lastSentBrowserLabel, setLastSentBrowserLabel] = useState<string | undefined>(undefined);
  const [lastSentNames, setLastSentNames] = useState<string[]>([]);
  const [trayError, setTrayError] = useState<TrayErrorState | null>(null);
  const [ffmpegAvailable, setFfmpegAvailable] = useState(false);
  const [convertBanner, setConvertBanner] = useState<TrayConvertBanner | null>(null);
  const [snipBanner, setSnipBanner] = useState<string | null>(null);
  const [receiveBanner, setReceiveBanner] = useState<string | null>(null);

  // Instant Phone Transfer (two-way ephemeral local HTTP + offline SVG QR) state
  const [phoneSession, setPhoneSession] = useState<PhoneTransferSession | null>(null);
  const [phoneMode, setPhoneMode] = useState<"send" | "receive">("send");
  const [phoneStatus, setPhoneStatus] = useState<
    "ready" | "connected" | "completed" | "expired" | "closed" | "error"
  >("ready");
  const [phoneStatusMessage, setPhoneStatusMessage] = useState("");
  const [phoneRemainingSecs, setPhoneRemainingSecs] = useState(90);
  const [phoneReceivedFilesCount, setPhoneReceivedFilesCount] = useState(0);
  const [phoneReceivedPaths, setPhoneReceivedPaths] = useState<string[]>([]);
  const [phoneLastReceivedKind, setPhoneLastReceivedKind] = useState<"files" | "text" | null>(null);
  const [phoneReceivedText, setPhoneReceivedText] = useState<{
    text: string;
    isUrl: boolean;
  } | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const phoneSessionRef = useRef<PhoneTransferSession | null>(null);
  phoneSessionRef.current = phoneSession;
  const phoneStatusRef = useRef(phoneStatus);
  phoneStatusRef.current = phoneStatus;
  const phoneModeRef = useRef(phoneMode);
  phoneModeRef.current = phoneMode;
  const phoneCountdownRef = useRef<number | undefined>(undefined);
  const phoneDeadlineMsRef = useRef<number>(0);
  const phoneReqIdRef = useRef(0);
  const phoneReceiveInFlightRef = useRef(false);
  const trayStageBeforeDragRef = useRef<TrayStage>("empty");
  const preferencesRef = useRef(preferences);
  preferencesRef.current = preferences;
  const prefsReqIdRef = useRef(0);
  const prefsSaveTimerRef = useRef<number | undefined>(undefined);

  // Unified Task Reminders brief happy blink hold on peek completion
  const [peekHappyHold, setPeekHappyHold] = useState(false);
  const peekHappyTimerRef = useRef<number | undefined>(undefined);
  const legacyMigratedRef = useRef(false);

  // Companion eye tracking, live reaction & organic bubble bounce state
  const [pillHovered, setPillHovered] = useState(false);
  const [look, setLook] = useState({ x: 0, y: 0 });
  const [reaction, setReaction] = useState<CompanionReaction | null>(null);
  const [bounceKey, setBounceKey] = useState(0);
  const triggerBounce = useCallback(() => setBounceKey((k) => k + 1), []);
  const reactionCounterRef = useRef(0);
  const glanceClearRef = useRef<number | undefined>(undefined);

  const containerRef = useRef<HTMLDivElement>(null);
  const expandedRef = useRef(expanded);
  expandedRef.current = expanded;

  const onboardingActiveRef = useRef(onboardingActive);
  onboardingActiveRef.current = onboardingActive;

  const activeSlideRef = useRef(activeSlide);
  activeSlideRef.current = activeSlide;

  const themeRef = useRef(theme);
  themeRef.current = theme;

  const offsetsRef = useRef(offsets);
  offsetsRef.current = offsets;

  const activePreset: PositionPreset = normalizePositionPreset(offsets.positionPreset);
  const horizAlign: "left" | "center" | "right" =
    activePreset === "bottom-right" ||
    activePreset === "top-right" ||
    activePreset === "right-side"
      ? "right"
      : activePreset === "top-middle"
        ? "center"
        : "left";
  const vertAlign: "top" | "middle" | "bottom" =
    activePreset === "top-left" ||
    activePreset === "top-middle" ||
    activePreset === "top-right"
      ? "top"
      : activePreset === "left-side" || activePreset === "right-side"
        ? "middle"
        : "bottom";
  const isTopAnchor = vertAlign === "top";
  const isSideAnchor = vertAlign === "middle";

  const agendaConnectedRef = useRef(agenda.connected);
  agendaConnectedRef.current = agenda.connected;

  const weekStartRef = useRef(agenda.weekStart);
  weekStartRef.current = agenda.weekStart;

  const trayStageRef = useRef(trayStage);
  trayStageRef.current = trayStage;

  const trayErrorRef = useRef(trayError);
  trayErrorRef.current = trayError;

  const stagedFilesRef = useRef(stagedFiles);
  stagedFilesRef.current = stagedFiles;

  const dragActiveRef = useRef(false);
  const expandedBeforeDragRef = useRef(false);
  const slideBeforeDragRef = useRef<SlideId>("home");
  const dragLeaveTimerRef = useRef<number | undefined>(undefined);
  const trayRunIdRef = useRef(0);
  const trayBackendPctRef = useRef(0);
  const trayRafRef = useRef<number | undefined>(undefined);
  const trayStageTimerRef = useRef<number | undefined>(undefined);
  const sentAutoCollapseTimerRef = useRef<number | undefined>(undefined);
  const lastMailTargetRef = useRef<TrayFileItem[]>([]);

  const shrinkTimerRef = useRef<number | undefined>(undefined);
  const lowMemTimerRef = useRef<number | undefined>(undefined);
  const backdropClearTimerRef = useRef<number | undefined>(undefined);
  const suppressBlurUntilRef = useRef(0);
  const wheelLockRef = useRef(0);
  const swipeStartRef = useRef<{ x: number; y: number } | null>(null);
  const lastCaptureAtRef = useRef(0);
  const lastPillCaptureAtRef = useRef(0);

  // Inline collapsed media pill vertical hover volume slider state
  const [volPopoverOpen, setVolPopoverOpen] = useState(false);
  const [volDragging, setVolDragging] = useState(false);
  const volCloseTimerRef = useRef<number | undefined>(undefined);
  const volTrackRef = useRef<HTMLDivElement>(null);
  const volDraggingRef = useRef(false);
  volDraggingRef.current = volDragging;

  const triggerReaction = useCallback(
    (kind: CompanionReaction["kind"], glanceX?: number, glanceY?: number) => {
      reactionCounterRef.current += 1;
      const id = reactionCounterRef.current;
      setReaction({ id, kind, glanceX, glanceY });
      window.clearTimeout(glanceClearRef.current);
      if (kind === "glance") {
        glanceClearRef.current = window.setTimeout(() => {
          setReaction((prev) => (prev?.id === id ? null : prev));
        }, 720);
      }
    },
    [],
  );

  const refreshPillBackdrop = useCallback((force = false) => {
    if (!isTauriEnv() || themeRef.current !== "glass" || fullscreenHiddenRef.current) return;
    const now = Date.now();
    if (!force && now - lastPillCaptureAtRef.current < 180) return;
    lastPillCaptureAtRef.current = now;
    void ipc
      .capturePillBackdrop()
      .then((url) => {
        if (!url) return;
        setPillBackdropUrl((prev) => (prev === url ? prev : url));
      })
      .catch(() => {});
  }, []);

  const refreshBackdrop = useCallback((force = false) => {
    if (!isTauriEnv() || themeRef.current !== "glass" || fullscreenHiddenRef.current) return;
    const now = Date.now();
    if (!force && now - lastCaptureAtRef.current < 180) return;
    lastCaptureAtRef.current = now;
    void ipc
      .captureBackdrop()
      .then((url) => {
        if (!url) return;
        setBackdropUrl((prev) => (prev === url ? prev : url));
      })
      .catch(() => {});
  }, []);

  const refreshAntigravity = useCallback(async (showLoading = false) => {
    if (!isTauriEnv()) return;
    if (showLoading) setAgLoading(true);
    try {
      const snap = await ipc.getAntigravitySnapshot();
      setAgSnapshot(snap);
    } catch {
      // ignore transient errors
    } finally {
      if (showLoading) setAgLoading(false);
    }
  }, []);

  const refreshWorkspaceTool = useCallback(async (showLoading = false) => {
    if (!isTauriEnv()) return;
    if (showLoading) setAgLoading(true);
    try {
      const status = await ipc.getWorkspaceToolStatus();
      setToolStatus(status);
    } catch {
      // ignore transient errors
    } finally {
      if (showLoading) setAgLoading(false);
    }
  }, []);

  const refreshCalendarWeek = useCallback(async (targetWeekStart?: string) => {
    if (!isTauriEnv()) return;
    const wk = targetWeekStart ?? weekStartRef.current;
    setCalendarLoading(true);
    try {
      const next = await ipc.fetchCalendarWeek(wk);
      setAgenda(next);
    } catch {
      // Surfaced via agenda.syncError from Rust.
    } finally {
      setCalendarLoading(false);
    }
  }, []);

  const refreshWeather = useCallback(async (location?: WeatherLocation) => {
    if (!isTauriEnv()) return;
    setWeatherLoading(true);
    setWeatherError(null);
    try {
      const snap = await ipc.getWeather(location);
      setWeather(snap);
    } catch (err) {
      setWeatherError(
        typeof err === "string" && err.trim()
          ? err
          : "Weather service unavailable",
      );
    } finally {
      setWeatherLoading(false);
    }
  }, []);

  const handleSelectWeatherLocation = useCallback(
    async (loc: WeatherLocation) => {
      if (!isTauriEnv()) return;
      try {
        const nextCfg = await ipc.setActiveWeatherLocation(loc);
        setWeatherConfig(nextCfg);
      } catch {
        // continue fetching anyway
      }
      void refreshWeather(loc);
    },
    [refreshWeather],
  );

  const handleToggleWeatherPin = useCallback(async (loc: WeatherLocation) => {
    if (!isTauriEnv()) return;
    try {
      const nextCfg = await ipc.togglePinWeatherLocation(loc);
      setWeatherConfig(nextCfg);
    } catch {
      // ignore transient error
    }
  }, []);

  const handleRemoveWeatherPin = useCallback(async (loc: WeatherLocation) => {
    if (!isTauriEnv()) return;
    try {
      const nextCfg = await ipc.removePinnedWeatherLocation(loc);
      setWeatherConfig(nextCfg);
    } catch {
      // ignore transient error
    }
  }, []);

  const handleToggleWeatherUnit = useCallback(async (unit: WeatherUnit) => {
    if (!isTauriEnv()) return;
    try {
      const nextCfg = await ipc.setWeatherUnit(unit);
      setWeatherConfig(nextCfg);
    } catch {
      // ignore transient error
    }
  }, []);

  // Load persisted weather config + initial forecast from Rust and refresh gently every 20 minutes.
  useEffect(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc
      .getWeatherConfig()
      .then((cfg) => {
        setWeatherConfig(cfg);
        return refreshWeather(cfg.active);
      })
      .catch(() => {
        void refreshWeather();
      });
    const id = window.setInterval(() => {
      if (fullscreenHiddenRef.current) return;
      void refreshWeather();
    }, WEATHER_REFRESH_MS);
    return () => window.clearInterval(id);
  }, [refreshWeather, demoMode]);

  // Compute exact 6-state PillMode and push it to Rust hit-testing.
  const canReminderPeek =
    !expanded &&
    !onboardingActive &&
    !fullscreenHidden &&
    !focus.lockedIn &&
    !volPopoverOpen &&
    !dragActive &&
    !(focus.lockedIn && focus.activeNudge);
  const handleCompleteTaskById = useCallback((id: string) => {
    if (isTauriEnv() && !demoMode) {
      void ipc.toggleCalendarTask(id).then(setAgenda);
    } else {
      setAgenda((prev) => ({
        ...prev,
        tasks: prev.tasks.map((t) =>
          t.id === id ? { ...t, completed: true } : t,
        ),
      }));
    }
  }, [demoMode]);

  const reminders = useTaskReminders({
    tasks: agenda.tasks,
    todayDate: agenda.todayDate,
    demoMode,
    canPeek: canReminderPeek,
    onCompleteTask: handleCompleteTaskById,
  });

  // One-time safe migration: move any uncompleted legacy reminders.json item into the unified Calendar Tasks list.
  useEffect(() => {
    if (!agenda.connected || demoMode || !isTauriEnv() || legacyMigratedRef.current) {
      return;
    }
    legacyMigratedRef.current = true;
    void ipc
      .popLegacyReminderTitles()
      .then(async (titles) => {
        if (!titles || titles.length === 0) return;
        const existingLower = new Set(
          agenda.tasks.map((t) => t.title.trim().toLowerCase()),
        );
        let allOk = true;
        for (const title of titles) {
          if (existingLower.has(title.trim().toLowerCase())) continue;
          try {
            const updated = await ipc.addCalendarTask(title, agenda.todayDate);
            setAgenda(updated);
            if (updated.syncError) {
              allOk = false;
            }
          } catch {
            allOk = false;
          }
        }
        if (allOk) {
          await ipc.clearLegacyRemindersFile().catch(() => {});
        }
      })
      .catch(() => {});
  }, [agenda.connected, agenda.todayDate, demoMode]);

  const isCalendarExpanded =
    expanded && !editingPosition && activeSlide === "calendar";
  const isReminderPeek =
    !expanded &&
    !fullscreenHidden &&
    !focus.lockedIn &&
    (reminders.isPeeking || peekHappyHold);
  const isUpdaterBusy =
    updaterStatus?.state === "downloading" ||
    updaterStatus?.state === "verifying" ||
    updaterStatus?.state === "installing";
  const isUpdatePeek =
    !expanded &&
    !onboardingActive &&
    !fullscreenHidden &&
    !focus.lockedIn &&
    !isReminderPeek &&
    Boolean(
      updaterStatus?.availableVersion &&
        (updaterStatus.peekVisible || isUpdaterBusy) &&
        (updaterStatus.state === "available" || isUpdaterBusy) &&
        (updaterStatus.isTestBanner ||
          isUpdaterBusy ||
          !(displayedActivity.mode === "media" && displayedActivity.isPlaying)),
    );
  const showActiveCapsule =
    pillActiveVisible || focus.lockedIn || isReminderPeek || isUpdatePeek;
  const isMediaInlinePill =
    !expanded &&
    !focus.lockedIn &&
    !isReminderPeek &&
    !isUpdatePeek &&
    showActiveCapsule &&
    displayedActivity.mode !== "gemini";

  // Refresh collapsed micro-widget clock / countdown / battery strictly when visible & selected.
  useEffect(() => {
    if (fullscreenHidden || expanded || showActiveCapsule) return;
    const mode = preferences.collapsedWidget;
    if (mode === "clock" || mode === "next_event") {
      setWidgetNowMs(Date.now());
      const id = window.setInterval(() => {
        setWidgetNowMs(Date.now());
      }, 30_000);
      return () => window.clearInterval(id);
    }
    if (mode === "battery" && isTauriEnv() && !demoMode) {
      void ipc.getPowerStatus().then(setPowerStatus).catch(() => {});
      const id = window.setInterval(() => {
        void ipc.getPowerStatus().then(setPowerStatus).catch(() => {});
      }, 60_000);
      return () => window.clearInterval(id);
    }
    return undefined;
  }, [fullscreenHidden, expanded, showActiveCapsule, preferences.collapsedWidget, demoMode]);

  const effectiveCollapsedWidget =
    !expanded && !showActiveCapsule
      ? resolveCollapsedWidgetAvailability(
          preferences.collapsedWidget,
          weather,
          agenda,
          powerStatus,
          widgetNowMs,
        )
      : "none";
  const showMicroWidget = effectiveCollapsedWidget !== "none";

  const currentPillMode: PillMode = expanded
    ? isCalendarExpanded
      ? "expanded_calendar"
      : "expanded"
    : isReminderPeek || isUpdatePeek
      ? "reminder_pill"
      : isMediaInlinePill
        ? "media_pill"
        : showActiveCapsule
          ? "active_pill"
          : effectiveCollapsedWidget === "next_event"
            ? "widget_event_pill"
            : showMicroWidget
              ? "widget_pill"
              : "idle";

  useEffect(() => {
    if (!isTauriEnv()) return;
    void ipc.setPillMode(currentPillMode);
  }, [currentPillMode]);

  // Close vertical volume popover if pill leaves media mode or expands.
  useEffect(() => {
    if (!isMediaInlinePill && volPopoverOpen) {
      window.clearTimeout(volCloseTimerRef.current);
      setVolPopoverOpen(false);
      setVolDragging(false);
      if (isTauriEnv()) {
        void ipc.setVolumePopoverOpen(false, 0, 0, 0);
      }
    }
  }, [isMediaInlinePill, volPopoverOpen]);

  // Keep Rust hit-testing synchronized with the vertical volume line attached to the volume icon.
  const VOL_POPOVER_WIDTH = 34;
  const VOL_POPOVER_HEIGHT = isSideAnchor ? 136 : 150;
  const VOL_POPOVER_GAP = 8;
  const VOL_POPOVER_X_OFFSET = ISLAND_GEOMETRY.mediaPillWidth - 44;

  const openVolPopover = useCallback(() => {
    window.clearTimeout(volCloseTimerRef.current);
    volCloseTimerRef.current = undefined;
    window.clearTimeout(lowMemTimerRef.current);
    lowMemTimerRef.current = undefined;
    window.clearTimeout(backdropClearTimerRef.current);
    backdropClearTimerRef.current = undefined;
    if (isTauriEnv()) {
      void ipc.setMemoryUsageLow(false);
      void ipc
        .refreshAudioBluetooth()
        .then(setAudio)
        .catch(() => {});
    }
    if (!volPopoverOpen) {
      refreshBackdrop(true);
      setVolPopoverOpen(true);
    }
    if (isTauriEnv()) {
      void ipc.setVolumePopoverOpen(
        true,
        VOL_POPOVER_X_OFFSET,
        VOL_POPOVER_WIDTH,
        VOL_POPOVER_HEIGHT + VOL_POPOVER_GAP,
      );
    }
  }, [volPopoverOpen, refreshBackdrop, VOL_POPOVER_X_OFFSET, VOL_POPOVER_HEIGHT]);

  const scheduleCloseVolPopover = useCallback(() => {
    if (volDraggingRef.current) return;
    window.clearTimeout(volCloseTimerRef.current);
    volCloseTimerRef.current = window.setTimeout(() => {
      if (volDraggingRef.current) return;
      setVolPopoverOpen(false);
      if (isTauriEnv()) {
        void ipc.setVolumePopoverOpen(false, 0, 0, 0);
      }
    }, 250);
  }, []);

  // Smoothly manage State 2 auto-expand + 2.5s shrink grace period.
  useEffect(() => {
    if (activity.mode !== "idle") {
      window.clearTimeout(shrinkTimerRef.current);
      shrinkTimerRef.current = undefined;
      setDisplayedActivity(activity);
      setPillActiveVisible(true);
    } else if (pillActiveVisible) {
      if (shrinkTimerRef.current === undefined) {
        shrinkTimerRef.current = window.setTimeout(() => {
          shrinkTimerRef.current = undefined;
          setPillActiveVisible(false);
          setDisplayedActivity(EMPTY_ACTIVITY);
        }, SHRINK_GRACE_MS);
      }
    }
  }, [activity, pillActiveVisible]);

  useEffect(() => {
    return () => {
      window.clearTimeout(shrinkTimerRef.current);
      window.clearTimeout(lowMemTimerRef.current);
      window.clearTimeout(backdropClearTimerRef.current);
      window.clearTimeout(glanceClearRef.current);
      window.clearTimeout(volCloseTimerRef.current);
      window.clearTimeout(dragLeaveTimerRef.current);
      window.clearTimeout(trayStageTimerRef.current);
      window.clearTimeout(sentAutoCollapseTimerRef.current);
      window.clearInterval(phoneCountdownRef.current);
      window.clearTimeout(peekHappyTimerRef.current);
      window.clearTimeout(pluggedInTimerRef.current);
      window.clearTimeout(drowsyTimerRef.current);
      window.clearTimeout(volumeReactTimerRef.current);
      window.clearTimeout(prefsSaveTimerRef.current);
      if (trayRafRef.current !== undefined) cancelAnimationFrame(trayRafRef.current);
    };
  }, []);

  // Automatically release expanded backdrop URL after collapse finishes and switch WebView2
  // to LOW memory target level ~2s after returning to collapsed idle.
  const trayBusy =
    trayStage === "hover" ||
    trayStage === "gulping" ||
    trayStage === "processing" ||
    trayStage === "uploading" ||
    (trayStage === "phone_qr" &&
      (phoneStatus === "ready" || phoneStatus === "connected"));
  useEffect(() => {
    if (!isTauriEnv()) return;
    if (
      onboardingActive ||
      expanded ||
      pillHovered ||
      volPopoverOpen ||
      trayBusy ||
      isReminderPeek ||
      isUpdatePeek
    ) {
      window.clearTimeout(lowMemTimerRef.current);
      lowMemTimerRef.current = undefined;
      window.clearTimeout(backdropClearTimerRef.current);
      backdropClearTimerRef.current = undefined;
      void ipc.setMemoryUsageLow(false);
      return;
    }

    backdropClearTimerRef.current = window.setTimeout(() => {
      setBackdropUrl(null);
    }, 420);

    lowMemTimerRef.current = window.setTimeout(() => {
      void ipc.setMemoryUsageLow(true);
    }, 2000);

    return () => {
      window.clearTimeout(backdropClearTimerRef.current);
      window.clearTimeout(lowMemTimerRef.current);
    };
  }, [onboardingActive, expanded, pillHovered, volPopoverOpen, trayBusy, isReminderPeek, isUpdatePeek]);

  // On-demand coding/agent status: ONLY fetch when pill is expanded and tab is visible.
  // Strict low-RAM rule: zero polling when collapsed or when set to "hidden".
  const isToolTabVisible = preferences.workspaceTool !== "hidden";
  const isAntigravityTool = preferences.workspaceTool === "antigravity";
  const antigravityRunning = Boolean(
    isAntigravityTool &&
      activity.processActive &&
      activity.processLabel === "Antigravity",
  );
  useEffect(() => {
    if (!expanded || activeSlide !== "antigravity" || !isToolTabVisible || !isTauriEnv() || demoMode) {
      return;
    }
    if (isAntigravityTool) {
      void refreshAntigravity(!agSnapshot);
      if (!antigravityRunning) return;
      const id = window.setInterval(() => {
        void refreshAntigravity(false);
      }, 2500);
      return () => window.clearInterval(id);
    } else {
      void refreshWorkspaceTool(!toolStatus);
      const id = window.setInterval(() => {
        void refreshWorkspaceTool(false);
      }, 3000);
      return () => window.clearInterval(id);
    }
  }, [
    expanded,
    activeSlide,
    isToolTabVisible,
    isAntigravityTool,
    antigravityRunning,
    refreshAntigravity,
    refreshWorkspaceTool,
    demoMode,
  ]);

  // Smooth simulated visualizer loop exclusively while in Demo Mode.
  useEffect(() => {
    if (!demoMode) return;
    let phase = 0;
    const id = window.setInterval(() => {
      phase += 0.24;
      const b0 = 0.26 + Math.abs(Math.sin(phase * 1.1)) * 0.56;
      const b1 = 0.34 + Math.abs(Math.sin(phase * 1.55 + 0.9)) * 0.58;
      const b2 = 0.4 + Math.abs(Math.sin(phase * 1.9 + 1.8)) * 0.55;
      const b3 = 0.3 + Math.abs(Math.sin(phase * 1.35 + 2.6)) * 0.54;
      const b4 = 0.22 + Math.abs(Math.sin(phase * 0.95 + 3.4)) * 0.48;
      setAudioLevels([b0, b1, b2, b3, b4]);
      setAudioPeak(Math.max(b0, b1, b2, b3, b4));
    }, 85);
    return () => window.clearInterval(id);
  }, [demoMode]);

  const applyDemoData = useCallback(() => {
    setAgenda(buildDemoAgenda());
    setActivity(DEMO_ACTIVITY);
    setDisplayedActivity(DEMO_ACTIVITY);
    setPillActiveVisible(true);
    setMedia(DEMO_MEDIA);
    setAudio(DEMO_AUDIO);
    setWeatherConfig(DEMO_WEATHER_CONFIG);
    setWeather(buildDemoWeather());
    setAgSnapshot(DEMO_ANTIGRAVITY_SNAPSHOT);
  }, []);

  // Hydrate initial state, reveal window after first paint, and capture initial backdrop.
  useEffect(() => {
    if (!isTauriEnv()) return;

    const hydrate = async () => {
      const [isDemo, startOnboarding] = await Promise.all([
        ipc.getDemoMode().catch(() => false),
        ipc.getOnboardingActive().catch(() => false),
      ]);
      if (isDemo) {
        setDemoMode(true);
        applyDemoData();
        const view = await ipc.getDemoView().catch(() => null);
        setDemoView(view);
        await Promise.allSettled([
          ipc.getWindowOffsets().then(setOffsets),
          ipc.getDisplayInfo().then(setDisplayInfo),
        ]);
        if (view && view.startsWith("onboarding-step")) {
          const parsed = Number.parseInt(view.replace("onboarding-step", ""), 10);
          if (!Number.isNaN(parsed) && parsed >= 1 && parsed <= 4) {
            setOnboardingStep(parsed - 1);
          }
        }
        if (startOnboarding) {
          onboardingActiveRef.current = true;
          setOnboardingActive(true);
        } else if (view) {
          switch (view) {
            case "idle":
              setActivity(EMPTY_ACTIVITY);
              setDisplayedActivity(EMPTY_ACTIVITY);
              setPillActiveVisible(false);
              setMedia(EMPTY_MEDIA);
              setExpanded(false);
              break;
            case "home":
              setActiveSlide("home");
              setExpanded(true);
              break;
            case "expr-idle":
              setDemoExpression("idle");
              setLook({ x: 0, y: 0 });
              setActiveSlide("home");
              setExpanded(true);
              break;
            case "expr-curious":
              setDemoExpression("curious");
              setLook({ x: 0.85, y: -0.22 });
              setActiveSlide("home");
              setExpanded(true);
              break;
            case "expr-eager":
              setDemoExpression("eager");
              setLook({ x: 0, y: -0.15 });
              setActiveSlide("home");
              setExpanded(true);
              break;
            case "expr-happy":
              setDemoExpression("happy");
              setLook({ x: 0, y: 0 });
              setActiveSlide("home");
              setExpanded(true);
              break;
            case "inline-volume":
              setExpanded(false);
              setVolPopoverOpen(true);
              break;
            case "music":
              setActiveSlide("music");
              setExpanded(true);
              break;
            case "lockin":
            case "lockin-summary":
              setActiveSlide("focus");
              setExpanded(true);
              break;
            case "study":
              setActiveSlide("study");
              setExpanded(true);
              break;
            case "tray-ready":
              setStagedFiles(DEMO_TRAY_FILES);
              setTrayStage("ready");
              setActiveSlide("tray");
              setExpanded(true);
              break;
            case "positions":
              setEditingPosition(true);
              setExpanded(true);
              break;
            default:
              break;
          }
        }
      } else {
        await Promise.allSettled([
          ipc.getTodayAgenda().then(setAgenda),
          ipc.getActivityState().then((st) => {
            setActivity(st);
            if (st.mode !== "idle") {
              setDisplayedActivity(st);
              setPillActiveVisible(true);
            }
            if (st.media) setMedia(st.media);
          }),
          ipc.getMediaState().then(setMedia),
          ipc.getAudioState().then(setAudio),
          ipc.loadTrayFiles().then(setKeptFiles),
          ipc.detectFileToolsCapabilities().then((caps) => {
            setFfmpegAvailable(Boolean(caps?.ffmpegAvailable));
          }),
          ipc.getWindowOffsets().then(setOffsets),
          ipc.getDisplayInfo().then(setDisplayInfo),
          ipc.getPreferences().then((p) => {
            const wsTool = p.workspaceTool ?? (p.showAntigravityTab ? "antigravity" : "hidden");
            const preset =
              p.glassPreset === "smoked" || p.glassPreset === "frosted"
                ? p.glassPreset
                : "clear";
            setPreferences({
              preferredBrowser: p.preferredBrowser ?? "default",
              showAntigravityTab: wsTool !== "hidden",
              aiProvider: p.aiProvider ?? "gemini",
              customAiName: p.customAiName ?? "",
              customAiUrl: p.customAiUrl ?? "",
              workspaceTool: wsTool,
              customToolName: p.customToolName ?? "",
              customToolTarget: p.customToolTarget ?? "",
              glassPreset: preset,
              blurStrength:
                typeof p.blurStrength === "number"
                  ? p.blurStrength
                  : DEFAULT_VISUAL_PREFS.blurStrength,
              glassOpacity:
                typeof p.glassOpacity === "number"
                  ? p.glassOpacity
                  : DEFAULT_VISUAL_PREFS.glassOpacity,
              cursorSheenEnabled:
                typeof p.cursorSheenEnabled === "boolean"
                  ? p.cursorSheenEnabled
                  : DEFAULT_VISUAL_PREFS.cursorSheenEnabled,
              adaptiveAlbumGlow:
                typeof p.adaptiveAlbumGlow === "boolean"
                  ? p.adaptiveAlbumGlow
                  : DEFAULT_VISUAL_PREFS.adaptiveAlbumGlow,
              idleSleepEnabled:
                typeof p.idleSleepEnabled === "boolean"
                  ? p.idleSleepEnabled
                  : DEFAULT_VISUAL_PREFS.idleSleepEnabled,
              collapsedWidget:
                p.collapsedWidget === "weather" ||
                p.collapsedWidget === "next_event" ||
                p.collapsedWidget === "battery" ||
                p.collapsedWidget === "clock"
                  ? p.collapsedWidget
                  : "none",
              fullscreenAutoHide:
                typeof p.fullscreenAutoHide === "boolean"
                  ? p.fullscreenAutoHide
                  : true,
              autoCheckUpdates:
                typeof p.autoCheckUpdates === "boolean"
                  ? p.autoCheckUpdates
                  : true,
              hotkeys: p.hotkeys ?? DEFAULT_HOTKEYS_CONFIG,
            });
          }),
          ipc.getHotkeysStatus().then(setHotkeysStatus),
          ipc.getUpdaterStatus().then(setUpdaterStatus).catch(() => {}),
          ipc.getPowerStatus().then(setPowerStatus),
          ipc.getTheme().then((t) => {
            const next: IslandTheme = t === "obsidian" ? "obsidian" : "glass";
            themeRef.current = next;
            setTheme(next);
          }),
        ]);
        if (startOnboarding) {
          onboardingActiveRef.current = true;
          setOnboardingActive(true);
        }
      }
      requestAnimationFrame(() => {
        void ipc.markReady().then(() => {
          requestAnimationFrame(() => {
            refreshPillBackdrop(true);
            refreshBackdrop(true);
          });
        });
      });
    };

    void hydrate();

    const onResize = () => {
      refreshPillBackdrop(true);
      if (expandedRef.current) refreshBackdrop(true);
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [refreshBackdrop, refreshPillBackdrop, applyDemoData]);

  // Gentle 5-minute Google Calendar polling when connected.
  useEffect(() => {
    if (!isTauriEnv() || !agenda.connected || demoMode) return;
    const id = window.setInterval(() => {
      void ipc
        .fetchCalendarWeek(weekStartRef.current)
        .then(setAgenda)
        .catch(() => {});
    }, CALENDAR_POLL_MS);
    return () => window.clearInterval(id);
  }, [agenda.connected, demoMode]);

  const expand = useCallback(() => {
    suppressBlurUntilRef.current = Date.now() + 260;
    window.clearTimeout(lowMemTimerRef.current);
    window.clearTimeout(backdropClearTimerRef.current);
    if (isTauriEnv()) {
      void ipc.setMemoryUsageLow(false);
      void ipc
        .refreshAudioBluetooth()
        .then(setAudio)
        .catch(() => {});
    }
    refreshBackdrop(true);
    setEditingPosition(false);
    setMenuOpen(false);
    setExpanded(true);
    if (isTauriEnv()) {
      void ipc.setPillMode(
        activeSlideRef.current === "calendar" ? "expanded_calendar" : "expanded",
      );
    }
  }, [refreshBackdrop]);

  // Wall-clock countdown bar for active local QR phone transfer server (zero timer drift)
  useEffect(() => {
    window.clearInterval(phoneCountdownRef.current);
    phoneCountdownRef.current = undefined;
    const isActive =
      phoneStatus === "ready" ||
      phoneStatus === "connected" ||
      (phoneSession?.kind === "receive" && phoneStatus === "completed");
    if (
      !expanded ||
      activeSlide !== "tray" ||
      trayStage !== "phone_qr" ||
      !phoneSession ||
      !isActive
    ) {
      return;
    }
    if (phoneDeadlineMsRef.current <= Date.now()) {
      phoneDeadlineMsRef.current = Date.now() + phoneSession.expiresInSecs * 1000;
    }
    const tick = () => {
      const rem = Math.max(
        0,
        Math.ceil((phoneDeadlineMsRef.current - Date.now()) / 1000),
      );
      setPhoneRemainingSecs(rem);
      if (rem <= 0) {
        window.clearInterval(phoneCountdownRef.current);
        phoneCountdownRef.current = undefined;
      }
    };
    tick();
    phoneCountdownRef.current = window.setInterval(tick, 500);
    return () => {
      window.clearInterval(phoneCountdownRef.current);
      phoneCountdownRef.current = undefined;
    };
  }, [expanded, activeSlide, trayStage, phoneSession, phoneStatus]);

  const stopTrayTimers = useCallback(() => {
    window.clearTimeout(trayStageTimerRef.current);
    trayStageTimerRef.current = undefined;
    window.clearTimeout(sentAutoCollapseTimerRef.current);
    sentAutoCollapseTimerRef.current = undefined;
    if (trayRafRef.current !== undefined) {
      cancelAnimationFrame(trayRafRef.current);
      trayRafRef.current = undefined;
    }
  }, []);

  const stopPhoneTransferQuiet = useCallback(() => {
    phoneReqIdRef.current += 1;
    phoneReceiveInFlightRef.current = false;
    phoneDeadlineMsRef.current = 0;
    window.clearInterval(phoneCountdownRef.current);
    phoneCountdownRef.current = undefined;
    if (isTauriEnv() && phoneSessionRef.current && !phoneSessionRef.current.demo) {
      void ipc.stopPhoneTransfer().catch(() => {});
    }
    setPhoneSession(null);
    setPhoneStatus("ready");
    setPhoneStatusMessage("");
    setPhoneReceivedFilesCount(0);
    setPhoneReceivedPaths([]);
    setPhoneLastReceivedKind(null);
    setPhoneReceivedText(null);
  }, []);

  const activatePhoneSession = useCallback(
    (session: PhoneTransferSession) => {
      stopTrayTimers();
      setTrayError(null);
      phoneDeadlineMsRef.current = Date.now() + session.expiresInSecs * 1000;
      setPhoneSession(session);
      setPhoneMode(session.kind === "receive" ? "receive" : "send");
      setPhoneStatus("ready");
      setPhoneStatusMessage("");
      setPhoneRemainingSecs(session.expiresInSecs);
      setPhoneReceivedFilesCount(0);
      setPhoneReceivedPaths([]);
      setPhoneLastReceivedKind(null);
      setPhoneReceivedText(null);
      setActiveSlide("tray");
      setTrayStage("phone_qr");
      setExpanded(true);
      triggerBounce();
    },
    [stopTrayTimers, triggerBounce],
  );

  const handleReceiveFromPhone = useCallback(() => {
    if (!isTauriEnv() || phoneReceiveInFlightRef.current) return;
    stopTrayTimers();
    const reqId = ++phoneReqIdRef.current;
    phoneReceiveInFlightRef.current = true;
    suppressBlurUntilRef.current = Date.now() + 800;
    setPhoneMode("receive");
    void ipc
      .startPhoneReceive()
      .then((session) => {
        if (phoneReqIdRef.current !== reqId) {
          if (!session.demo) void ipc.stopPhoneTransfer().catch(() => {});
          return;
        }
        phoneReceiveInFlightRef.current = false;
        activatePhoneSession(session);
      })
      .catch((err) => {
        if (phoneReqIdRef.current !== reqId) return;
        phoneReceiveInFlightRef.current = false;
        setTrayError({
          kind: "phone_transfer",
          headline: "Couldn't start receive server",
          detail: typeof err === "string" ? err : "Check your Wi-Fi connection.",
        });
        setTrayStage("error");
      });
  }, [activatePhoneSession, stopTrayTimers]);

  const handleSwitchPhoneMode = useCallback(
    (mode: "send" | "receive") => {
      if (
        mode === phoneModeRef.current &&
        (mode === "send" || phoneSessionRef.current || phoneReceiveInFlightRef.current)
      ) {
        return;
      }
      if (mode === "receive") {
        handleReceiveFromPhone();
        return;
      }
      stopPhoneTransferQuiet();
      setPhoneMode("send");
      if (stagedFilesRef.current.length > 0 && isTauriEnv()) {
        const reqId = ++phoneReqIdRef.current;
        void ipc
          .startPhoneTransferFiles(stagedFilesRef.current.map((f) => f.path))
          .then((session) => {
            if (phoneReqIdRef.current !== reqId) {
              if (!session.demo) void ipc.stopPhoneTransfer().catch(() => {});
              return;
            }
            activatePhoneSession(session);
          })
          .catch((err) => {
            if (phoneReqIdRef.current !== reqId) return;
            setTrayError({
              kind: "phone_transfer",
              headline: "Couldn't start phone transfer",
              detail: typeof err === "string" ? err : "Check your Wi-Fi connection.",
            });
            setTrayStage("error");
          });
      }
    },
    [activatePhoneSession, handleReceiveFromPhone, stopPhoneTransferQuiet],
  );

  const handleOpenReceivedInTray = useCallback(() => {
    stopPhoneTransferQuiet();
    setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
  }, [stopPhoneTransferQuiet]);

  const handleOpenReceivedLink = useCallback((url: string) => {
    if (!isTauriEnv() || !url) return;
    void ipc.openExternalUrl(url).catch(() => {});
  }, []);

  const handleSaveFilesToDesktop = useCallback(
    (paths: string[]) => {
      if (!isTauriEnv() || paths.length === 0) return;
      void Promise.all(paths.map((p) => ipc.saveFileToDesktop(p)))
        .then(() => {
          setReceiveBanner(
            paths.length === 1 ? "Saved to Desktop ✓" : `Saved ${paths.length} files to Desktop ✓`,
          );
          triggerBounce();
        })
        .catch((err) => {
          setTrayError({
            kind: "convert_failed",
            headline: "Couldn't save to Desktop",
            detail: typeof err === "string" ? err : "Check folder permissions.",
          });
          setTrayStage("error");
        });
    },
    [triggerBounce],
  );

  const handleSendToPhone = useCallback(
    (overrideFiles?: TrayFileItem[]) => {
      const files = overrideFiles ?? stagedFilesRef.current;
      if (files.length === 0 || !isTauriEnv()) return;
      stopTrayTimers();
      const reqId = ++phoneReqIdRef.current;
      suppressBlurUntilRef.current = Date.now() + 800;
      void ipc
        .startPhoneTransferFiles(files.map((f) => f.path))
        .then((session) => {
          if (phoneReqIdRef.current !== reqId) {
            if (!session.demo) void ipc.stopPhoneTransfer().catch(() => {});
            return;
          }
          activatePhoneSession(session);
        })
        .catch((err) => {
          if (phoneReqIdRef.current !== reqId) return;
          setTrayError({
            kind: "phone_transfer",
            headline: "Couldn't start phone transfer",
            detail: typeof err === "string" ? err : "Check your Wi-Fi connection.",
          });
          setTrayStage("error");
        });
    },
    [activatePhoneSession, stopTrayTimers],
  );

  const handleTransferPickFile = useCallback(() => {
    if (!isTauriEnv()) return;
    stopTrayTimers();
    const reqId = ++phoneReqIdRef.current;
    suppressBlurUntilRef.current = Date.now() + 8000;
    void ipc
      .pickTransferFiles()
      .then((paths) => {
        if (phoneReqIdRef.current !== reqId || !paths || paths.length === 0) return;
        return ipc.startPhoneTransferFiles(paths).then((session) => {
          if (phoneReqIdRef.current !== reqId) {
            if (!session.demo) void ipc.stopPhoneTransfer().catch(() => {});
            return;
          }
          activatePhoneSession(session);
        });
      })
      .catch((err) => {
        if (phoneReqIdRef.current !== reqId) return;
        setTrayError({
          kind: "phone_transfer",
          headline: "Couldn't start phone transfer",
          detail: typeof err === "string" ? err : "Check your Wi-Fi connection.",
        });
        setTrayStage("error");
      });
  }, [activatePhoneSession, stopTrayTimers]);

  const handleSendClipboardToPhone = useCallback(() => {
    if (!isTauriEnv()) return;
    stopTrayTimers();
    const reqId = ++phoneReqIdRef.current;
    suppressBlurUntilRef.current = Date.now() + 800;
    void ipc
      .startPhoneTransferClipboard()
      .then((session) => {
        if (phoneReqIdRef.current !== reqId) {
          if (!session.demo) void ipc.stopPhoneTransfer().catch(() => {});
          return;
        }
        activatePhoneSession(session);
      })
      .catch((err) => {
        if (phoneReqIdRef.current !== reqId) return;
        setTrayError({
          kind: "phone_transfer",
          headline: "Nothing to send",
          detail:
            typeof err === "string"
              ? err
              : "Copy a link or text snippet first.",
        });
        setTrayStage("error");
      });
  }, [activatePhoneSession, stopTrayTimers]);

  const handleSnip = useCallback(() => {
    if (!isTauriEnv()) return;
    stopTrayTimers();
    stopPhoneTransferQuiet();
    setMenuOpen(false);
    setEditingPosition(false);
    // Keep pill from collapsing while native Win32 capture overlay owns focus.
    suppressBlurUntilRef.current = Date.now() + 60_000;

    void ipc
      .startScreenSnip()
      .then((res) => {
        suppressBlurUntilRef.current = Date.now() + 1200;
        if (res.cancelled) {
          return;
        }
        if (!res.ok || !res.path || !res.name) {
          setTrayError({
            kind: "snip_failed",
            headline: "Couldn't capture screen",
            detail: res.error ?? "Try dragging a region again.",
          });
          setActiveSlide("tray");
          setTrayStage("error");
          setExpanded(true);
          return;
        }

        const item: TrayFileItem = {
          id: `snip-${Date.now()}`,
          path: res.path,
          name: res.name,
          sizeBytes: res.sizeBytes,
          mimeType: "image/png",
          exists: true,
          addedAt: Math.floor(Date.now() / 1000),
        };
        setConvertBanner(null);
        setReceiveBanner(null);
        setSnipBanner(
          res.copiedToClipboard
            ? `Copied to clipboard · ${res.width} × ${res.height}`
            : `Saved · ${res.width} × ${res.height}`,
        );
        setTrayError(null);
        setStagedFiles([item]);
        setDragFileCount(1);
        setActiveSlide("tray");
        setTrayStage("gulping");
        setExpanded(true);
        triggerBounce();

        trayRunIdRef.current += 1;
        const runId = trayRunIdRef.current;
        trayStageTimerRef.current = window.setTimeout(() => {
          if (trayRunIdRef.current !== runId) return;
          setTrayStage("ready");
          triggerBounce();
          triggerReaction("happy");
        }, 420);
      })
      .catch((err) => {
        suppressBlurUntilRef.current = Date.now() + 800;
        setTrayError({
          kind: "snip_failed",
          headline: "Couldn't capture screen",
          detail: typeof err === "string" ? err : "Capture failed.",
        });
        setActiveSlide("tray");
        setTrayStage("error");
        setExpanded(true);
      });
  }, [stopTrayTimers, stopPhoneTransferQuiet, triggerBounce, triggerReaction]);

  const handleConvertFiles = useCallback(
    (files: TrayFileItem[], action: string, progressLabel: string) => {
      if (files.length === 0 || !isTauriEnv()) return;

      stopTrayTimers();
      trayRunIdRef.current += 1;
      const runId = trayRunIdRef.current;

      setTrayError(null);
      setSnipBanner(null);
      setReceiveBanner(null);
      setConvertBanner(null);
      setTrayProgressPopped(false);
      setTrayProgressPct(6);
      setTrayProgressLabel(progressLabel);
      trayBackendPctRef.current = 12;
      setTrayStage("processing");

      const convPromise = ipc
        .convertTrayFiles(
          files.map((f) => f.path),
          action,
        )
        .catch((err) => ({
          ok: false,
          outputFile: null,
          inputBytes: files.reduce((s, f) => s + f.sizeBytes, 0),
          outputBytes: 0,
          savedBytes: 0,
          savedPercent: 0,
          summary: "",
          error: typeof err === "string" ? err : "Conversion failed.",
        }));

      let resolved: Awaited<ReturnType<typeof ipc.convertTrayFiles>> | null = null;
      void convPromise.then((res) => {
        resolved = res;
        if (res.ok) trayBackendPctRef.current = 100;
      });

      const startAt = performance.now();
      let displayPct = 6;

      const tick = (now: number) => {
        if (trayRunIdRef.current !== runId) return;
        const elapsed = now - startAt;
        const target = resolved?.ok
          ? 100
          : Math.min(94, Math.max(displayPct, trayBackendPctRef.current));
        displayPct += (target - displayPct) * (resolved?.ok ? 0.25 : 0.14);
        if (Math.abs(target - displayPct) < 0.4) displayPct = target;
        setTrayProgressPct(Math.min(100, displayPct));

        if (resolved !== null) {
          if (!resolved.ok || !resolved.outputFile) {
            setTrayError({
              kind: "convert_failed",
              headline: "Couldn't convert file",
              detail: resolved.error ?? "Unsupported or corrupted input.",
            });
            setTrayStage("error");
            return;
          }

          if (displayPct >= 99.0 && elapsed >= 450) {
            const outFile = resolved.outputFile;
            const summary = resolved.summary;
            const inB = resolved.inputBytes;
            const outB = resolved.outputBytes;
            const pct = resolved.savedPercent;

            setTrayProgressPct(100);
            setTrayProgressPopped(true);
            setStagedFiles([outFile]);
            setConvertBanner({
              summary,
              inputBytes: inB,
              outputBytes: outB,
              savedPercent: pct,
              outputPath: outFile.path,
              savedToDesktop: false,
            });
            trayStageTimerRef.current = window.setTimeout(() => {
              if (trayRunIdRef.current !== runId) return;
              setTrayProgressPopped(false);
              setTrayStage("ready");
              triggerBounce();
              triggerReaction("happy");
            }, 440);
            return;
          }
        }

        trayRafRef.current = requestAnimationFrame(tick);
      };

      trayRafRef.current = requestAnimationFrame(tick);
    },
    [stopTrayTimers, triggerBounce, triggerReaction],
  );

  const handleSaveToDesktop = useCallback((path: string) => {
    if (!isTauriEnv()) return;
    void ipc
      .saveFileToDesktop(path)
      .then(() => {
        setConvertBanner((prev) =>
          prev && prev.outputPath === path ? { ...prev, savedToDesktop: true } : prev,
        );
        triggerBounce();
      })
      .catch((err) => {
        setTrayError({
          kind: "convert_failed",
          headline: "Couldn't save to Desktop",
          detail: typeof err === "string" ? err : "Check folder permissions.",
        });
        setTrayStage("error");
      });
  }, [triggerBounce]);

  const handleClosePhoneTransfer = useCallback(() => {
    stopPhoneTransferQuiet();
    setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
  }, [stopPhoneTransferQuiet]);

  const handleReminderDoneFromPeek = useCallback(
    (id: string) => {
      triggerBounce();
      triggerReaction("happy");
      setPeekHappyHold(true);
      window.clearTimeout(peekHappyTimerRef.current);
      peekHappyTimerRef.current = window.setTimeout(() => {
        setPeekHappyHold(false);
      }, 780);
      reminders.completeFromPeek(id);
    },
    [reminders, triggerBounce, triggerReaction],
  );

  const collapse = useCallback(() => {
    stopTrayTimers();
    window.clearTimeout(dragLeaveTimerRef.current);
    dragLeaveTimerRef.current = undefined;
    dragActiveRef.current = false;
    setDragActive(false);
    setVolPopoverOpen(false);
    setEditingPosition(false);
    setMenuOpen(false);
    setExpanded(false);
    setLook({ x: 0, y: 0 });
    if (trayStageRef.current === "sent" || trayStageRef.current === "hover") {
      setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
    }
    if (
      trayStageRef.current === "phone_qr" &&
      (phoneStatusRef.current === "expired" ||
        phoneStatusRef.current === "completed" ||
        phoneStatusRef.current === "closed" ||
        phoneStatusRef.current === "error")
    ) {
      stopPhoneTransferQuiet();
      setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
    }
    if (isTauriEnv()) {
      void ipc.setDragActive(false);
      void ipc.setPillMode(
        isReminderPeek || isUpdatePeek
          ? "reminder_pill"
          : isMediaInlinePill
            ? "media_pill"
            : pillActiveVisible || focus.lockedIn
              ? "active_pill"
              : effectiveCollapsedWidget === "next_event"
                ? "widget_event_pill"
                : showMicroWidget
                  ? "widget_pill"
                  : "idle",
      );
    }
  }, [
    isReminderPeek,
    isUpdatePeek,
    isMediaInlinePill,
    pillActiveVisible,
    focus.lockedIn,
    effectiveCollapsedWidget,
    showMicroWidget,
    stopTrayTimers,
    stopPhoneTransferQuiet,
  ]);

  const handleDroppedPaths = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) {
        setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
        return;
      }

      stopTrayTimers();
      stopPhoneTransferQuiet();
      trayRunIdRef.current += 1;
      const runId = trayRunIdRef.current;

      const label =
        paths.length === 1
          ? `Adding ${baseNameFromPath(paths[0])}`
          : `Adding ${paths.length} files`;

      setDragFileCount(paths.length);
      setTrayError(null);
      setConvertBanner(null);
      setSnipBanner(null);
      setReceiveBanner(null);
      setTrayProgressPopped(false);
      setTrayProgressPct(0);
      setTrayProgressLabel(label);
      trayBackendPctRef.current = 0;
      setTrayStage("gulping");
      setActiveSlide("tray");
      setExpanded(true);
      triggerBounce();

      const stagePromise = ipc.stageTrayFiles(paths).catch((err) => ({
        files: [] as TrayFileItem[],
        totalBytes: 0,
        overLimit: false,
        gmailConnected: agendaConnectedRef.current,
        gmailScopeGranted: false,
        hasSavedOAuthClient: false,
        error: typeof err === "string" ? err : "Couldn't read those files.",
      }));

      // Stage 2 -> Stage 3 after smooth 600ms swallow gulp beat.
      trayStageTimerRef.current = window.setTimeout(() => {
        if (trayRunIdRef.current !== runId) return;
        setTrayStage("processing");

        const startAt = performance.now();
        const MIN_MS = 1150;
        let resolved: Awaited<ReturnType<typeof ipc.stageTrayFiles>> | null = null;
        void stagePromise.then((res) => {
          resolved = res;
          trayBackendPctRef.current = 100;
        });

        const tick = (now: number) => {
          if (trayRunIdRef.current !== runId) return;
          const t = Math.min(1, (now - startAt) / MIN_MS);
          const eased = (1 - Math.pow(1 - t, 2.4)) * 100;
          const backendCap = resolved ? 100 : Math.max(12, trayBackendPctRef.current);
          const nextPct = Math.min(eased, backendCap);
          setTrayProgressPct(nextPct);

          if (t >= 1 && resolved !== null) {
            setTrayProgressPct(100);

            if (resolved.overLimit) {
              setStagedFiles(resolved.files);
              setTrayError({
                kind: "over_limit",
                headline: "Over Gmail's 25 MB limit",
                detail: `${formatBytes(resolved.totalBytes)} total · max 25 MB`,
              });
              setTrayStage("error");
              return;
            }

            if (resolved.error || resolved.files.length === 0) {
              setStagedFiles([]);
              setTrayError({
                kind: "read_error",
                headline: "Couldn't add file",
                detail: resolved.error ?? "No readable files found.",
              });
              setTrayStage("error");
              return;
            }

            // Stage 3 100% pop beat (~460ms): mini-orb grows to 38px with contented eyes & ✓ badge.
            setTrayProgressPopped(true);
            setStagedFiles(resolved.files);
            trayStageTimerRef.current = window.setTimeout(() => {
              if (trayRunIdRef.current !== runId) return;
              setTrayProgressPopped(false);
              setTrayStage("ready");
            }, 460);
            return;
          }

          trayRafRef.current = requestAnimationFrame(tick);
        };

        trayRafRef.current = requestAnimationFrame(tick);
      }, 600);
    },
    [stopTrayTimers, triggerBounce],
  );

  const handleMailInBrave = useCallback(
    (overrideFiles?: TrayFileItem[]) => {
      const files = overrideFiles ?? stagedFilesRef.current;
      if (files.length === 0 || !isTauriEnv()) return;

      stopTrayTimers();
      trayRunIdRef.current += 1;
      const runId = trayRunIdRef.current;

      lastMailTargetRef.current = files;
      setStagedFiles(files);
      setTrayError(null);
      setTrayProgressPopped(false);
      setTrayProgressPct(0);
      setTrayProgressLabel("Attaching to Gmail...");
      trayBackendPctRef.current = 4;
      setTrayStage("uploading");
      suppressBlurUntilRef.current = Date.now() + 800;

      const uploadPromise = ipc
        .createGmailDraftInBrave(files.map((f) => f.path))
        .catch((err) => ({
          ok: false,
          draftId: null,
          messageId: null,
          url: null,
          openedInBrave: false,
          errorCode: "upload_failed" as const,
          errorMessage: typeof err === "string" ? err : "Upload failed.",
          fileNames: files.map((f) => f.name),
        }));

      let resolved: Awaited<ReturnType<typeof ipc.createGmailDraftInBrave>> | null = null;
      void uploadPromise.then((res) => {
        resolved = res;
        if (res.ok) trayBackendPctRef.current = 100;
      });

      const startAt = performance.now();
      let displayPct = 0;

      const tick = (now: number) => {
        if (trayRunIdRef.current !== runId) return;
        const elapsed = now - startAt;
        const target = resolved?.ok
          ? 100
          : Math.min(95, Math.max(displayPct, trayBackendPctRef.current));
        displayPct += (target - displayPct) * (resolved?.ok ? 0.24 : 0.14);
        if (Math.abs(target - displayPct) < 0.4) displayPct = target;
        setTrayProgressPct(Math.min(100, displayPct));

        if (resolved !== null) {
          if (!resolved.ok) {
            const code = resolved.errorCode ?? "upload_failed";
            const headline =
              code === "over_limit"
                ? "Over Gmail's 25 MB limit"
                : code === "missing_scope"
                  ? "Gmail permission needed"
                  : code === "not_connected"
                    ? "Connect Google for Gmail"
                    : code === "file_missing"
                      ? "File not found"
                      : "Couldn't create draft";
            setTrayError({
              kind: code,
              headline,
              detail:
                resolved.errorMessage ??
                (code === "over_limit" ? "max 25 MB per Gmail draft" : undefined),
            });
            setTrayStage("error");
            return;
          }

          if (displayPct >= 99.2 && elapsed >= 550) {
            setTrayProgressPct(100);
            setTrayProgressPopped(true);
            setLastSentUrl(resolved.url);
            setLastSentBrave(resolved.openedInBrave);
            setLastSentBrowserLabel(resolved.browserLabel || undefined);
            setLastSentNames(
              resolved.fileNames.length > 0
                ? resolved.fileNames
                : files.map((f) => f.name),
            );
            // Clear staged only if the user mailed staged files (not directly from kept shelf).
            if (files === stagedFilesRef.current) {
              setStagedFiles([]);
              setReceiveBanner(null);
            }
            trayStageTimerRef.current = window.setTimeout(() => {
              if (trayRunIdRef.current !== runId) return;
              setTrayProgressPopped(false);
              setTrayStage("sent");
              triggerBounce();
              triggerReaction("happy");
              window.clearTimeout(sentAutoCollapseTimerRef.current);
              sentAutoCollapseTimerRef.current = window.setTimeout(() => {
                if (trayStageRef.current === "sent") {
                  collapse();
                }
              }, 6000);
            }, 420);
            return;
          }
        }

        trayRafRef.current = requestAnimationFrame(tick);
      };

      trayRafRef.current = requestAnimationFrame(tick);
    },
    [collapse, stopTrayTimers, triggerBounce, triggerReaction],
  );

  const handleKeepStaged = useCallback(() => {
    const items = stagedFilesRef.current;
    if (items.length === 0) {
      setTrayStage("empty");
      return;
    }
    setTrayError(null);
    setConvertBanner(null);
    setSnipBanner(null);
    setReceiveBanner(null);
    setStagedFiles([]);
    setTrayStage("empty");
    triggerBounce();
    if (isTauriEnv() && !demoMode) {
      void ipc.saveKeptTrayFiles(items).then(setKeptFiles);
    } else {
      setKeptFiles((prev) => [...items, ...prev]);
    }
  }, [triggerBounce, demoMode]);

  const handleDismissStaged = useCallback(() => {
    stopTrayTimers();
    stopPhoneTransferQuiet();
    trayRunIdRef.current += 1;
    setTrayError(null);
    setConvertBanner(null);
    setSnipBanner(null);
    setReceiveBanner(null);
    setTrayProgressPopped(false);
    setStagedFiles([]);
    setTrayStage("empty");
  }, [stopTrayTimers, stopPhoneTransferQuiet]);

  const handleOpenDraftAgain = useCallback(() => {
    window.clearTimeout(sentAutoCollapseTimerRef.current);
    sentAutoCollapseTimerRef.current = undefined;
    if (lastSentUrl && isTauriEnv()) {
      void ipc.openGmailDraftInBrave(lastSentUrl);
    }
  }, [lastSentUrl]);

  const handleTrayDone = useCallback(() => {
    window.clearTimeout(sentAutoCollapseTimerRef.current);
    sentAutoCollapseTimerRef.current = undefined;
    setTrayStage("empty");
    collapse();
  }, [collapse]);

  const handleReconnectGoogleForGmail = useCallback(() => {
    if (!isTauriEnv()) return;
    suppressBlurUntilRef.current = Date.now() + 2500;
    void ipc
      .reconnectGoogleForGmail()
      .then(setAgenda)
      .catch(() => {
        setActiveSlide("calendar");
      });
  }, []);

  const handleOpenKeptFile = useCallback((path: string) => {
    if (isTauriEnv()) void ipc.openTrayFile(path);
  }, []);

  const handleRevealKeptFile = useCallback((path: string) => {
    if (isTauriEnv()) void ipc.revealTrayFile(path);
  }, []);

  const handleRemoveKeptFile = useCallback((id: string) => {
    if (isTauriEnv() && !demoMode) {
      void ipc.removeTrayFile(id).then(setKeptFiles);
    } else {
      setKeptFiles((prev) => prev.filter((f) => f.id !== id));
    }
  }, [demoMode]);

  const handleClearKeptFiles = useCallback(() => {
    if (isTauriEnv() && !demoMode) {
      void ipc.clearTrayFiles().then(setKeptFiles);
    } else {
      setKeptFiles([]);
    }
  }, [demoMode]);

  const expandRef = useRef(expand);
  expandRef.current = expand;
  const collapseRef = useRef(collapse);
  collapseRef.current = collapse;
  const handleSnipRef = useRef(handleSnip);
  handleSnipRef.current = handleSnip;
  const handleSendClipboardRef = useRef(handleSendClipboardToPhone);
  handleSendClipboardRef.current = handleSendClipboardToPhone;
  const focusLockedInRef = useRef(focus.lockedIn);
  focusLockedInRef.current = focus.lockedIn;
  const focusStartRef = useRef(focus.startLockIn);
  focusStartRef.current = focus.startLockIn;
  const focusTogglePauseRef = useRef(focus.togglePause);
  focusTogglePauseRef.current = focus.togglePause;

  // Bind Tauri native events once (cancelled flag guards async StrictMode/unmount races).
  useEffect(() => {
    if (!isTauriEnv()) return;
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const track = (u: () => void): boolean => {
      if (cancelled) {
        u();
        return true;
      }
      unlisteners.push(u);
      return false;
    };

    const bind = async () => {
      if (
        track(
          await getCurrentWebview().onDragDropEvent((event) => {
            if (onboardingActiveRef.current) return;
            const payload = event.payload;
            if (payload.type === "enter") {
              window.clearTimeout(dragLeaveTimerRef.current);
              dragLeaveTimerRef.current = undefined;
              window.clearTimeout(sentAutoCollapseTimerRef.current);
              sentAutoCollapseTimerRef.current = undefined;
              if (!dragActiveRef.current) {
                expandedBeforeDragRef.current = expandedRef.current;
                slideBeforeDragRef.current = activeSlideRef.current;
                trayStageBeforeDragRef.current = trayStageRef.current;
              }
              dragActiveRef.current = true;
              setDragActive(true);
              void ipc.setDragActive(true);
              void ipc.setMemoryUsageLow(false);
              refreshBackdrop(true);
              setEditingPosition(false);
              setMenuOpen(false);
              setDragFileCount(Math.max(1, payload.paths.length));
              setTrayError(null);
              setActiveSlide("tray");
              setTrayStage("hover");
              setExpanded(true);
            } else if (payload.type === "over") {
              const dpr = window.devicePixelRatio || 1;
              const lx = payload.position.x / dpr;
              const ly = payload.position.y / dpr;
              const p = normalizePositionPreset(offsetsRef.current.positionPreset);
              const hA =
                p === "bottom-right" || p === "top-right" || p === "right-side"
                  ? "right"
                  : p === "top-middle"
                    ? "center"
                    : "left";
              const vA =
                p === "top-left" || p === "top-middle" || p === "top-right"
                  ? "top"
                  : p === "left-side" || p === "right-side"
                    ? "middle"
                    : "bottom";
              const cardCx =
                hA === "right"
                  ? window.innerWidth - ISLAND_GEOMETRY.padLeft - ISLAND_GEOMETRY.panelWidth / 2
                  : hA === "center"
                    ? window.innerWidth / 2
                    : ISLAND_GEOMETRY.padLeft + ISLAND_GEOMETRY.panelWidth / 2;
              const cardCy =
                vA === "top"
                  ? ISLAND_GEOMETRY.padBottom + ISLAND_GEOMETRY.panelHeight / 2
                  : vA === "middle"
                    ? window.innerHeight / 2
                    : window.innerHeight - ISLAND_GEOMETRY.padBottom - ISLAND_GEOMETRY.panelHeight / 2;
              const dx = lx - cardCx;
              const dy = ly - cardCy;
              const dist = Math.hypot(dx, dy);
              const prox = Math.max(0, Math.min(1, 1 - dist / 260));
              setDragProximity(prox);
              setLook({
                x: Math.max(-1, Math.min(1, dx / 220)),
                y: Math.max(-1, Math.min(1, dy / 130)),
              });
            } else if (payload.type === "drop") {
              window.clearTimeout(dragLeaveTimerRef.current);
              dragLeaveTimerRef.current = undefined;
              dragActiveRef.current = false;
              setDragActive(false);
              setDragProximity(0);
              void ipc.setDragActive(false);
              void ipc.setPillMode("expanded");
              handleDroppedPaths(payload.paths);
            } else if (payload.type === "leave") {
              window.clearTimeout(dragLeaveTimerRef.current);
              dragLeaveTimerRef.current = window.setTimeout(() => {
                if (!dragActiveRef.current) return;
                dragActiveRef.current = false;
                setDragActive(false);
                setDragProximity(0);
                void ipc.setDragActive(false);
                const prevStage = trayStageBeforeDragRef.current;
                const restoreStage =
                  prevStage === "uploading" ||
                  prevStage === "processing" ||
                  prevStage === "phone_qr"
                    ? prevStage
                    : stagedFilesRef.current.length > 0
                      ? "ready"
                      : "empty";
                if (!expandedBeforeDragRef.current) {
                  setTrayStage(restoreStage);
                  collapseRef.current();
                } else {
                  setActiveSlide(slideBeforeDragRef.current);
                  setTrayStage(restoreStage);
                }
              }, 100);
            }
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<TrayProgressPayload>("tray_progress", (event) => {
            const { phase, percent } = event.payload;
            const stage = trayStageRef.current;
            if (
              (phase === "stage" && stage === "processing") ||
              (phase === "upload" && stage === "uploading")
            ) {
              trayBackendPctRef.current = Math.max(trayBackendPctRef.current, percent);
            }
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<PhoneTransferStatusPayload>("phone_transfer_status", (event) => {
            const payload = event.payload;
            const active = phoneSessionRef.current;
            if (!active || payload.sessionId !== active.sessionId) return;
            setPhoneStatus(payload.state);
            setPhoneStatusMessage(payload.message);
            if (
              active.kind === "receive" &&
              (payload.state === "connected" || payload.state === "completed")
            ) {
              phoneDeadlineMsRef.current = Date.now() + active.expiresInSecs * 1000;
              setPhoneRemainingSecs(active.expiresInSecs);
            }
            if (payload.state === "completed") {
              triggerBounce();
              triggerReaction("happy");
            } else if (payload.state === "expired") {
              phoneDeadlineMsRef.current = 0;
              setPhoneRemainingSecs(0);
            }
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<PhoneTransferReceivedPayload>("phone_transfer_received", (event) => {
            const payload = event.payload;
            const active = phoneSessionRef.current;
            if (!active || payload.sessionId !== active.sessionId) return;

            phoneDeadlineMsRef.current = Date.now() + active.expiresInSecs * 1000;
            setPhoneRemainingSecs(active.expiresInSecs);
            if (payload.kind === "files" && payload.files.length > 0) {
              const addedAt = Math.floor(Date.now() / 1000);
              const incoming: TrayFileItem[] = payload.files.map((f, idx) => ({
                id: `recv-${Date.now()}-${idx}`,
                path: f.path,
                name: f.name,
                sizeBytes: f.sizeBytes,
                mimeType: f.mimeType,
                exists: true,
                addedAt,
              }));
              const prevStaged = stagedFilesRef.current;
              const seen = new Set(prevStaged.map((p) => p.path));
              const newlyAdded = incoming.filter((item) => !seen.has(item.path));
              const merged = [...prevStaged, ...newlyAdded];

              setConvertBanner(null);
              setSnipBanner(null);
              setStagedFiles(merged);
              if (newlyAdded.length > 0) {
                setPhoneReceivedPaths((prev) => [
                  ...new Set([...prev, ...newlyAdded.map((n) => n.path)]),
                ]);
                setPhoneReceivedFilesCount((prev) => prev + newlyAdded.length);
              }
              const totalRecv = merged.length;
              setReceiveBanner(
                totalRecv === 1
                  ? "Received 1 file from phone"
                  : `Received ${totalRecv} files from phone`,
              );
              setPhoneLastReceivedKind("files");
              triggerBounce();
              triggerReaction("happy");
            } else if (payload.kind === "text" && payload.text) {
              setPhoneReceivedText({ text: payload.text, isUrl: payload.isUrl });
              setPhoneLastReceivedKind("text");
              triggerBounce();
              triggerReaction("happy");
            }
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<ActivityState>("activity_state", (event) => {
            const next = event.payload;
            setActivity(next);
            if (next.media) setMedia(next.media);
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen("antigravity_signal", () => {
            if (expandedRef.current && activeSlideRef.current === "antigravity") {
              void refreshAntigravity(false);
            }
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<MediaTrack>("media_state", (event) => {
            setMedia(event.payload.hasSession ? event.payload : EMPTY_MEDIA);
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<AudioSnapshot>("audio_state", (event) => {
            setAudio(event.payload);
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen<AudioLevelPayload>("audio_level", (event) => {
            const alpha = 0.24;
            setAudioPeak((prev) => prev * (1 - alpha) + event.payload.peak * alpha);
            setAudioLevels((prev) => [
              prev[0] * (1 - alpha) + event.payload.levels[0] * alpha,
              prev[1] * (1 - alpha) + event.payload.levels[1] * alpha,
              prev[2] * (1 - alpha) + event.payload.levels[2] * alpha,
              prev[3] * (1 - alpha) + event.payload.levels[3] * alpha,
              prev[4] * (1 - alpha) + event.payload.levels[4] * alpha,
            ]);
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen("island-blur", () => {
            if (onboardingActiveRef.current) return;
            if (!expandedRef.current) return;
            if (dragActiveRef.current) return;
            if (Date.now() < suppressBlurUntilRef.current) return;
            // Keep the pill open while pasting OAuth Client ID / Secret on the Calendar setup screen.
            if (activeSlideRef.current === "calendar" && !agendaConnectedRef.current) {
              return;
            }
            // Keep Tray open during drag hover, swallow, upload, active QR transfer, or Brave confirmation beat.
            if (
              activeSlideRef.current === "tray" &&
              (trayStageRef.current === "hover" ||
                trayStageRef.current === "gulping" ||
                trayStageRef.current === "processing" ||
                trayStageRef.current === "uploading" ||
                trayStageRef.current === "sent" ||
                (trayStageRef.current === "phone_qr" &&
                  (phoneStatusRef.current === "ready" ||
                    phoneStatusRef.current === "connected" ||
                    (phoneModeRef.current === "receive" &&
                      phoneStatusRef.current === "completed"))))
            ) {
              return;
            }
            collapseRef.current();
          }),
        )
      ) {
        return;
      }
      if (
        track(
          await listen("island-force-collapse", () => {
            collapseRef.current();
          }),
        )
      ) {
        return;
      }
      unlisteners.push(
        await listen<boolean>("island-fullscreen-changed", (event) => {
          const isFs = Boolean(event.payload);
          fullscreenHiddenRef.current = isFs;
          setFullscreenHidden(isFs);
          if (!isFs) {
            setWidgetNowMs(Date.now());
          }
        }),
      );
      unlisteners.push(
        await listen<HotkeysStatus>("hotkeys-status-changed", (event) => {
          setHotkeysStatus(event.payload);
        }),
      );
      unlisteners.push(
        await listen<UpdaterStatus>("updater-status", (event) => {
          setUpdaterStatus(event.payload);
        }),
      );
      unlisteners.push(
        await listen<UpdaterProgressPayload>("updater-progress", (event) => {
          const prog = event.payload;
          setUpdaterStatus((prev) =>
            prev
              ? {
                  ...prev,
                  state:
                    prog.phase === "launching"
                      ? "installing"
                      : prog.phase === "verifying"
                        ? "verifying"
                        : "downloading",
                  progressPercent: prog.percent,
                  statusMessage: prog.message,
                }
              : prev,
          );
        }),
      );
      unlisteners.push(
        await listen<HotkeyActionId>("hotkey-action", (event) => {
          const action = event.payload;
          if (action === "toggle_pill") {
            if (expandedRef.current) {
              collapseRef.current();
            } else {
              expandRef.current();
            }
          } else if (action === "snip_tray") {
            handleSnipRef.current();
          } else if (action === "send_phone") {
            handleSendClipboardRef.current();
          } else if (action === "toggle_lockin") {
            if (!focusLockedInRef.current) {
              focusStartRef.current();
            } else {
              focusTogglePauseRef.current();
            }
            triggerBounce();
            triggerReaction("happy");
          }
        }),
      );
      unlisteners.push(
        await listen<WindowOffsets>("open-position-editor", (event) => {
          suppressBlurUntilRef.current = Date.now() + 420;
          refreshBackdrop(true);
          setOffsets(event.payload);
          setMenuOpen(false);
          setEditingPosition(true);
          setExpanded(true);
        }),
      );
      unlisteners.push(
        await listen<string>("island-theme-changed", (event) => {
          const next: IslandTheme =
            event.payload === "obsidian" ? "obsidian" : "glass";
          themeRef.current = next;
          setTheme(next);
          if (next === "glass") {
            refreshPillBackdrop(true);
            if (expandedRef.current) refreshBackdrop(true);
          }
        }),
      );
      unlisteners.push(
        await listen("island-refresh-backdrop", () => {
          if (onboardingActiveRef.current) {
            refreshBackdrop(true);
            return;
          }
          refreshPillBackdrop(true);
          if (expandedRef.current) refreshBackdrop(true);
        }),
      );
      unlisteners.push(
        await listen<PowerStatus>("power-status-changed", (event) => {
          const ps = event.payload;
          setPowerStatus(ps);
          if (ps.justPluggedIn) {
            setSleepPhase("awake");
            setWakeKey((k) => k + 1);
            setPluggedInPulse(true);
            triggerBounce();
            window.clearTimeout(pluggedInTimerRef.current);
            pluggedInTimerRef.current = window.setTimeout(() => {
              setPluggedInPulse(false);
            }, 2200);
          }
        }),
      );
      unlisteners.push(
        await listen<boolean>("system-idle-changed", (event) => {
          const isIdle = event.payload;
          window.clearTimeout(drowsyTimerRef.current);
          if (isIdle && idleSleepEnabledRef.current) {
            setSleepPhase("drowsy");
            drowsyTimerRef.current = window.setTimeout(() => {
              if (idleSleepEnabledRef.current) {
                setSleepPhase("asleep");
              }
            }, 1800);
          } else if (!isIdle && sleepPhaseRef.current !== "awake") {
            setSleepPhase("awake");
            setWakeKey((k) => k + 1);
          }
        }),
      );
      unlisteners.push(
        await listen("calendar-updated", () => {
          void ipc.getTodayAgenda().then((next) => {
            setAgenda(next);
            if (
              next.connected &&
              next.gmailScopeGranted &&
              trayStageRef.current === "error" &&
              (trayErrorRef.current?.kind === "missing_scope" ||
                trayErrorRef.current?.kind === "not_connected")
            ) {
              setTrayError(null);
              setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
            }
          });
        }),
      );
    };

    void bind();
    return () => {
      cancelled = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [handleDroppedPaths, refreshBackdrop, refreshPillBackdrop, refreshAntigravity]);

  // Escape collapses the panel smoothly (or closes menu / position editor / phone transfer first).
  useEffect(() => {
    if (!expanded) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (menuOpen) {
          setMenuOpen(false);
        } else if (editingPosition) {
          setEditingPosition(false);
        } else {
          if (trayStageRef.current === "phone_qr") {
            stopPhoneTransferQuiet();
            setTrayStage(stagedFilesRef.current.length > 0 ? "ready" : "empty");
          }
          collapse();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [expanded, menuOpen, editingPosition, collapse, stopPhoneTransferQuiet]);

  // Wake immediately when idle sleep is toggled off.
  useEffect(() => {
    if (!preferences.idleSleepEnabled && sleepPhase !== "awake") {
      window.clearTimeout(drowsyTimerRef.current);
      setSleepPhase("awake");
    }
  }, [preferences.idleSleepEnabled, sleepPhase]);

  // Pure in-memory 8x8 offscreen canvas album-art accent extraction (zero disk I/O, zero APIs).
  useEffect(() => {
    if (
      !preferences.adaptiveAlbumGlow ||
      !media.thumbnailBase64 ||
      (!media.isPlaying && !activity.isPlaying)
    ) {
      setAlbumAccent(null);
      return;
    }
    let cancelled = false;
    void extractAlbumAccent(media.thumbnailBase64).then((accent) => {
      if (!cancelled) setAlbumAccent(accent);
    });
    return () => {
      cancelled = true;
    };
  }, [
    preferences.adaptiveAlbumGlow,
    media.thumbnailBase64,
    media.isPlaying,
    activity.isPlaying,
  ]);

  // Pointer tracking for eyes + zero-re-render CSS var update for cursor-tracking rim sheen.
  const handleContainerPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const el = containerRef.current;
    if (!el) return;
    if (sleepPhaseRef.current !== "awake") {
      window.clearTimeout(drowsyTimerRef.current);
      setSleepPhase("awake");
      setWakeKey((k) => k + 1);
    }
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    setLook({
      x: Math.max(-1, Math.min(1, (e.clientX - cx) / (rect.width * 0.45))),
      y: Math.max(-1, Math.min(1, (e.clientY - cy) / (rect.height * 0.55))),
    });
    if (preferences.cursorSheenEnabled && sheenRef.current) {
      sheenRef.current.style.setProperty("--sheen-x", `${e.clientX - rect.left}px`);
      sheenRef.current.style.setProperty("--sheen-y", `${e.clientY - rect.top}px`);
    }
  };

  const handleContainerPointerLeave = () => {
    setPillHovered(false);
    setPanelHovered(false);
    setLook({ x: 0, y: 0 });
  };

  const toggleTheme = useCallback(() => {
    const next: IslandTheme = theme === "glass" ? "obsidian" : "glass";
    themeRef.current = next;
    setTheme(next);
    if (next === "glass") {
      refreshPillBackdrop(true);
      if (expandedRef.current) refreshBackdrop(true);
    }
    if (isTauriEnv()) void ipc.setTheme(next);
  }, [theme, refreshBackdrop, refreshPillBackdrop]);

  const toolTabHidden = preferences.workspaceTool === "hidden";
  const dynamicToolLabel = getWorkspaceToolLabel(preferences);
  const DynamicToolIcon = getWorkspaceToolIcon(preferences.workspaceTool);
  const aiOpenLabel = getAiOpenLabel(preferences);

  const visibleNavItems = NAV_ITEMS.filter(
    (n) => !(n.id === "antigravity" && toolTabHidden),
  ).map((n) =>
    n.id === "antigravity"
      ? { ...n, label: dynamicToolLabel, icon: DynamicToolIcon }
      : n,
  );
  const visibleSlideOrder = toolTabHidden
    ? SLIDE_ORDER.filter((id) => id !== "antigravity")
    : SLIDE_ORDER;

  const goToSlide = useCallback(
    (target: SlideId) => {
      setEditingPosition(false);
      setMenuOpen(false);
      triggerBounce();
      const navItem = visibleNavItems.find((n) => n.id === target);
      if (navItem) {
        triggerReaction("glance", navItem.glanceX, -0.1);
      }
      const fromIdx = visibleSlideOrder.indexOf(activeSlide);
      const toIdx = visibleSlideOrder.indexOf(target);
      if (fromIdx === toIdx) return;
      setSlideDirection(toIdx > fromIdx ? 1 : -1);
      setActiveSlide(target);
    },
    [activeSlide, triggerReaction, triggerBounce, visibleNavItems, visibleSlideOrder],
  );

  const stepSlide = useCallback(
    (delta: 1 | -1) => {
      const idx = visibleSlideOrder.indexOf(activeSlide);
      const nextIdx = Math.max(0, Math.min(visibleSlideOrder.length - 1, idx + delta));
      if (nextIdx !== idx) {
        const target = visibleSlideOrder[nextIdx];
        setSlideDirection(delta);
        setActiveSlide(target);
      }
    },
    [activeSlide, visibleSlideOrder],
  );

  const handleWheel = (e: WheelEvent<HTMLDivElement>) => {
    if (!expanded || editingPosition || menuOpen) return;
    const now = Date.now();
    if (now < wheelLockRef.current) return;

    const absX = Math.abs(e.deltaX);
    const absY = Math.abs(e.deltaY);

    if (absY > absX) {
      const target = e.target as HTMLElement | null;
      const scroller = target?.closest('[data-scrollable="true"]') as HTMLElement | null;
      if (scroller && scroller.scrollHeight > scroller.clientHeight + 2) {
        return;
      }
    }

    const dominant = absX >= absY ? e.deltaX : e.deltaY;
    if (Math.abs(dominant) < 16) return;

    wheelLockRef.current = now + 260;
    stepSlide(dominant > 0 ? 1 : -1);
  };

  const handleSlidePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (editingPosition || menuOpen) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest('[data-no-swipe="true"], button, input, a')) return;
    swipeStartRef.current = { x: e.clientX, y: e.clientY };
  };

  const handleSlidePointerUp = (e: PointerEvent<HTMLDivElement>) => {
    const start = swipeStartRef.current;
    swipeStartRef.current = null;
    if (!start) return;
    const dx = e.clientX - start.x;
    const dy = e.clientY - start.y;
    if (Math.abs(dx) > 52 && Math.abs(dx) > Math.abs(dy) * 1.4) {
      stepSlide(dx < 0 ? 1 : -1);
    }
  };

  const handleAiLaunch = async (prompt?: string) => {
    triggerBounce();
    triggerReaction("happy");
    setMenuOpen(false);
    if (!isTauriEnv()) return;
    try {
      return await ipc.launchOrFocusAi(prompt);
    } catch (err) {
      console.error("Failed to launch AI assistant:", err);
      return undefined;
    }
  };

  const handleFocusAntigravity = () => {
    if (isTauriEnv()) {
      void ipc.focusAntigravityWindow();
    }
  };

  const handleFocusOrLaunchTool = () => {
    if (!isTauriEnv()) return;
    void ipc
      .focusOrLaunchWorkspaceTool()
      .then(() => {
        window.setTimeout(() => {
          void refreshWorkspaceTool(false);
        }, 450);
      })
      .catch((err) => {
        console.error("Failed to launch coding tool:", err);
      });
  };

  const handleSelectWorkspace = (path: string) => {
    if (!isTauriEnv()) return;
    setAgLoading(true);
    void ipc
      .selectAntigravityWorkspace(path)
      .then(setAgSnapshot)
      .finally(() => setAgLoading(false));
  };

  const handlePickFolder = () => {
    if (!isTauriEnv()) return;
    suppressBlurUntilRef.current = Date.now() + 5000;
    void ipc.pickWorkspaceFolder().then((snap) => {
      if (snap) setAgSnapshot(snap);
    });
  };

  const handleQuit = () => {
    if (isTauriEnv()) {
      void ipc.quitApp();
    }
  };

  // Calendar handlers
  const handleSignIn = (clientId: string, clientSecret: string) => {
    suppressBlurUntilRef.current = Date.now() + 2000;
    if (isTauriEnv()) {
      void ipc.startGoogleSignIn(clientId, clientSecret).then(setAgenda);
    }
  };

  const handleCancelSignIn = () => {
    if (isTauriEnv()) {
      void ipc.cancelGoogleSignIn().then(setAgenda);
    }
  };

  const handleDisconnect = () => {
    if (isTauriEnv() && !demoMode) {
      void ipc.disconnectGoogleCalendar().then(setAgenda);
    }
  };

  const handleAddTask = (title: string, date: string) => {
    if (demoMode) {
      setAgenda((prev) => ({
        ...prev,
        tasks: [
          ...prev.tasks,
          { id: `demo-task-${Date.now()}`, date, title, timeLabel: "", completed: false },
        ],
      }));
      return;
    }
    if (isTauriEnv()) {
      void ipc.addCalendarTask(title, date).then(setAgenda);
    }
  };

  const handleToggleTask = (id: string) => {
    if (demoMode) {
      setAgenda((prev) => ({
        ...prev,
        tasks: prev.tasks.map((t) => (t.id === id ? { ...t, completed: !t.completed } : t)),
      }));
      return;
    }
    if (isTauriEnv()) {
      void ipc.toggleCalendarTask(id).then(setAgenda);
    }
  };

  const handleTaskCompleted = useCallback(() => {
    triggerBounce();
    triggerReaction("happy");
  }, [triggerReaction, triggerBounce]);

  const handleDeleteTask = (id: string) => {
    if (demoMode) {
      setAgenda((prev) => ({
        ...prev,
        tasks: prev.tasks.filter((t) => t.id !== id),
      }));
      return;
    }
    if (isTauriEnv()) {
      void ipc.deleteCalendarTask(id).then(setAgenda);
    }
  };

  const handleOpenExternal = (url: string) => {
    if (isTauriEnv()) {
      void ipc.openExternalUrl(url);
    }
  };

  // Media handlers
  const handlePlayPause = () => {
    if (isTauriEnv()) {
      void ipc.mediaPlayPause().then(setMedia);
    } else {
      setMedia((prev) => ({ ...prev, isPlaying: !prev.isPlaying }));
    }
  };

  const handleNext = () => {
    if (isTauriEnv()) void ipc.mediaNext().then(setMedia);
  };

  const handlePrevious = () => {
    if (isTauriEnv()) void ipc.mediaPrevious().then(setMedia);
  };

  const handleSeek = (positionMs: number) => {
    setMedia((prev) => ({
      ...prev,
      positionMs,
      positionSecs: Math.floor(positionMs / 1000),
    }));
    if (isTauriEnv()) {
      void ipc.mediaSeek(positionMs).then(setMedia);
    }
  };

  const handleTickPosition = useCallback((positionMs: number) => {
    setMedia((prev) => ({
      ...prev,
      positionMs,
      positionSecs: Math.floor(positionMs / 1000),
    }));
  }, []);

  // Audio handlers
  const triggerVolumeReact = useCallback(() => {
    setVolumeReactActive(true);
    window.clearTimeout(volumeReactTimerRef.current);
    volumeReactTimerRef.current = window.setTimeout(() => {
      if (!volDraggingRef.current) {
        setVolumeReactActive(false);
      }
    }, 1100);
  }, []);

  const handleSetVolume = (percent: number) => {
    const clamped = Math.max(0, Math.min(150, Math.round(percent)));
    triggerVolumeReact();
    setAudio((prev) => {
      const effective = clamped > 100 && !prev.boostAvailable ? 100 : clamped;
      return {
        ...prev,
        volumePercent: effective,
        boostActive: effective > 100 && prev.boostAvailable,
        boostDb:
          effective > 100 && prev.boostAvailable
            ? Math.round((((effective - 100) / 50) * 12) * 10) / 10
            : 0,
        muted: effective > 0 ? false : prev.muted,
      };
    });
    if (isTauriEnv()) {
      void ipc.setVolume(clamped).then(setAudio);
    }
  };

  const handleToggleMute = () => {
    triggerVolumeReact();
    setAudio((prev) => ({ ...prev, muted: !prev.muted }));
    if (isTauriEnv()) {
      void ipc.toggleMute().then(setAudio);
    }
  };

  const handleOffsetChange = (
    marginLeft: number,
    marginBottom: number,
    positionPreset?: PositionPreset,
    marginTop?: number,
  ) => {
    const nextPreset: PositionPreset = normalizePositionPreset(
      positionPreset ?? offsets.positionPreset,
    );
    const nextTop = marginTop ?? offsets.marginTop ?? 8;
    setOffsets({
      marginLeft,
      marginBottom,
      marginTop: nextTop,
      positionPreset: nextPreset,
    });
    if (isTauriEnv()) {
      void ipc
        .setWindowOffsets(marginLeft, marginBottom, nextPreset, nextTop)
        .then((next) => {
          setOffsets(next);
          refreshPillBackdrop(true);
          refreshBackdrop(true);
          // Re-capture one beat later in case DWM finishes compositing the repositioned surface.
          window.setTimeout(() => {
            refreshPillBackdrop(true);
            if (expandedRef.current) refreshBackdrop(true);
          }, 90);
        });
    }
  };

  const handleOffsetReset = () => {
    if (isTauriEnv()) {
      void ipc.resetWindowOffsets().then((next) => {
        setOffsets(next);
        refreshPillBackdrop(true);
        refreshBackdrop(true);
      });
    } else {
      setOffsets({
        marginLeft: 12,
        marginBottom: 4,
        marginTop: 8,
        positionPreset: "bottom-left",
      });
    }
  };

  const handlePreferencesChange = (patch: Partial<AppPreferences>) => {
    const cur = preferencesRef.current;
    const nextTool =
      patch.workspaceTool ??
      (patch.showAntigravityTab === false
        ? "hidden"
        : patch.showAntigravityTab === true && cur.workspaceTool === "hidden"
          ? "antigravity"
          : cur.workspaceTool);

    const merged: AppPreferences = {
      preferredBrowser: patch.preferredBrowser ?? cur.preferredBrowser,
      showAntigravityTab: nextTool !== "hidden",
      aiProvider: patch.aiProvider ?? cur.aiProvider,
      customAiName: patch.customAiName ?? cur.customAiName,
      customAiUrl: patch.customAiUrl ?? cur.customAiUrl,
      workspaceTool: nextTool,
      customToolName: patch.customToolName ?? cur.customToolName,
      customToolTarget: patch.customToolTarget ?? cur.customToolTarget,
      glassPreset: patch.glassPreset ?? cur.glassPreset,
      blurStrength: patch.blurStrength ?? cur.blurStrength,
      glassOpacity: patch.glassOpacity ?? cur.glassOpacity,
      cursorSheenEnabled: patch.cursorSheenEnabled ?? cur.cursorSheenEnabled,
      adaptiveAlbumGlow: patch.adaptiveAlbumGlow ?? cur.adaptiveAlbumGlow,
      idleSleepEnabled: patch.idleSleepEnabled ?? cur.idleSleepEnabled,
      collapsedWidget: patch.collapsedWidget ?? cur.collapsedWidget,
      fullscreenAutoHide: patch.fullscreenAutoHide ?? cur.fullscreenAutoHide,
      autoCheckUpdates: patch.autoCheckUpdates ?? cur.autoCheckUpdates,
      hotkeys: patch.hotkeys ?? cur.hotkeys,
    };
    preferencesRef.current = merged;
    setPreferences(merged);
    if (nextTool === "hidden" && activeSlide === "antigravity") {
      setActiveSlide("home");
    }
    if (patch.workspaceTool && patch.workspaceTool !== cur.workspaceTool) {
      setToolStatus(null);
    }

    if (isTauriEnv() && !demoMode) {
      const reqId = ++prefsReqIdRef.current;
      const isDebouncedEdit =
        "customAiName" in patch ||
        "customAiUrl" in patch ||
        "customToolName" in patch ||
        "customToolTarget" in patch ||
        "blurStrength" in patch ||
        "glassOpacity" in patch;

      const payload = {
        preferredBrowser: merged.preferredBrowser,
        showAntigravityTab: merged.showAntigravityTab,
        aiProvider: merged.aiProvider,
        customAiName: merged.customAiName,
        customAiUrl: merged.customAiUrl,
        workspaceTool: merged.workspaceTool,
        customToolName: merged.customToolName,
        customToolTarget: merged.customToolTarget,
        glassPreset: merged.glassPreset,
        blurStrength: merged.blurStrength,
        glassOpacity: merged.glassOpacity,
        cursorSheenEnabled: merged.cursorSheenEnabled,
        adaptiveAlbumGlow: merged.adaptiveAlbumGlow,
        idleSleepEnabled: merged.idleSleepEnabled,
        collapsedWidget: merged.collapsedWidget,
        fullscreenAutoHide: merged.fullscreenAutoHide,
        autoCheckUpdates: merged.autoCheckUpdates,
        hotkeys: merged.hotkeys,
      };

      window.clearTimeout(prefsSaveTimerRef.current);
      if (isDebouncedEdit) {
        prefsSaveTimerRef.current = window.setTimeout(() => {
          void ipc
            .setPreferences(payload)
            .then((saved) => {
              if (prefsReqIdRef.current === reqId) {
                preferencesRef.current = saved;
                setPreferences(saved);
              }
            })
            .catch(() => {});
        }, 220);
      } else {
        void ipc
          .setPreferences(payload)
          .then((saved) => {
            if (prefsReqIdRef.current === reqId) {
              preferencesRef.current = saved;
              setPreferences(saved);
            }
          })
          .catch(() => {});
      }
    }
  };

  const handleReplayOnboarding = useCallback(() => {
    setMenuOpen(false);
    setEditingPosition(false);
    setExpanded(false);
    setBackdropUrl(null);
    setOnboardingStep(0);
    onboardingActiveRef.current = true;
    setOnboardingActive(true);
    if (isTauriEnv()) {
      void ipc.setOnboardingActive(true).then(() => {
        window.setTimeout(() => {
          refreshBackdrop(true);
        }, 120);
      });
    }
  }, [refreshBackdrop]);

  const handleExitOnboarding = useCallback(() => {
    onboardingActiveRef.current = false;
    setOnboardingActive(false);
    setBackdropUrl(null);
    setExpanded(false);
    setEditingPosition(false);
    setMenuOpen(false);
    if (isTauriEnv()) {
      void ipc.completeOnboarding().then(() => {
        window.setTimeout(() => {
          refreshPillBackdrop(true);
        }, 110);
      });
    }
  }, [refreshPillBackdrop]);

  const handleOnboardingPlacementChange = useCallback(
    (preset: PositionPreset) => {
      const cur = offsetsRef.current;
      const next: WindowOffsets = {
        ...cur,
        positionPreset: preset,
      };
      setOffsets(next);
      if (isTauriEnv()) {
        void ipc
          .setWindowOffsets(
            cur.marginLeft,
            cur.marginBottom,
            preset,
            cur.marginTop ?? 8,
          )
          .then(setOffsets)
          .catch(() => {});
      }
    },
    [],
  );

  const handleOnboardingWeatherLocation = useCallback(
    (loc: WeatherLocation) => {
      if (demoMode) {
        setWeatherConfig((prev) =>
          prev
            ? { ...prev, active: loc }
            : { active: loc, pinned: [loc], unit: "F" },
        );
        return;
      }
      void handleSelectWeatherLocation(loc);
    },
    [demoMode, handleSelectWeatherLocation],
  );

  const handleOnboardingWeatherUnit = useCallback(
    (unit: WeatherUnit) => {
      if (demoMode) {
        setWeatherConfig((prev) => (prev ? { ...prev, unit } : null));
        return;
      }
      void handleToggleWeatherUnit(unit);
    },
    [demoMode, handleToggleWeatherUnit],
  );

  const isGlass = theme === "glass";
  const glassSpec = GLASS_PRESETS[preferences.glassPreset] ?? GLASS_PRESETS.clear;
  const glassFilter = `blur(${preferences.blurStrength}px) saturate(${glassSpec.saturate}%) brightness(${glassSpec.brightness})`;
  const glassBgColor = `rgba(${glassSpec.baseRgb}, ${(preferences.glassOpacity / 100).toFixed(2)})`;
  const isAntigravityRim = antigravityRunning || activity.mode === "gemini";

  const liveAudioActive = activity.audioActive || activity.isPlaying || audioPeak > 0.02;
  const effectiveAlbumGlow =
    preferences.adaptiveAlbumGlow &&
    albumAccent !== null &&
    (media.isPlaying || liveAudioActive);

  const rim = rimStyleForState(isAntigravityRim, isGlass);
  const effectiveRimBorder = pluggedInPulse
    ? "rgba(52, 211, 153, 0.62)"
    : isAntigravityRim
      ? rim.border
      : effectiveAlbumGlow && albumAccent
        ? albumAccent.rimCss
        : isGlass
          ? glassSpec.rimBorder
          : rim.border;
  const effectiveOuterGlow = pluggedInPulse
    ? "0 0 22px rgba(52, 211, 153, 0.34), 0 0 10px rgba(16, 185, 129, 0.22)"
    : isAntigravityRim
      ? rim.outerGlow
      : effectiveAlbumGlow && albumAccent
        ? `0 0 20px ${albumAccent.haloCss}, inset 0 0 18px ${albumAccent.haloCss}`
        : rim.outerGlow;

  const isLowBattery =
    powerStatus.hasBattery &&
    !powerStatus.onAc &&
    typeof powerStatus.batteryPercent === "number" &&
    powerStatus.batteryPercent < 20;
  const volumeBoostActive =
    (volDragging || volumeReactActive || volPopoverOpen) &&
    !audio.muted &&
    audio.volumePercent > 100 &&
    audio.boostAvailable;
  const volumeMutedActive =
    (volDragging || volumeReactActive || volPopoverOpen) &&
    (audio.muted || audio.volumePercent === 0);

  const handleCheckForUpdates = useCallback(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc
      .checkForUpdates(true)
      .then(setUpdaterStatus)
      .catch(() => {});
  }, [demoMode]);

  const handleInstallUpdate = useCallback(() => {
    if (!isTauriEnv() || demoMode) return;
    triggerBounce();
    void ipc.installAvailableUpdate().catch(() => {});
  }, [demoMode, triggerBounce]);

  const handleDismissUpdatePeek = useCallback(() => {
    if (!isTauriEnv() || demoMode) {
      setUpdaterStatus((prev) => (prev ? { ...prev, peekVisible: false } : prev));
      return;
    }
    void ipc
      .dismissUpdatePeek()
      .then(setUpdaterStatus)
      .catch(() => {});
  }, [demoMode]);

  const handleSkipUpdate = useCallback(
    (version: string) => {
      if (!isTauriEnv() || demoMode) {
        setUpdaterStatus((prev) => (prev ? { ...prev, peekVisible: false } : prev));
        return;
      }
      void ipc
        .skipUpdateVersion(version)
        .then(setUpdaterStatus)
        .catch(() => {});
    },
    [demoMode],
  );

  const targetWidth = expanded
    ? isCalendarExpanded
      ? ISLAND_GEOMETRY.calendarPanelWidth
      : ISLAND_GEOMETRY.panelWidth
    : isReminderPeek || isUpdatePeek
      ? ISLAND_GEOMETRY.reminderPillWidth
      : isMediaInlinePill
        ? ISLAND_GEOMETRY.mediaPillWidth
        : showActiveCapsule
          ? ISLAND_GEOMETRY.activePillWidth
          : effectiveCollapsedWidget === "next_event"
            ? ISLAND_GEOMETRY.widgetEventPillWidth
            : showMicroWidget
              ? ISLAND_GEOMETRY.widgetPillWidth
              : ISLAND_GEOMETRY.idlePillWidth;
  const targetHeight = expanded
    ? isCalendarExpanded
      ? ISLAND_GEOMETRY.calendarPanelHeight
      : ISLAND_GEOMETRY.panelHeight
    : ISLAND_GEOMETRY.pillHeight;
  const targetRadius = expanded ? 28 : 20;

  // Low-tone frosted glass bevel with subtle top specular cast & optional charge / album glow.
  const containerShadow = isGlass
    ? `inset 0 1px 0 rgba(255,255,255,${preferences.glassPreset === "frosted" ? "0.16" : "0.08"}), inset 0 -1px 0 rgba(255,255,255,0.06), ${effectiveOuterGlow}, 0 12px 32px rgba(0,0,0,0.32), 0 3px 10px rgba(0,0,0,0.22)`
    : `inset 0 1px 0 rgba(255,255,255,0.08), ${effectiveOuterGlow}, 0 16px 40px rgba(0,0,0,0.65)`;

  const maxVolPct = audio.boostAvailable ? 150 : 100;
  const setVolumeFromVerticalPointer = (clientY: number) => {
    const el = volTrackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const ratio = 1 - Math.min(1, Math.max(0, (clientY - rect.top) / rect.height));
    handleSetVolume(Math.round(ratio * maxVolPct));
  };

  const VolIcon =
    audio.muted || audio.volumePercent === 0
      ? VolumeX
      : audio.volumePercent <= 55
        ? Volume1
        : Volume2;
  const effectiveVolPct = audio.muted ? 0 : Math.min(maxVolPct, audio.volumePercent);
  const volIsBoosted = !audio.muted && audio.volumePercent > 100 && audio.boostAvailable;
  const volNormalFillPct = (Math.min(100, effectiveVolPct) / maxVolPct) * 100;
  const volBoostFillPct =
    audio.boostAvailable && effectiveVolPct > 100
      ? ((effectiveVolPct - 100) / maxVolPct) * 100
      : 0;
  const volHorizStyle: CSSProperties =
    horizAlign === "right"
      ? {
          right:
            ISLAND_GEOMETRY.padLeft +
            (ISLAND_GEOMETRY.mediaPillWidth - VOL_POPOVER_X_OFFSET - VOL_POPOVER_WIDTH),
        }
      : horizAlign === "center"
        ? {
            left:
              (ISLAND_GEOMETRY.windowWidth - ISLAND_GEOMETRY.mediaPillWidth) / 2 +
              VOL_POPOVER_X_OFFSET,
          }
        : { left: ISLAND_GEOMETRY.padLeft + VOL_POPOVER_X_OFFSET };

  const volVertStyle: CSSProperties = isTopAnchor
    ? {
        top: ISLAND_GEOMETRY.padBottom + ISLAND_GEOMETRY.pillHeight + VOL_POPOVER_GAP,
        transformOrigin: "top center",
      }
    : isSideAnchor
      ? {
          bottom:
            (ISLAND_GEOMETRY.windowHeight + ISLAND_GEOMETRY.pillHeight) / 2 +
            VOL_POPOVER_GAP,
          transformOrigin: "bottom center",
        }
      : {
          bottom: ISLAND_GEOMETRY.padBottom + ISLAND_GEOMETRY.pillHeight + VOL_POPOVER_GAP,
          transformOrigin: "bottom center",
        };

  const containerPosStyle: CSSProperties = {
    ...(horizAlign === "right"
      ? { right: ISLAND_GEOMETRY.padLeft }
      : horizAlign === "center"
        ? { left: 0, right: 0, marginLeft: "auto", marginRight: "auto" }
        : { left: ISLAND_GEOMETRY.padLeft }),
    ...(vertAlign === "top"
      ? { top: ISLAND_GEOMETRY.padBottom }
      : vertAlign === "middle"
        ? { top: 0, bottom: 0, marginTop: "auto", marginBottom: "auto" }
        : { bottom: ISLAND_GEOMETRY.padBottom }),
    transformOrigin: `${horizAlign} ${vertAlign === "middle" ? "center" : vertAlign}`,
  };

  const backdropImgStyle: CSSProperties = {
    position: "absolute",
    ...(horizAlign === "right"
      ? { right: -ISLAND_GEOMETRY.padLeft }
      : horizAlign === "center"
        ? { left: "50%" }
        : { left: -ISLAND_GEOMETRY.padLeft }),
    ...(vertAlign === "top"
      ? { top: -ISLAND_GEOMETRY.padBottom }
      : vertAlign === "middle"
        ? { top: "50%" }
        : { bottom: -ISLAND_GEOMETRY.padBottom }),
    ...(horizAlign === "center"
      ? { transform: "translateX(-50%)" }
      : vertAlign === "middle"
        ? { transform: "translateY(-50%)" }
        : {}),
    width: ISLAND_GEOMETRY.windowWidth,
    height: ISLAND_GEOMETRY.windowHeight,
    maxWidth: "none",
    objectFit: "fill",
    filter: glassFilter,
    pointerEvents: "none",
  };

  const pillBackdropImgStyle: CSSProperties = {
    position: "absolute",
    ...(horizAlign === "right"
      ? { right: 0 }
      : horizAlign === "center"
        ? { left: "50%" }
        : { left: 0 }),
    ...(vertAlign === "top"
      ? { top: 0 }
      : vertAlign === "middle"
        ? { top: "50%" }
        : { bottom: 0 }),
    ...(horizAlign === "center"
      ? { transform: "translateX(-50%)" }
      : vertAlign === "middle"
        ? { transform: "translateY(-50%)" }
        : {}),
    width: ISLAND_GEOMETRY.pillBackdropStripWidth,
    height: ISLAND_GEOMETRY.pillBackdropStripHeight,
    maxWidth: "none",
    objectFit: "cover",
    filter: glassFilter,
    pointerEvents: "none",
  };

  const expandedPanelShift = isTopAnchor
    ? { y: -4 }
    : activePreset === "left-side"
      ? { x: -4 }
      : activePreset === "right-side"
        ? { x: 4 }
        : { y: 4 };

  const preferredBrowserLabel =
    preferences.preferredBrowser === "brave"
      ? "Brave"
      : preferences.preferredBrowser === "chrome"
        ? "Chrome"
        : preferences.preferredBrowser === "edge"
          ? "Edge"
          : preferences.preferredBrowser === "firefox"
            ? "Firefox"
            : undefined;

  if (onboardingActive) {
    return (
      <MotionConfig reducedMotion="user">
        <Suspense fallback={null}>
          <OnboardingWizard
            theme={theme}
            backdropUrl={backdropUrl}
            offsets={offsets}
            audio={audio}
            preferences={preferences}
            weatherConfig={weatherConfig}
            demoMode={demoMode}
            initialStep={onboardingStep}
            onChangePlacement={handleOnboardingPlacementChange}
            onChangePreferences={handlePreferencesChange}
            onSelectWeatherLocation={handleOnboardingWeatherLocation}
            onToggleWeatherUnit={handleOnboardingWeatherUnit}
            onFinish={handleExitOnboarding}
            onSkip={handleExitOnboarding}
          />
        </Suspense>
      </MotionConfig>
    );
  }

  return (
    <MotionConfig reducedMotion="user">
      <div className="relative h-screen w-screen overflow-hidden bg-transparent">
        {/* ================= VERTICAL HOVER VOLUME LINE (adapts upward/downward to screen spot) ================= */}
        <AnimatePresence>
          {isMediaInlinePill && volPopoverOpen && (
            <motion.div
              key="pill-volume-popover"
              initial={{ opacity: 0, scaleY: 0.72, y: isTopAnchor ? -10 : 10 }}
              animate={{ opacity: 1, scaleY: 1, y: 0 }}
              exit={{ opacity: 0, scaleY: 0.78, y: isTopAnchor ? -8 : 8 }}
              transition={{ type: "spring", stiffness: 280, damping: 28 }}
              onMouseEnter={openVolPopover}
              onMouseLeave={scheduleCloseVolPopover}
              onWheel={(e) => {
                e.preventDefault();
                e.stopPropagation();
                const delta = e.deltaY < 0 ? 4 : -4;
                handleSetVolume(audio.volumePercent + delta);
              }}
              style={{
                position: "absolute",
                ...volHorizStyle,
                ...volVertStyle,
                width: VOL_POPOVER_WIDTH,
                height: VOL_POPOVER_HEIGHT,
                border: `1px solid ${effectiveRimBorder}`,
                backgroundColor: isGlass
                  ? glassBgColor
                  : "rgba(9, 10, 12, 0.92)",
                boxShadow: containerShadow,
                zIndex: 40,
              }}
              className={`flex items-center justify-between rounded-full py-2.5 ${
                isTopAnchor ? "flex-col-reverse" : "flex-col"
              }`}
            >
              {/* Invisible 8px hover bridge connecting back to the pill volume icon */}
              <div
                aria-hidden="true"
                style={{
                  position: "absolute",
                  left: -6,
                  right: -6,
                  ...(isTopAnchor
                    ? { top: -VOL_POPOVER_GAP - 4 }
                    : { bottom: -VOL_POPOVER_GAP - 4 }),
                  height: VOL_POPOVER_GAP + 6,
                }}
              />

              {/* Inner visual clip layer so the hover bridge above stays interactive */}
              <div className="pointer-events-none absolute inset-0 overflow-hidden rounded-full">
                {isGlass && (backdropUrl || pillBackdropUrl) && (
                  <img
                    src={(backdropUrl || pillBackdropUrl) as string}
                    alt=""
                    aria-hidden="true"
                    draggable={false}
                    style={{
                      position: "absolute",
                      inset: 0,
                      width: "100%",
                      height: "100%",
                      objectFit: "cover",
                      filter: glassFilter,
                      transform: "scale(1.16)",
                      pointerEvents: "none",
                    }}
                  />
                )}

                {isGlass && (
                  <div
                    className="pointer-events-none absolute inset-0"
                    style={{
                      background: glassSpec.washGradient,
                    }}
                  />
                )}
              </div>

              {/* Crisp tabular percentage readout at top */}
              <span
                className={`tabular-nums relative z-10 text-[9.5px] font-semibold leading-none ${
                  audio.muted
                    ? "text-white/40"
                    : volIsBoosted
                      ? "text-amber-300"
                      : "text-white/92"
                }`}
              >
                {effectiveVolPct}%
              </span>

              {/* Vertical interactive drag line (0–100% white, plus 100–150% amber APO boost if installed) */}
              <div
                ref={volTrackRef}
                role="slider"
                aria-label="Vertical volume slider"
                aria-valuemin={0}
                aria-valuemax={maxVolPct}
                aria-valuenow={effectiveVolPct}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  setVolDragging(true);
                  e.currentTarget.setPointerCapture(e.pointerId);
                  setVolumeFromVerticalPointer(e.clientY);
                }}
                onPointerMove={(e) => {
                  if (!volDraggingRef.current) return;
                  e.stopPropagation();
                  setVolumeFromVerticalPointer(e.clientY);
                }}
                onPointerUp={(e) => {
                  if (!volDraggingRef.current) return;
                  e.stopPropagation();
                  setVolDragging(false);
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }}
                onPointerCancel={(e) => {
                  setVolDragging(false);
                  try {
                    e.currentTarget.releasePointerCapture(e.pointerId);
                  } catch {
                    // ignore
                  }
                }}
                className="relative z-10 flex w-full flex-1 cursor-pointer items-center justify-center py-2"
              >
                <div className="relative h-full w-[5px] overflow-hidden rounded-full bg-white/[0.16]">
                  {/* Soft amber top boost zone (100–150%) only when Equalizer APO is active */}
                  {audio.boostAvailable && (
                    <div
                      className="pointer-events-none absolute inset-x-0 top-0 bg-amber-400/20"
                      style={{ height: "33.333%" }}
                    />
                  )}
                  {/* Normal 0–100% white fill rising from bottom */}
                  <div
                    className="pointer-events-none absolute inset-x-0 bottom-0 rounded-full bg-white/94"
                    style={{ height: `${volNormalFillPct}%` }}
                  />
                  {/* Active 100–150% amber boost fill */}
                  {volBoostFillPct > 0 && (
                    <div
                      className="pointer-events-none absolute inset-x-0 bg-amber-300/92"
                      style={{
                        bottom: "66.666%",
                        height: `${volBoostFillPct}%`,
                        boxShadow: "0 0 8px rgba(251, 191, 36, 0.65)",
                      }}
                    />
                  )}
                  {/* Subtle 100% notch */}
                  {audio.boostAvailable && (
                    <div
                      className="pointer-events-none absolute inset-x-0 h-[1px] bg-white/65"
                      style={{ bottom: "66.666%" }}
                    />
                  )}
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        <motion.div
          ref={containerRef}
          initial={false}
          animate={{
            width: targetWidth,
            height: targetHeight,
            borderRadius: targetRadius,
          }}
          whileHover={
            !expanded
              ? {
                  scale: 1.025,
                  x:
                    activePreset === "left-side"
                      ? 1
                      : activePreset === "right-side"
                        ? -1
                        : 0,
                  y: isTopAnchor ? 1 : vertAlign === "bottom" ? -1 : 0,
                  transition: SPRING_HOVER,
                }
              : undefined
          }
          whileTap={
            !expanded
              ? {
                  scale: 0.975,
                  transition: SPRING_HOVER,
                }
              : undefined
          }
          transition={SPRING_MORPH}
          onPointerEnter={(e) => {
            setPanelHovered(true);
            if (!expanded) {
              setPillHovered(true);
              if (isTauriEnv()) void ipc.setMemoryUsageLow(false);
            }
            const el = containerRef.current;
            if (el && preferences.cursorSheenEnabled) {
              const rect = el.getBoundingClientRect();
              requestAnimationFrame(() => {
                if (sheenRef.current) {
                  sheenRef.current.style.setProperty("--sheen-x", `${e.clientX - rect.left}px`);
                  sheenRef.current.style.setProperty("--sheen-y", `${e.clientY - rect.top}px`);
                }
              });
            }
          }}
          onPointerMove={handleContainerPointerMove}
          onPointerLeave={handleContainerPointerLeave}
          style={{
            position: "absolute",
            ...containerPosStyle,
            border: `1px solid ${effectiveRimBorder}`,
            boxShadow: containerShadow,
            backgroundColor: isGlass
              ? glassBgColor
              : "rgba(9, 10, 12, 0.92)",
            transition: "border-color 280ms ease, box-shadow 280ms ease, background-color 240ms ease",
          }}
          className="relative overflow-hidden"
        >
          {/* ================= FINISH 1: FROSTED GLASS PRESETS ================= */}
          {isGlass && (
            <>
              {/* Fixed-coordinate frosted backdrop: reveals/masks continuously as the pill stretches
                  or collapses with zero blink, zero remount, and zero image distortion. */}
              {backdropUrl ? (
                <img
                  src={backdropUrl}
                  alt=""
                  aria-hidden="true"
                  draggable={false}
                  style={backdropImgStyle}
                />
              ) : pillBackdropUrl ? (
                <img
                  src={pillBackdropUrl}
                  alt=""
                  aria-hidden="true"
                  draggable={false}
                  style={pillBackdropImgStyle}
                />
              ) : null}

              {/* Preset-tuned neutral/smoked/frosted glass wash */}
              <div
                className="pointer-events-none absolute inset-0"
                style={{
                  background: glassSpec.washGradient,
                  transition: "background 260ms ease",
                }}
              />

              {/* Ultra-subtle neutral grain */}
              <div
                className="pointer-events-none absolute inset-0"
                style={{
                  backgroundImage: NOISE_SVG_DATA_URL,
                  backgroundSize: "120px 120px",
                  opacity: preferences.glassPreset === "frosted" ? 0.036 : 0.022,
                }}
              />

              {/* Subtle low-tone top specular glass hairline */}
              <div
                className="pointer-events-none absolute inset-x-5 top-0 h-[1px]"
                style={{
                  background: pluggedInPulse
                    ? "linear-gradient(90deg, transparent 0%, rgba(52,211,153,0.65) 50%, transparent 100%)"
                    : isAntigravityRim
                      ? "linear-gradient(90deg, transparent 0%, rgba(96,165,250,0.34) 28%, rgba(167,139,250,0.34) 50%, rgba(244,114,182,0.30) 72%, rgba(56,189,248,0.30) 88%, transparent 100%)"
                      : glassSpec.topHighlight,
                }}
              />
            </>
          )}

          {/* Cursor-Tracking Specular Rim Sheen (mounted ONLY while hovered; zero idle layers/work) */}
          {preferences.cursorSheenEnabled && (panelHovered || pillHovered) && (
            <div
              ref={sheenRef}
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 z-20"
              style={{
                borderRadius: targetRadius,
                padding: 1,
                background:
                  "radial-gradient(125px circle at var(--sheen-x, 50%) var(--sheen-y, 50%), rgba(255,255,255,0.62) 0%, rgba(255,255,255,0.14) 38%, transparent 72%)",
                WebkitMask:
                  "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
                WebkitMaskComposite: "xor",
                maskComposite: "exclude",
              }}
            />
          )}

          {/* Whisper-thin inner rim sheen tinted to album art while music plays */}
          {effectiveAlbumGlow && albumAccent && !isAntigravityRim && !pluggedInPulse && (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 z-10 transition-opacity duration-500"
              style={{
                borderRadius: targetRadius,
                padding: 1,
                background: `linear-gradient(135deg, ${albumAccent.rimCss} 0%, transparent 45%, ${albumAccent.haloCss} 100%)`,
                WebkitMask:
                  "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
                WebkitMaskComposite: "xor",
                maskComposite: "exclude",
              }}
            />
          )}

          {/* Subtle, low-tone Gemini rainbow edge shine when Gemini / Antigravity is active */}
          {isAntigravityRim && (
            <div
              className="pointer-events-none absolute inset-0"
              style={{
                borderRadius: targetRadius,
                padding: 1,
                background:
                  "linear-gradient(135deg, rgba(96,165,250,0.34) 0%, rgba(167,139,250,0.32) 34%, rgba(244,114,182,0.28) 68%, rgba(56,189,248,0.32) 100%)",
                WebkitMask:
                  "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
                WebkitMaskComposite: "xor",
                maskComposite: "exclude",
              }}
            />
          )}

          {/* ================= FINISH 2: OBSIDIAN ================= */}
          {!isGlass && (
            <div
              className="pointer-events-none absolute inset-0"
              style={{
                background:
                  "linear-gradient(180deg, rgba(255,255,255,0.05) 0%, rgba(0,0,0,0) 45%)",
              }}
            />
          )}

          {/* Foreground content */}
          <div className="relative z-10 h-full w-full">
            <AnimatePresence initial={false}>
              {!expanded ? (
                /* ================= STATES 1 & 2: IDLE (118×40), ACTIVE (248×40) & MEDIA PILL (340×40) ================= */
                <motion.div
                  key="collapsed-pill"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.12 }}
                  role="button"
                  tabIndex={0}
                  aria-label="Expand Gemini Island"
                  onClick={expand}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      expand();
                    }
                  }}
                  className="absolute inset-0 h-full w-full cursor-pointer overflow-hidden"
                >
                  {/* Expressive eyes smoothly glide between centered idle (x=40), micro-widget (x=16), and pinned left (x=14) */}
                  <motion.div
                    initial={false}
                    animate={{ x: showActiveCapsule ? 14 : showMicroWidget ? 16 : 40 }}
                    transition={SPRING_MORPH}
                    className="pointer-events-none absolute inset-y-0 left-0 flex items-center justify-center"
                  >
                    {effectiveAlbumGlow && albumAccent && (
                      <div
                        aria-hidden="true"
                        className="pointer-events-none absolute -inset-3 rounded-full"
                        style={{
                          background: `radial-gradient(circle, ${albumAccent.haloCss} 0%, transparent 70%)`,
                          filter: "blur(6px)",
                        }}
                      />
                    )}
                    <CompanionEyes
                      variant={showActiveCapsule ? "active" : "idle"}
                      hovered={pillHovered}
                      lookX={isReminderPeek || isUpdatePeek ? 0.78 : look.x}
                      lookY={isReminderPeek || isUpdatePeek ? -0.08 : look.y}
                      audioPeak={audioPeak}
                      audioActive={
                        !focus.lockedIn &&
                        !isReminderPeek &&
                        !isUpdatePeek &&
                        (displayedActivity.mode === "media" || liveAudioActive)
                      }
                      volumeBoostActive={volumeBoostActive}
                      volumeMutedActive={volumeMutedActive}
                      focused={focus.lockedIn && !focus.paused}
                      thinking={antigravityRunning && !isReminderPeek && !isUpdatePeek}
                      nudgeCue={focus.activeNudge !== null}
                      reminderPeek={isReminderPeek || isUpdatePeek}
                      pluggedInPulse={pluggedInPulse}
                      lowBattery={isLowBattery}
                      sleepPhase={sleepPhase}
                      wakeKey={wakeKey}
                      expressionOverride={peekHappyHold ? "happy" : undefined}
                      disableBlink={peekHappyHold}
                      paused={fullscreenHidden}
                      reaction={reaction}
                    />
                  </motion.div>

                  {/* Whisper-quiet idle micro-widget (crossfades smoothly out when higher-priority states take over) */}
                  <AnimatePresence initial={false}>
                    {showMicroWidget && (
                      <motion.div
                        key={`micro-widget-${effectiveCollapsedWidget}`}
                        initial={{ opacity: 0, x: -4 }}
                        animate={{ opacity: 1, x: 0 }}
                        exit={{ opacity: 0, x: -4 }}
                        transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                        className="pointer-events-none absolute inset-y-0 left-0 right-0 flex items-center justify-center pl-[58px] pr-3.5"
                      >
                        <CollapsedMicroWidget
                          mode={effectiveCollapsedWidget}
                          weather={weather}
                          weatherConfig={weatherConfig}
                          agenda={agenda}
                          powerStatus={powerStatus}
                          nowMs={widgetNowMs}
                        />
                      </motion.div>
                    )}
                  </AnimatePresence>

                  {/* Inner active / media controls fade & slide gently inside the clipped pill mask */}
                  <AnimatePresence initial={false}>
                    {showActiveCapsule && (
                      <motion.div
                        key="active-strip"
                        initial={{ opacity: 0, x: -6 }}
                        animate={{ opacity: 1, x: 0 }}
                        exit={{ opacity: 0, x: -6 }}
                        transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}
                        className="absolute inset-y-0 left-0 right-0 flex min-w-0 items-center justify-between gap-2.5 pl-[56px] pr-3.5"
                      >
                        <AnimatePresence mode="wait" initial={false}>
                        {isUpdatePeek && updaterStatus?.availableVersion ? (
                          <motion.div
                            key="pill-update-peek"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <div className="flex min-w-0 flex-1 items-center gap-1.5">
                              <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-emerald-400/22 text-emerald-200">
                                <Download className="h-3 w-3" />
                              </span>
                              <span className="truncate text-[11.5px] font-semibold tracking-[-0.015em] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                                {isUpdaterBusy
                                  ? updaterStatus.state === "downloading"
                                    ? `Updating · ${updaterStatus.progressPercent}%`
                                    : updaterStatus.state === "verifying"
                                      ? "Verifying..."
                                      : "Installing..."
                                  : `Update v${updaterStatus.availableVersion} ready`}
                              </span>
                            </div>

                            {!isUpdaterBusy && (
                              <div className="flex shrink-0 items-center gap-1">
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.92 }}
                                  transition={SPRING_HOVER}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    handleInstallUpdate();
                                  }}
                                  className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-full bg-white px-2.5 text-[10.5px] font-semibold text-[#0c0d10] shadow-sm transition-colors hover:bg-white/92"
                                >
                                  Update
                                </motion.button>
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.92 }}
                                  transition={SPRING_HOVER}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    handleDismissUpdatePeek();
                                  }}
                                  className="inline-flex h-6 cursor-pointer items-center rounded-full border border-white/[0.14] bg-white/[0.08] px-2 text-[10.5px] font-medium text-white/84 transition-colors hover:bg-white/[0.16] hover:text-white"
                                >
                                  Later
                                </motion.button>
                              </div>
                            )}
                          </motion.div>
                        ) : isReminderPeek ? (
                          <motion.div
                            key="pill-reminder-peek"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <div className="flex min-w-0 flex-1 items-center gap-1.5">
                              <span
                                className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full ${
                                  peekHappyHold
                                    ? "bg-emerald-400/24 text-emerald-200"
                                    : "bg-amber-300/20 text-amber-200"
                                }`}
                              >
                                {peekHappyHold ? (
                                  <Check className="h-3 w-3 stroke-[2.8]" />
                                ) : (
                                  <Bell className="h-3 w-3" />
                                )}
                              </span>
                              <span className="truncate text-[12px] font-semibold tracking-[-0.015em] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                                {peekHappyHold
                                  ? "Task done!"
                                  : reminders.activePeekTask?.title ?? "Task reminder"}
                              </span>
                              {!peekHappyHold && reminders.eligibleTasks.length > 1 && (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    reminders.cyclePeek();
                                  }}
                                  title="Next task"
                                  aria-label="Cycle to next task"
                                  className="tabular-nums inline-flex shrink-0 cursor-pointer items-center gap-0.5 rounded-full bg-white/[0.12] px-1.5 py-0.5 text-[9.5px] font-semibold text-white/84 transition-colors hover:bg-white/[0.22] hover:text-white"
                                >
                                  {reminders.activePeekIndex + 1}/{reminders.eligibleTasks.length}
                                  <ChevronRight className="h-2.5 w-2.5 opacity-80" />
                                </button>
                              )}
                            </div>

                            {!peekHappyHold && reminders.activePeekTask && (
                              <div className="flex shrink-0 items-center gap-1">
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.92 }}
                                  transition={SPRING_HOVER}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    if (reminders.activePeekTask) {
                                      handleReminderDoneFromPeek(reminders.activePeekTask.id);
                                    }
                                  }}
                                  className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-full bg-white px-2.5 text-[10.5px] font-semibold text-[#0c0d10] shadow-sm transition-colors hover:bg-white/92"
                                >
                                  <Check className="h-2.5 w-2.5 stroke-[3]" />
                                  Done
                                </motion.button>
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.92 }}
                                  transition={SPRING_HOVER}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    reminders.snooze();
                                  }}
                                  className="inline-flex h-6 cursor-pointer items-center rounded-full border border-white/[0.14] bg-white/[0.08] px-2 text-[10.5px] font-medium text-white/84 transition-colors hover:bg-white/[0.16] hover:text-white"
                                >
                                  Later
                                </motion.button>
                              </div>
                            )}
                          </motion.div>
                        ) : focus.lockedIn && focus.activeNudge ? (
                          <motion.div
                            key="pill-focus-nudge"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                          >
                            <span className="truncate text-[12.5px] font-semibold tracking-[-0.015em] text-white/95">
                              {focus.activeNudge === "water"
                                ? "💧 Drink water"
                                : "Take a 5m break"}
                            </span>
                            <button
                              type="button"
                              aria-label="Dismiss reminder"
                              onClick={(e) => {
                                e.stopPropagation();
                                focus.dismissNudge();
                              }}
                              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full bg-white/[0.18] text-white transition-colors hover:bg-white/[0.28]"
                            >
                              <Check className="h-3.5 w-3.5 stroke-[2.5]" />
                            </button>
                          </motion.div>
                        ) : focus.lockedIn ? (
                          <motion.div
                            key="pill-focus-timer"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                          >
                            <span className="truncate text-[12px] font-medium tracking-[-0.015em] text-white/78">
                              {focus.paused
                                ? "Paused"
                                : focus.activeTag.category !== "general"
                                  ? focus.activeTag.label
                                  : "Lock-In"}
                            </span>
                            <span className="tabular-nums shrink-0 text-[13px] font-semibold tracking-[-0.015em] text-white/95">
                              {formatElapsedClock(focus.sessionSeconds)}
                            </span>
                          </motion.div>
                        ) : isMediaInlinePill ? (
                          <motion.div
                            key="pill-media-inline"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                          >
                            <span className="truncate text-[12px] font-semibold tracking-[-0.015em] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                              {displayedActivity.title || displayedActivity.sourceApp || "Audio"}
                            </span>

                            {/* Inline SMTC Playback Controls (never expand the full card) */}
                            <div
                              className="flex shrink-0 items-center gap-0.5"
                              onClick={(e) => e.stopPropagation()}
                            >
                              <motion.button
                                type="button"
                                whileTap={{ scale: 0.9 }}
                                transition={SPRING_HOVER}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handlePrevious();
                                }}
                                aria-label="Previous track"
                                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/74 transition-colors hover:bg-white/[0.12] hover:text-white"
                              >
                                <SkipBack className="h-3 w-3" />
                              </motion.button>
                              <motion.button
                                type="button"
                                whileTap={{ scale: 0.9 }}
                                transition={SPRING_HOVER}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handlePlayPause();
                                }}
                                aria-label={media.isPlaying ? "Pause" : "Play"}
                                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full bg-white/[0.1] text-white transition-colors hover:bg-white/[0.18]"
                              >
                                {media.isPlaying ? (
                                  <Pause className="h-3 w-3" />
                                ) : (
                                  <Play className="ml-[1px] h-3 w-3" />
                                )}
                              </motion.button>
                              <motion.button
                                type="button"
                                whileTap={{ scale: 0.9 }}
                                transition={SPRING_HOVER}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handleNext();
                                }}
                                aria-label="Next track"
                                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/74 transition-colors hover:bg-white/[0.12] hover:text-white"
                              >
                                <SkipForward className="h-3 w-3" />
                              </motion.button>
                            </div>

                            {/* Live mini equalizer + Volume icon (hover extends vertical line straight up) */}
                            <div
                              className="flex shrink-0 items-center gap-1.5"
                              onClick={(e) => e.stopPropagation()}
                            >
                              <AudioVisualizer
                                levels={audioLevels}
                                active={liveAudioActive}
                                accentKind={displayedActivity.accentKind}
                                compact
                                bars={4}
                              />
                              <motion.button
                                type="button"
                                whileTap={{ scale: 0.9 }}
                                transition={SPRING_HOVER}
                                onMouseEnter={openVolPopover}
                                onMouseLeave={scheduleCloseVolPopover}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handleToggleMute();
                                }}
                                aria-label={audio.muted ? "Unmute" : "Mute"}
                                title={audio.muted ? "Unmute" : "Mute (hover to adjust)"}
                                className={`flex h-6 w-6 cursor-pointer items-center justify-center rounded-full transition-colors ${
                                  volPopoverOpen
                                    ? "bg-white/[0.18] text-white"
                                    : audio.muted
                                      ? "text-rose-200 hover:bg-white/[0.12]"
                                      : volIsBoosted
                                        ? "text-amber-300 hover:bg-white/[0.12]"
                                        : "text-white/78 hover:bg-white/[0.12] hover:text-white"
                                }`}
                              >
                                <VolIcon className="h-3.5 w-3.5" />
                              </motion.button>
                            </div>
                          </motion.div>
                        ) : (
                          <motion.div
                            key="pill-activity-default"
                            initial={{ opacity: 0, y: 3 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0, y: -3 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            className="flex min-w-0 flex-1 items-center justify-between gap-2"
                          >
                            <span className="truncate text-[13.5px] font-semibold tracking-[-0.02em] text-white/96 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                              {displayedActivity.title || "Antigravity"}
                            </span>

                            <div className="flex shrink-0 items-center gap-2">
                              {liveAudioActive && (
                                <AudioVisualizer
                                  levels={audioLevels}
                                  active
                                  accentKind="gemini"
                                  compact
                                  bars={4}
                                />
                              )}
                              <span className="tabular-nums text-[13px] font-semibold tracking-[-0.015em] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                                {formatElapsed(displayedActivity.geminiElapsedSecs)}
                              </span>
                            </div>
                          </motion.div>
                        )}
                        </AnimatePresence>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </motion.div>
              ) : (
                /* ================= STATE 3: EXPANDED TWO-CODE CARD (540 × 275) ================= */
                <motion.div
                  key="expanded-panel"
                  initial={{ opacity: 0, ...expandedPanelShift }}
                  animate={{ opacity: 1, x: 0, y: 0 }}
                  exit={{ opacity: 0, ...expandedPanelShift }}
                  transition={CONTENT_TRANSITION}
                  onWheel={handleWheel}
                  className="absolute inset-0 flex h-full w-full flex-col"
                >
                  {/* Minimal top icon bar matching all 3 screenshots */}
                  <div className="relative z-30 flex h-[44px] shrink-0 items-center justify-between px-4 pt-1.5">
                    <div className="flex flex-1 items-center justify-center gap-1.5">
                      {visibleNavItems.map((item) => {
                        const Icon = item.icon;
                        const active = !editingPosition && activeSlide === item.id;
                        return (
                          <motion.button
                            key={item.id}
                            type="button"
                            layout
                            whileHover={{ scale: 1.025 }}
                            whileTap={{ scale: 0.97 }}
                            onClick={() => goToSlide(item.id)}
                            transition={SPRING_TAB}
                            aria-label={item.label}
                            title={item.label}
                            className={`relative flex h-[30px] cursor-pointer items-center justify-center gap-1.5 rounded-full transition-colors ${
                              active
                                ? "px-3.5 text-white"
                                : "w-[30px] text-white/65 hover:text-white"
                            }`}
                          >
                            {active && (
                              <motion.span
                                layoutId="activeTopTabPill"
                                transition={SPRING_TAB}
                                className="absolute inset-0 rounded-full bg-white/[0.16] shadow-[inset_0_1px_0_rgba(255,255,255,0.24),0_2px_10px_rgba(0,0,0,0.18)]"
                              />
                            )}
                            <Icon className="relative h-[15px] w-[15px] shrink-0 stroke-[1.9]" />
                            {active && (
                              <motion.span
                                initial={{ opacity: 0, width: 0 }}
                                animate={{ opacity: 1, width: "auto" }}
                                exit={{ opacity: 0, width: 0 }}
                                transition={{ duration: 0.16 }}
                                className="relative max-w-[96px] overflow-hidden text-ellipsis whitespace-nowrap text-[12px] font-semibold tracking-[-0.015em]"
                              >
                                {item.label}
                              </motion.span>
                            )}
                          </motion.button>
                        );
                      })}
                    </div>

                    {/* Far-right subtle Snip icon (Home) + compact `...` quick-actions menu button */}
                    <div className="relative flex shrink-0 items-center gap-0.5">
                      {!editingPosition && activeSlide === "home" && (
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.06 }}
                          whileTap={{ scale: 0.94 }}
                          transition={SPRING_HOVER}
                          onClick={handleSnip}
                          aria-label="Snip screenshot to Tray"
                          title="Snip screenshot to Tray + clipboard"
                          data-no-swipe="true"
                          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-white/58 transition-colors hover:bg-white/[0.10] hover:text-white"
                        >
                          <Crop className="h-[14px] w-[14px] stroke-[2]" />
                        </motion.button>
                      )}
                      <motion.button
                        type="button"
                        whileHover={{ scale: 1.025 }}
                        whileTap={{ scale: 0.97 }}
                        transition={SPRING_HOVER}
                        onClick={() => setMenuOpen((v) => !v)}
                        aria-label="More options"
                        title="More options"
                        className={`flex h-7 w-7 cursor-pointer items-center justify-center rounded-full transition-colors ${
                          menuOpen
                            ? "bg-white/[0.18] text-white"
                            : "text-white/65 hover:bg-white/[0.10] hover:text-white"
                        }`}
                      >
                        <MoreHorizontal className="h-4.5 w-4.5" />
                      </motion.button>

                      <AnimatePresence>
                        {menuOpen && (
                          <motion.div
                            key="island-quick-menu"
                            initial={{ opacity: 0, y: -3, scale: 0.98 }}
                            animate={{ opacity: 1, y: 0, scale: 1 }}
                            exit={{ opacity: 0, y: -3, scale: 0.98 }}
                            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                            data-no-swipe="true"
                            className="absolute right-0 top-[34px] z-40 w-[184px] overflow-hidden rounded-2xl bg-[#14161a]/92 p-1.5 shadow-[0_12px_32px_rgba(0,0,0,0.48)] ring-1 ring-white/14 backdrop-blur-xl"
                          >
                            <button
                              type="button"
                              onClick={() => void handleAiLaunch()}
                              className="flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-white/90 transition-colors hover:bg-white/12"
                            >
                              <AiProviderIcon
                                provider={preferences.aiProvider}
                                className="h-3.5 w-3.5 text-amber-300"
                              />
                              <span className="truncate">{aiOpenLabel}</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setMenuOpen(false);
                                setEditingPosition(true);
                              }}
                              className="flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-white/90 transition-colors hover:bg-white/12"
                            >
                              <Settings className="h-3.5 w-3.5 text-white/70" />
                              Settings
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setMenuOpen(false);
                                refreshPillBackdrop(true);
                                refreshBackdrop(true);
                              }}
                              className="flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-white/90 transition-colors hover:bg-white/12"
                            >
                              <RefreshCw className="h-3.5 w-3.5 text-white/70" />
                              Refresh Backdrop
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setMenuOpen(false);
                                toggleTheme();
                              }}
                              className="flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-white/90 transition-colors hover:bg-white/12"
                            >
                              {isGlass ? (
                                <Moon className="h-3.5 w-3.5 text-white/70" />
                              ) : (
                                <Droplets className="h-3.5 w-3.5 text-sky-300" />
                              )}
                              {isGlass ? "Obsidian Mode" : "Clear Glass Mode"}
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setMenuOpen(false);
                                if (demoMode) {
                                  setDemoMode(false);
                                  if (isTauriEnv()) {
                                    void ipc.getTodayAgenda().then(setAgenda);
                                    void ipc.getAudioState().then(setAudio);
                                    void ipc.getMediaState().then(setMedia);
                                    void ipc.getWeatherConfig().then((cfg) => {
                                      setWeatherConfig(cfg);
                                      void ipc.getWeather(cfg.active).then(setWeather).catch(() => {});
                                    }).catch(() => {});
                                    void refreshAntigravity(false);
                                  }
                                } else {
                                  setDemoMode(true);
                                  applyDemoData();
                                }
                              }}
                              className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-white/78 transition-colors hover:bg-white/12 hover:text-white"
                            >
                              <span className="flex items-center gap-2.5">
                                <Sparkles className="h-3.5 w-3.5 text-sky-300/80" />
                                {demoMode ? "Exit Demo Mode" : "Demo Mode"}
                              </span>
                              {demoMode && (
                                <span className="rounded-full bg-sky-400/20 px-1.5 py-0.5 text-[9px] font-semibold text-sky-200">
                                  ON
                                </span>
                              )}
                            </button>
                            <div className="my-1 h-[1px] bg-white/10" />
                            <button
                              type="button"
                              onClick={handleQuit}
                              className="flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] font-medium text-rose-300 transition-colors hover:bg-rose-500/18"
                            >
                              <Power className="h-3.5 w-3.5" />
                              Quit
                            </button>
                          </motion.div>
                        )}
                      </AnimatePresence>
                    </div>
                  </div>

                  {/* Click-away backdrop when quick menu is open */}
                  {menuOpen && (
                    <div
                      onClick={() => setMenuOpen(false)}
                      className="absolute inset-0 z-20"
                    />
                  )}

                  {/* Swipeable slide viewport */}
                  <div
                    onPointerDown={handleSlidePointerDown}
                    onPointerUp={handleSlidePointerUp}
                    className="relative min-h-0 flex-1 overflow-hidden"
                  >
                    <AnimatePresence
                      mode="wait"
                      custom={slideDirection}
                      initial={false}
                    >
                      {editingPosition ? (
                        <motion.div
                          key="position-editor"
                          initial={{ opacity: 0, y: 4 }}
                          animate={{ opacity: 1, y: 0 }}
                          exit={{ opacity: 0, y: -4 }}
                          transition={CONTENT_TRANSITION}
                          className="h-full w-full"
                        >
                          <PositionEditor
                            offsets={offsets}
                            displayInfo={displayInfo}
                            preferences={preferences}
                            theme={theme}
                            audio={audio}
                            agenda={agenda}
                            weather={weather}
                            weatherConfig={weatherConfig}
                            powerStatus={powerStatus}
                            hotkeysStatus={hotkeysStatus}
                            updaterStatus={updaterStatus}
                            demoMode={demoMode}
                            onChangeOffsets={handleOffsetChange}
                            onChangePreferences={handlePreferencesChange}
                            onCheckForUpdates={handleCheckForUpdates}
                            onInstallUpdate={handleInstallUpdate}
                            onSkipUpdate={handleSkipUpdate}
                            onToggleWeatherUnit={(u) => void handleToggleWeatherUnit(u)}
                            onOpenCalendar={() => goToSlide("calendar")}
                            onReconnectGoogleForGmail={handleReconnectGoogleForGmail}
                            onOpenExternal={handleOpenExternal}
                            onToggleTheme={toggleTheme}
                            onResetOffsets={handleOffsetReset}
                            onDone={() => setEditingPosition(false)}
                            onReplayOnboarding={handleReplayOnboarding}
                          />
                        </motion.div>
                      ) : (
                        <motion.div
                          key={activeSlide}
                          custom={slideDirection}
                          variants={SLIDE_VARIANTS}
                          initial="enter"
                          animate="center"
                          exit="exit"
                          transition={CONTENT_TRANSITION}
                          className="h-full w-full"
                        >
                          {activeSlide === "home" && (
                            <HomeSlide
                              agenda={agenda}
                              activity={activity}
                              audio={audio}
                              media={media}
                              preferences={preferences}
                              audioLevels={audioLevels}
                              audioPeak={audioPeak}
                              liveAudioActive={liveAudioActive}
                              look={look}
                              reaction={reaction}
                              expressionOverride={demoExpression}
                              disableBlink={Boolean(demoExpression)}
                              bounceKey={bounceKey}
                              albumAccent={effectiveAlbumGlow ? albumAccent : null}
                              volumeBoostActive={volumeBoostActive}
                              volumeMutedActive={volumeMutedActive}
                              pluggedInPulse={pluggedInPulse}
                              lowBattery={isLowBattery}
                              sleepPhase={sleepPhase}
                              wakeKey={wakeKey}
                              onLaunchAi={() => void handleAiLaunch()}
                              onJumpToAntigravity={() => goToSlide("antigravity")}
                              onJumpToMusic={() => goToSlide("music")}
                              onJumpToCalendar={() => goToSlide("calendar")}
                              onJumpToVolume={() => goToSlide("volume")}
                            />
                          )}
                          {activeSlide === "antigravity" && (
                            <AntigravitySlide
                              snapshot={agSnapshot}
                              toolStatus={toolStatus}
                              preferences={preferences}
                              elapsedSecs={activity.geminiElapsedSecs}
                              loading={agLoading}
                              bounceKey={bounceKey}
                              onSelectWorkspace={handleSelectWorkspace}
                              onPickFolder={handlePickFolder}
                              onFocusAntigravity={handleFocusAntigravity}
                              onFocusOrLaunchTool={handleFocusOrLaunchTool}
                              onLaunchAi={() => void handleAiLaunch()}
                              onOpenPreferences={() => setEditingPosition(true)}
                            />
                          )}
                          {activeSlide === "music" && (
                            <MediaSlide
                              track={media}
                              audio={audio}
                              audioLevels={audioLevels}
                              audioActive={liveAudioActive}
                              accentKind={activity.accentKind}
                              isActive={expanded && activeSlide === "music"}
                              demoMode={demoMode}
                              onPlayPause={handlePlayPause}
                              onNext={handleNext}
                              onPrevious={handlePrevious}
                              onSeek={handleSeek}
                              onTickPosition={handleTickPosition}
                            />
                          )}
                          {activeSlide === "weather" && (
                            <WeatherSlide
                              weather={weather}
                              config={weatherConfig}
                              loading={weatherLoading}
                              error={weatherError}
                              onRefresh={() => void refreshWeather(weatherConfig?.active)}
                              onSelectLocation={(loc) => void handleSelectWeatherLocation(loc)}
                              onTogglePin={(loc) => void handleToggleWeatherPin(loc)}
                              onRemovePin={(loc) => void handleRemoveWeatherPin(loc)}
                              onToggleUnit={(u) => void handleToggleWeatherUnit(u)}
                            />
                          )}
                          {activeSlide === "focus" && (
                            <FocusSlide
                              focus={focus}
                              look={look}
                              bounceKey={bounceKey}
                              reaction={reaction}
                              initialShowSummary={demoView === "lockin-summary"}
                              onWaterLogged={handleTaskCompleted}
                              onLockInStart={triggerBounce}
                              onLockInEnd={() => {
                                triggerBounce();
                                triggerReaction("happy");
                              }}
                            />
                          )}
                          {activeSlide === "study" && (
                            <StudySlide
                              focus={focus}
                              preferences={preferences}
                              demoMode={demoMode}
                              onSendToAi={handleAiLaunch}
                            />
                          )}
                          {activeSlide === "tray" && (
                            <TraySlide
                              stage={trayStage}
                              dragFileCount={dragFileCount}
                              dragProximity={dragProximity}
                              stagedFiles={stagedFiles}
                              keptFiles={keptFiles}
                              progressPercent={trayProgressPct}
                              progressPopped={trayProgressPopped}
                              progressLabel={trayProgressLabel}
                              lastSentUrl={lastSentUrl}
                              lastSentBrave={lastSentBrave}
                              browserLabel={lastSentBrowserLabel ?? preferredBrowserLabel}
                              lastSentNames={lastSentNames}
                              error={trayError}
                              agenda={agenda}
                              look={look}
                              phoneSession={phoneSession}
                              phoneMode={phoneMode}
                              phoneStatus={phoneStatus}
                              phoneStatusMessage={phoneStatusMessage}
                              phoneRemainingSecs={phoneRemainingSecs}
                              phoneReceivedFilesCount={phoneReceivedFilesCount}
                              phoneReceivedText={phoneReceivedText}
                              phoneLastReceivedKind={phoneLastReceivedKind}
                              phoneReceivedPaths={phoneReceivedPaths}
                              ffmpegAvailable={ffmpegAvailable}
                              convertBanner={convertBanner}
                              snipBanner={snipBanner}
                              receiveBanner={receiveBanner}
                              onSnip={handleSnip}
                              onConvertFiles={handleConvertFiles}
                              onSaveToDesktop={handleSaveToDesktop}
                              onSaveFilesToDesktop={handleSaveFilesToDesktop}
                              onMailInBrave={handleMailInBrave}
                              onSendToPhone={handleSendToPhone}
                              onReceiveFromPhone={handleReceiveFromPhone}
                              onSwitchPhoneMode={handleSwitchPhoneMode}
                              onOpenReceivedInTray={handleOpenReceivedInTray}
                              onOpenReceivedLink={handleOpenReceivedLink}
                              onTransferPickFile={handleTransferPickFile}
                              onSendClipboardToPhone={handleSendClipboardToPhone}
                              onClosePhoneTransfer={handleClosePhoneTransfer}
                              onKeepStaged={handleKeepStaged}
                              onDismissStaged={handleDismissStaged}
                              onOpenDraftAgain={handleOpenDraftAgain}
                              onDone={handleTrayDone}
                              onReconnectGoogleForGmail={handleReconnectGoogleForGmail}
                              onCancelGoogleSignIn={handleCancelSignIn}
                              onGoToCalendarConnect={() => goToSlide("calendar")}
                              onKeepOverLimit={handleKeepStaged}
                              onRetryLast={() =>
                                handleMailInBrave(
                                  lastMailTargetRef.current.length > 0
                                    ? lastMailTargetRef.current
                                    : stagedFilesRef.current,
                                )
                              }
                              onOpenKeptFile={handleOpenKeptFile}
                              onRevealKeptFile={handleRevealKeptFile}
                              onRemoveKeptFile={handleRemoveKeptFile}
                              onClearKeptFiles={handleClearKeptFiles}
                            />
                          )}
                          {activeSlide === "calendar" && (
                            <CalendarSlide
                              agenda={agenda}
                              loading={calendarLoading}
                              reminders={reminders}
                              onSignIn={handleSignIn}
                              onCancelSignIn={handleCancelSignIn}
                              onDisconnect={handleDisconnect}
                              onSelectWeek={(wk) => void refreshCalendarWeek(wk)}
                              onRefresh={() => void refreshCalendarWeek()}
                              onAddTask={handleAddTask}
                              onToggleTask={handleToggleTask}
                              onTaskCompleted={handleTaskCompleted}
                              onDeleteTask={handleDeleteTask}
                              onOpenExternal={handleOpenExternal}
                            />
                          )}
                          {activeSlide === "volume" && (
                            <VolumeSlide
                              audio={audio}
                              onSetVolume={handleSetVolume}
                              onToggleMute={handleToggleMute}
                              onOpenExternal={handleOpenExternal}
                            />
                          )}
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </motion.div>
      </div>
    </MotionConfig>
  );
}
