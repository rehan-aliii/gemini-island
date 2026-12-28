import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Calendar,
  Check,
  CloudSun,
  Download,
  ExternalLink,
  Keyboard,
  Minus,
  Move,
  Palette,
  Plug,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Volume2,
} from "lucide-react";
import { AI_PROVIDER_OPTIONS } from "./AiProviderIcon";
import { WORKSPACE_TOOL_OPTIONS } from "./WorkspaceToolMeta";
import {
  COLLAPSED_WIDGET_OPTIONS,
  CollapsedMicroWidget,
} from "./CollapsedMicroWidget";
import * as ipc from "../lib/ipc";
import {
  DEFAULT_HOTKEYS_CONFIG,
  DEFAULT_VISUAL_PREFS,
  GLASS_PRESETS,
  ISLAND_GEOMETRY,
  normalizePositionPreset,
  type AppPreferences,
  type AudioSnapshot,
  type CalendarAgenda,
  type DisplayInfo,
  type GlassPreset,
  type HotkeyActionId,
  type HotkeysConfig,
  type HotkeysStatus,
  type IslandTheme,
  type PositionPreset,
  type PowerStatus,
  type PreferredBrowser,
  type UpdaterStatus,
  type WeatherConfig,
  type WeatherData,
  type WeatherUnit,
  type WindowOffsets,
} from "../types";

export type SettingsTab = "general" | "position" | "visuals" | "integrations";

interface PositionEditorProps {
  offsets: WindowOffsets;
  displayInfo: DisplayInfo | null;
  preferences: AppPreferences;
  theme: IslandTheme;
  audio: AudioSnapshot;
  agenda: CalendarAgenda;
  weather: WeatherData | null;
  weatherConfig: WeatherConfig | null;
  powerStatus: PowerStatus;
  hotkeysStatus: HotkeysStatus | null;
  updaterStatus: UpdaterStatus | null;
  demoMode?: boolean;
  onChangeOffsets: (
    marginLeft: number,
    marginBottom: number,
    positionPreset?: PositionPreset,
    marginTop?: number,
  ) => void;
  onChangePreferences: (next: Partial<AppPreferences>) => void;
  onCheckForUpdates?: () => void;
  onInstallUpdate?: () => void;
  onSkipUpdate?: (version: string) => void;
  onToggleWeatherUnit?: (unit: WeatherUnit) => void;
  onOpenCalendar?: () => void;
  onReconnectGoogleForGmail?: () => void;
  onOpenExternal?: (url: string) => void;
  onToggleTheme?: () => void;
  onResetOffsets: () => void;
  onDone: () => void;
  onReplayOnboarding?: () => void;
}

const BROWSER_OPTIONS: Array<{ value: PreferredBrowser; label: string }> = [
  { value: "default", label: "System Default" },
  { value: "brave", label: "Brave" },
  { value: "chrome", label: "Chrome" },
  { value: "edge", label: "Edge" },
  { value: "firefox", label: "Firefox" },
];

const EQ_APO_DOWNLOAD_URL = "https://sourceforge.net/projects/equalizerapo/";

const SETTINGS_TABS: Array<{ id: SettingsTab; label: string; icon: typeof Settings }> = [
  { id: "general", label: "General", icon: SlidersHorizontal },
  { id: "position", label: "Position", icon: Move },
  { id: "visuals", label: "Visuals", icon: Palette },
  { id: "integrations", label: "Integrations", icon: Plug },
];

const GLASS_PRESET_ORDER: GlassPreset[] = ["clear", "smoked", "frosted"];

interface SpotMeta {
  id: PositionPreset;
  label: string;
  hint: string;
  className: string;
  pillClass: string;
}

const SCREEN_SPOTS: SpotMeta[] = [
  {
    id: "top-left",
    label: "Top Left",
    hint: "Expands down · right",
    className: "left-2 top-2",
    pillClass: "h-2.5 w-6",
  },
  {
    id: "top-middle",
    label: "Top Middle",
    hint: "Centered · expands down",
    className: "left-1/2 top-2 -translate-x-1/2",
    pillClass: "h-2.5 w-7",
  },
  {
    id: "top-right",
    label: "Top Right",
    hint: "Expands down · left",
    className: "right-2 top-2",
    pillClass: "h-2.5 w-6",
  },
  {
    id: "left-side",
    label: "Left Side",
    hint: "Expands right",
    className: "left-2 top-1/2 -translate-y-1/2",
    pillClass: "h-5 w-2.5",
  },
  {
    id: "right-side",
    label: "Right Side",
    hint: "Expands left",
    className: "right-2 top-1/2 -translate-y-1/2",
    pillClass: "h-5 w-2.5",
  },
  {
    id: "bottom-left",
    label: "Bottom Left",
    hint: "Taskbar · expands up",
    className: "bottom-[5px] left-2",
    pillClass: "h-2.5 w-6",
  },
  {
    id: "bottom-right",
    label: "Bottom Right",
    hint: "Taskbar · expands up",
    className: "bottom-[5px] right-2",
    pillClass: "h-2.5 w-6",
  },
];

const SPRING_FLUID = {
  type: "spring" as const,
  stiffness: 260,
  damping: 28,
  mass: 0.9,
};

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function MiniToggle({
  checked,
  onChange,
  disabled,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative flex h-4.5 w-8 shrink-0 cursor-pointer items-center rounded-full p-0.5 transition-colors duration-200 disabled:opacity-50 ${
        checked ? "bg-emerald-400/85" : "bg-white/18"
      }`}
    >
      <motion.span
        layout
        transition={SPRING_FLUID}
        className={`h-3.5 w-3.5 rounded-full bg-white shadow ${
          checked ? "translate-x-3.5" : "translate-x-0"
        }`}
      />
    </button>
  );
}

const HOTKEY_ROWS: Array<{
  id: HotkeyActionId;
  field: "togglePill" | "snipTray" | "sendPhone" | "toggleLockin";
  label: string;
}> = [
  { id: "toggle_pill", field: "togglePill", label: "Toggle / Expand Pill" },
  { id: "snip_tray", field: "snipTray", label: "Snip-to-Tray Screenshot" },
  { id: "send_phone", field: "sendPhone", label: "Send Clipboard to Phone" },
  { id: "toggle_lockin", field: "toggleLockin", label: "Start / Pause Lock-In" },
];

function formatKeyEventToShortcut(e: globalThis.KeyboardEvent): string | null {
  const key = e.key;
  if (
    key === "Control" ||
    key === "Alt" ||
    key === "Shift" ||
    key === "Meta"
  ) {
    return null;
  }
  const hasMod = e.ctrlKey || e.altKey || e.shiftKey || e.metaKey;
  if (!hasMod) return null;

  let keyLabel: string | null = null;
  if (key === " ") keyLabel = "Space";
  else if (/^Key([A-Z])$/.test(e.code)) keyLabel = e.code.slice(3);
  else if (/^Digit([0-9])$/.test(e.code)) keyLabel = e.code.slice(5);
  else if (key.length === 1 && /[a-zA-Z0-9]/.test(key)) keyLabel = key.toUpperCase();
  else if (/^F([1-9]|1[0-2])$/i.test(key)) keyLabel = key.toUpperCase();
  else if (key === "ArrowUp") keyLabel = "Up";
  else if (key === "ArrowDown") keyLabel = "Down";
  else if (key === "ArrowLeft") keyLabel = "Left";
  else if (key === "ArrowRight") keyLabel = "Right";
  else if (
    key === "Tab" ||
    key === "Enter" ||
    key === "Backspace" ||
    key === "Insert" ||
    key === "Delete" ||
    key === "Home" ||
    key === "End" ||
    key === "PageUp" ||
    key === "PageDown"
  ) {
    keyLabel = key;
  } else if (["-", "=", "[", "]", "\\", ";", "'", ",", ".", "/", "`"].includes(key)) {
    keyLabel = key;
  } else {
    const codePunct: Record<string, string> = {
      Minus: "-",
      Equal: "=",
      BracketLeft: "[",
      BracketRight: "]",
      Backslash: "\\",
      Semicolon: ";",
      Quote: "'",
      Comma: ",",
      Period: ".",
      Slash: "/",
      Backquote: "`",
    };
    keyLabel = codePunct[e.code] ?? null;
  }
  if (!keyLabel) return null;

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Win");
  parts.push(keyLabel);
  return parts.join("+");
}

function formatShortcutDisplay(shortcut: string): string {
  return shortcut.replace(/\+/g, " + ");
}

export function PositionEditor({
  offsets,
  displayInfo,
  preferences,
  theme,
  audio,
  agenda,
  weather,
  weatherConfig,
  powerStatus,
  hotkeysStatus,
  updaterStatus,
  demoMode = false,
  onChangeOffsets,
  onChangePreferences,
  onCheckForUpdates,
  onInstallUpdate,
  onSkipUpdate,
  onToggleWeatherUnit,
  onOpenCalendar,
  onReconnectGoogleForGmail,
  onOpenExternal,
  onToggleTheme,
  onResetOffsets,
  onDone,
  onReplayOnboarding,
}: PositionEditorProps) {
  const [tab, setTab] = useState<SettingsTab>("general");
  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [capturingAction, setCapturingAction] = useState<HotkeyActionId | null>(null);
  const [previewNow, setPreviewNow] = useState(() => Date.now());

  const hotkeys: HotkeysConfig = preferences.hotkeys ?? DEFAULT_HOTKEYS_CONFIG;

  useEffect(() => {
    if (tab !== "visuals") return;
    setPreviewNow(Date.now());
  }, [tab, preferences.collapsedWidget]);

  useEffect(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc.setHotkeysCapturing(capturingAction !== null).catch(() => {});
  }, [capturingAction, demoMode]);

  useEffect(() => {
    return () => {
      if (isTauriEnv() && !demoMode) {
        void ipc.setHotkeysCapturing(false).catch(() => {});
      }
    };
  }, [demoMode]);

  useEffect(() => {
    if (!capturingAction) return;
    const row = HOTKEY_ROWS.find((r) => r.id === capturingAction);
    if (!row) return;

    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      if (e.key === "Escape") {
        setCapturingAction(null);
        return;
      }
      const nextShortcut = formatKeyEventToShortcut(e);
      if (!nextShortcut) return;
      const cur = preferences.hotkeys ?? DEFAULT_HOTKEYS_CONFIG;
      onChangePreferences({
        hotkeys: {
          ...cur,
          [row.field]: {
            ...cur[row.field],
            shortcut: nextShortcut,
            enabled: true,
          },
        },
      });
      setCapturingAction(null);
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [capturingAction, preferences.hotkeys, onChangePreferences]);

  useEffect(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc
      .getAutostartEnabled()
      .then(setAutostart)
      .catch(() => {});
  }, [demoMode]);

  const handleToggleAutostart = async (next: boolean) => {
    if (autostartBusy) return;
    setAutostart(next);
    if (!isTauriEnv() || demoMode) return;
    setAutostartBusy(true);
    try {
      const saved = await ipc.setAutostartEnabled(next);
      setAutostart(saved);
    } catch {
      setAutostart(!next);
    } finally {
      setAutostartBusy(false);
    }
  };

  const clamp = (val: number, min: number, max: number) =>
    Math.max(min, Math.min(max, val));

  const preset = normalizePositionPreset(offsets.positionPreset);
  const activeSpot =
    SCREEN_SPOTS.find((s) => s.id === preset) ?? SCREEN_SPOTS[5];
  const dpiPct = displayInfo ? Math.round(displayInfo.dpiScale * 100) : null;
  const taskbarH = displayInfo?.taskbarHeightPx ?? 48;
  const marginTop = offsets.marginTop ?? 8;

  const isTop =
    preset === "top-left" || preset === "top-middle" || preset === "top-right";
  const isSide = preset === "left-side" || preset === "right-side";
  const isBottom = preset === "bottom-left" || preset === "bottom-right";
  const isRight =
    preset === "bottom-right" ||
    preset === "top-right" ||
    preset === "right-side";
  const isCenterH = preset === "top-middle";

  const maxBottomOffset = Math.max(0, taskbarH - ISLAND_GEOMETRY.pillHeight);
  const displayedBottom = clamp(offsets.marginBottom, 0, maxBottomOffset);
  const horizLabel = isRight ? "Right edge" : "Left edge";

  const activePresetSpec = GLASS_PRESETS[preferences.glassPreset] ?? GLASS_PRESETS.clear;
  const isVisualCustomized =
    preferences.glassPreset !== DEFAULT_VISUAL_PREFS.glassPreset ||
    preferences.blurStrength !== DEFAULT_VISUAL_PREFS.blurStrength ||
    preferences.glassOpacity !== DEFAULT_VISUAL_PREFS.glassOpacity ||
    preferences.cursorSheenEnabled !== DEFAULT_VISUAL_PREFS.cursorSheenEnabled ||
    preferences.adaptiveAlbumGlow !== DEFAULT_VISUAL_PREFS.adaptiveAlbumGlow ||
    preferences.idleSleepEnabled !== DEFAULT_VISUAL_PREFS.idleSleepEnabled ||
    preferences.collapsedWidget !== DEFAULT_VISUAL_PREFS.collapsedWidget;

  const handleSelectGlassPreset = (presetId: GlassPreset) => {
    const spec = GLASS_PRESETS[presetId];
    onChangePreferences({
      glassPreset: presetId,
      blurStrength: spec.defaultBlur,
      glassOpacity: spec.defaultOpacity,
    });
  };

  const handleResetVisuals = () => {
    onChangePreferences({
      glassPreset: DEFAULT_VISUAL_PREFS.glassPreset,
      blurStrength: DEFAULT_VISUAL_PREFS.blurStrength,
      glassOpacity: DEFAULT_VISUAL_PREFS.glassOpacity,
      cursorSheenEnabled: DEFAULT_VISUAL_PREFS.cursorSheenEnabled,
      adaptiveAlbumGlow: DEFAULT_VISUAL_PREFS.adaptiveAlbumGlow,
      idleSleepEnabled: DEFAULT_VISUAL_PREFS.idleSleepEnabled,
      collapsedWidget: DEFAULT_VISUAL_PREFS.collapsedWidget,
    });
  };

  const unit: WeatherUnit = weatherConfig?.unit === "C" ? "C" : "F";
  const isGlass = theme === "glass";

  return (
    <div
      className="flex h-full flex-col gap-2 px-4 pb-2.5 pt-0.5"
      data-no-swipe="true"
    >
      {/* Header: Settings + Compact Segmented Sub-tabs + Done */}
      <div className="flex shrink-0 items-center justify-between gap-2 rounded-2xl bg-black/22 px-2.5 py-1 ring-1 ring-white/10">
        <div className="flex shrink-0 items-center gap-1.5">
          <div className="flex h-6 w-6 items-center justify-center rounded-lg bg-white/12 text-white/90">
            <Settings className="h-3.5 w-3.5" />
          </div>
          <h3 className="text-[12px] font-semibold tracking-[-0.02em] text-white/96">
            Settings
          </h3>
        </div>

        {/* Segmented Sub-tabs */}
        <div
          role="tablist"
          aria-label="Settings sections"
          className="flex items-center gap-0.5 rounded-full bg-white/[0.06] p-0.5 ring-1 ring-white/[0.08]"
        >
          {SETTINGS_TABS.map((t) => {
            const Icon = t.icon;
            const active = tab === t.id;
            return (
              <motion.button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={active}
                whileTap={{ scale: 0.975 }}
                transition={SPRING_FLUID}
                onClick={() => {
                  setCapturingAction(null);
                  setTab(t.id);
                }}
                className={`relative flex h-[22px] cursor-pointer items-center gap-1 rounded-full px-2 text-[9.5px] font-medium transition-colors ${
                  active ? "text-white" : "text-white/56 hover:text-white/88"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="settingsSubTabPill"
                    transition={SPRING_FLUID}
                    className="absolute inset-0 rounded-full bg-white/[0.17] shadow-[inset_0_1px_0_rgba(255,255,255,0.22)]"
                  />
                )}
                <Icon className="relative h-2.5 w-2.5 shrink-0" />
                <span className="relative whitespace-nowrap">{t.label}</span>
              </motion.button>
            );
          })}
        </div>

        <motion.button
          type="button"
          whileTap={{ scale: 0.975 }}
          transition={SPRING_FLUID}
          onClick={onDone}
          className="shrink-0 cursor-pointer rounded-xl bg-white px-2.5 py-1 text-[10px] font-semibold text-[#0c0d12] transition-opacity hover:opacity-92"
        >
          Done
        </motion.button>
      </div>

      {/* Sub-tab Body */}
      <div className="relative min-h-0 flex-1 overflow-hidden">
        <AnimatePresence mode="wait" initial={false}>
          {tab === "general" && (
            <motion.div
              key="tab-general"
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
              data-scrollable="true"
              className="island-scroll grid h-full grid-cols-2 gap-2 overflow-y-auto pr-0.5"
            >
              {/* Left Column: AI Assistant & Coding Tab */}
              <div className="flex flex-col gap-1.5">
                <div className="rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <div className="mb-1 flex items-center justify-between">
                    <span className="text-[10px] font-semibold text-white/85">
                      AI Assistant
                    </span>
                    <span className="text-[8.5px] text-white/40">Zero APIs</span>
                  </div>
                  <div className="grid grid-cols-3 gap-1">
                    {AI_PROVIDER_OPTIONS.map((opt) => {
                      const active = preferences.aiProvider === opt.id;
                      return (
                        <motion.button
                          key={opt.id}
                          type="button"
                          whileTap={{ scale: 0.975 }}
                          onClick={() => onChangePreferences({ aiProvider: opt.id })}
                          className={`cursor-pointer truncate rounded-lg px-1.5 py-[3px] text-[9.5px] font-medium transition-colors ${
                            active
                              ? "bg-white font-semibold text-[#0c0d12]"
                              : "bg-white/[0.07] text-white/72 hover:bg-white/[0.14] hover:text-white"
                          }`}
                        >
                          {opt.shortLabel}
                        </motion.button>
                      );
                    })}
                  </div>
                  {preferences.aiProvider === "custom" && (
                    <div className="mt-1.5 flex flex-col gap-1">
                      <input
                        type="text"
                        value={preferences.customAiName}
                        onChange={(e) =>
                          onChangePreferences({ customAiName: e.target.value })
                        }
                        placeholder="Name (e.g. DeepSeek, Copilot)"
                        className="h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[9.5px] text-white placeholder:text-white/36 outline-none focus:bg-white/[0.13]"
                      />
                      <input
                        type="text"
                        value={preferences.customAiUrl}
                        onChange={(e) =>
                          onChangePreferences({ customAiUrl: e.target.value })
                        }
                        placeholder="https://… (optional {q} placeholder)"
                        className="h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[9.5px] text-white placeholder:text-white/36 outline-none focus:bg-white/[0.13]"
                      />
                    </div>
                  )}
                </div>

                <div className="rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <div className="mb-1 flex items-center justify-between">
                    <span className="text-[10px] font-semibold text-white/85">
                      Coding / Agent Tab
                    </span>
                    <span className="text-[8.5px] text-white/40">
                      {preferences.workspaceTool === "hidden" ? "Tab off" : "Zero APIs"}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {WORKSPACE_TOOL_OPTIONS.map((opt) => {
                      const active = preferences.workspaceTool === opt.id;
                      return (
                        <motion.button
                          key={opt.id}
                          type="button"
                          whileTap={{ scale: 0.975 }}
                          onClick={() =>
                            onChangePreferences({
                              workspaceTool: opt.id,
                              showAntigravityTab: opt.id !== "hidden",
                            })
                          }
                          className={`cursor-pointer rounded-lg px-2 py-[3px] text-[9.5px] font-medium transition-colors ${
                            active
                              ? opt.id === "hidden"
                                ? "bg-rose-400/90 font-semibold text-[#19080c]"
                                : "bg-white font-semibold text-[#0c0d12]"
                              : "bg-white/[0.07] text-white/72 hover:bg-white/[0.14] hover:text-white"
                          }`}
                        >
                          {opt.id === "hidden" ? "Hide Tab" : opt.shortLabel}
                        </motion.button>
                      );
                    })}
                  </div>
                  {preferences.workspaceTool === "custom" && (
                    <div className="mt-1.5 flex flex-col gap-1">
                      <input
                        type="text"
                        value={preferences.customToolName}
                        onChange={(e) =>
                          onChangePreferences({ customToolName: e.target.value })
                        }
                        placeholder="App name (e.g. Zed, WebStorm)"
                        className="h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[9.5px] text-white placeholder:text-white/36 outline-none focus:bg-white/[0.13]"
                      />
                      <input
                        type="text"
                        value={preferences.customToolTarget}
                        onChange={(e) =>
                          onChangePreferences({ customToolTarget: e.target.value })
                        }
                        placeholder="C:\path\to\app.exe or https://…"
                        className="h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[9.5px] text-white placeholder:text-white/36 outline-none focus:bg-white/[0.13]"
                      />
                    </div>
                  )}
                </div>
              </div>

              {/* Right Column: Startup, Fullscreen Auto-Hide, Browser, Weather & Replay Tour */}
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center justify-between rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <div className="flex flex-col">
                    <span className="text-[10px] font-semibold text-white/85">
                      Start with Windows
                    </span>
                    <span className="text-[8.5px] text-white/44">
                      Launch quietly at sign-in
                    </span>
                  </div>
                  <MiniToggle
                    checked={autostart}
                    disabled={autostartBusy}
                    label="Start with Windows"
                    onChange={(next) => void handleToggleAutostart(next)}
                  />
                </div>

                <div className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <div className="flex min-w-0 flex-col">
                    <span className="text-[10px] font-semibold leading-tight text-white/85">
                      Auto-hide in fullscreen games &amp; videos
                    </span>
                    <span className="text-[8.5px] text-white/44">
                      Pauses backdrop capture for ~0% overhead
                    </span>
                  </div>
                  <MiniToggle
                    checked={preferences.fullscreenAutoHide}
                    label="Auto-hide in fullscreen games and videos"
                    onChange={(next) =>
                      onChangePreferences({ fullscreenAutoHide: next })
                    }
                  />
                </div>

                <label className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <span className="text-[10px] font-semibold text-white/85">
                    Browser (AI &amp; Gmail)
                  </span>
                  <select
                    value={preferences.preferredBrowser}
                    onChange={(e) =>
                      onChangePreferences({
                        preferredBrowser: e.target.value as PreferredBrowser,
                      })
                    }
                    className="cursor-pointer rounded-lg bg-white/[0.10] px-2 py-0.5 text-[10px] font-medium text-white outline-none hover:bg-white/[0.16] [color-scheme:dark]"
                  >
                    {BROWSER_OPTIONS.map((opt) => (
                      <option
                        key={opt.value}
                        value={opt.value}
                        className="bg-[#181a20] text-white"
                      >
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </label>

                <div className="flex items-center justify-between rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
                  <span className="flex items-center gap-1.5 text-[10px] font-semibold text-white/85">
                    <CloudSun className="h-3.5 w-3.5 text-white/60" />
                    Weather Unit
                  </span>
                  <div className="flex items-center rounded-full bg-white/[0.08] p-0.5">
                    {(["F", "C"] as const).map((u) => (
                      <button
                        key={u}
                        type="button"
                        onClick={() => onToggleWeatherUnit?.(u)}
                        className={`cursor-pointer rounded-full px-2.5 py-0.5 text-[9.5px] font-semibold transition-colors ${
                          unit === u
                            ? "bg-white text-[#0c0d12]"
                            : "text-white/58 hover:text-white"
                        }`}
                      >
                        °{u}
                      </button>
                    ))}
                  </div>
                </div>

                {onReplayOnboarding && (
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.975 }}
                    onClick={onReplayOnboarding}
                    className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-2xl bg-white/[0.07] py-1.5 text-[10px] font-medium text-white/80 ring-1 ring-white/[0.09] transition-colors hover:bg-white/[0.13] hover:text-white"
                  >
                    <Sparkles className="h-3 w-3 text-white/65" />
                    Replay Welcome Tour
                  </motion.button>
                )}
              </div>

              {/* Full-width Keyboard Shortcuts Card */}
              <div className="col-span-2 mb-1 flex flex-col gap-1.5 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <Keyboard className="h-3.5 w-3.5 text-white/70" />
                    <div className="flex flex-col">
                      <span className="text-[10.5px] font-semibold text-white/90">
                        Keyboard Shortcuts
                      </span>
                      <span className="text-[8.5px] text-white/44">
                        Enable Global Hotkeys · Auto-paused in fullscreen
                      </span>
                    </div>
                  </div>
                  <MiniToggle
                    checked={hotkeys.enabled}
                    label="Enable Global Hotkeys"
                    onChange={(next) => {
                      if (!next) setCapturingAction(null);
                      onChangePreferences({
                        hotkeys: {
                          ...hotkeys,
                          enabled: next,
                        },
                      });
                    }}
                  />
                </div>

                <div
                  className={`flex flex-col gap-1 transition-opacity ${
                    hotkeys.enabled ? "opacity-100" : "opacity-55"
                  }`}
                >
                  {HOTKEY_ROWS.map((row) => {
                    const actionCfg = hotkeys[row.field];
                    const status = hotkeysStatus?.actions?.[row.id];
                    const isCapturing = capturingAction === row.id;
                    const hasConflict = Boolean(
                      hotkeys.enabled &&
                        actionCfg.enabled &&
                        !isCapturing &&
                        status?.conflict,
                    );
                    return (
                      <div
                        key={row.id}
                        className="flex items-center justify-between gap-2 rounded-xl bg-white/[0.045] px-2.5 py-1 ring-1 ring-white/[0.06]"
                      >
                        <div className="flex min-w-0 flex-col">
                          <span className="truncate text-[9.5px] font-medium text-white/88">
                            {row.label}
                          </span>
                          {hasConflict && (
                            <span className="text-[8px] font-medium text-amber-200/85">
                              {status?.error ?? "In use — click to change"}
                            </span>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-2">
                          <button
                            type="button"
                            onClick={() =>
                              setCapturingAction((cur) =>
                                cur === row.id ? null : row.id,
                              )
                            }
                            title="Click to rebind shortcut (Esc cancels)"
                            className={`cursor-pointer rounded-md px-2 py-0.5 font-mono text-[9px] font-medium transition-colors ${
                              isCapturing
                                ? "bg-sky-400/25 text-sky-100 ring-1 ring-sky-300/60"
                                : hasConflict
                                  ? "bg-amber-400/18 text-amber-100 ring-1 ring-amber-300/45 hover:bg-amber-400/25"
                                  : "bg-white/[0.10] text-white/86 ring-1 ring-white/[0.12] hover:bg-white/[0.18]"
                            }`}
                          >
                            {isCapturing
                              ? "Press keys..."
                              : formatShortcutDisplay(actionCfg.shortcut)}
                          </button>
                          <MiniToggle
                            checked={actionCfg.enabled}
                            label={`Enable ${row.label} hotkey`}
                            onChange={(next) =>
                              onChangePreferences({
                                hotkeys: {
                                  ...hotkeys,
                                  [row.field]: {
                                    ...actionCfg,
                                    enabled: next,
                                  },
                                },
                              })
                            }
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Full-width App Updates Card */}
              <div className="col-span-2 mb-1 flex flex-col gap-1.5 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <Download className="h-3.5 w-3.5 shrink-0 text-white/70" />
                    <div className="flex min-w-0 flex-col">
                      <div className="flex items-center gap-1.5">
                        <span className="text-[10.5px] font-semibold text-white/90">
                          App Updates
                        </span>
                        <span className="tabular-nums rounded-full bg-white/[0.08] px-1.5 py-[1px] font-mono text-[8.5px] font-medium text-white/68">
                          v{updaterStatus?.currentVersion ?? "2.0.0"}
                        </span>
                        {updaterStatus?.installMode && (
                          <span className="rounded-full bg-white/[0.06] px-1.5 py-[1px] text-[8px] font-medium capitalize text-white/46">
                            {updaterStatus.installMode}
                          </span>
                        )}
                        {(updaterStatus?.state === "available" ||
                          updaterStatus?.state === "downloading" ||
                          updaterStatus?.state === "verifying" ||
                          updaterStatus?.state === "installing") && (
                          <span className="rounded-full bg-emerald-400/20 px-1.5 py-[1px] text-[8px] font-semibold text-emerald-200 ring-1 ring-emerald-300/35">
                            Update Ready
                          </span>
                        )}
                      </div>
                      <span className="text-[8.5px] text-white/44">
                        Check for updates automatically
                      </span>
                    </div>
                  </div>
                  <MiniToggle
                    checked={preferences.autoCheckUpdates}
                    label="Check for updates automatically"
                    onChange={(next) =>
                      onChangePreferences({ autoCheckUpdates: next })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 rounded-xl bg-white/[0.045] px-2.5 py-1.5 ring-1 ring-white/[0.06]">
                  <span
                    className={`truncate text-[9.5px] font-medium ${
                      updaterStatus?.state === "available"
                        ? "text-emerald-200"
                        : updaterStatus?.state === "error"
                          ? "text-amber-200/90"
                          : "text-white/74"
                    }`}
                  >
                    {updaterStatus?.state === "checking"
                      ? "Checking..."
                      : updaterStatus?.state === "downloading"
                        ? `Downloading v${updaterStatus.availableVersion ?? ""} · ${updaterStatus.progressPercent}%`
                        : updaterStatus?.state === "verifying"
                          ? updaterStatus.statusMessage ?? "Verifying checksum..."
                          : updaterStatus?.state === "installing"
                            ? updaterStatus.statusMessage ?? "Applying update..."
                            : updaterStatus?.state === "available"
                              ? updaterStatus.statusMessage ??
                                `Update available: v${updaterStatus.availableVersion ?? ""}`
                              : updaterStatus?.state === "error"
                                ? updaterStatus.errorMessage ?? "Unable to check right now"
                                : updaterStatus?.statusMessage ??
                                  `Up to date (v${updaterStatus?.currentVersion ?? "2.0.0"})`}
                  </span>

                  <div className="flex shrink-0 items-center gap-1.5">
                    {updaterStatus?.state === "available" &&
                      updaterStatus.availableVersion && (
                        <>
                          <button
                            type="button"
                            onClick={() => onInstallUpdate?.()}
                            className="cursor-pointer rounded-md bg-white px-2.5 py-0.5 text-[9.5px] font-semibold text-[#0c0d12] transition-opacity hover:opacity-90"
                          >
                            Update
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              onSkipUpdate?.(updaterStatus.availableVersion!)
                            }
                            className="cursor-pointer rounded-md bg-white/[0.08] px-2 py-0.5 text-[9px] font-medium text-white/72 transition-colors hover:bg-white/[0.15] hover:text-white"
                          >
                            Skip
                          </button>
                        </>
                      )}
                    {updaterStatus?.state !== "available" && (
                      <button
                        type="button"
                        disabled={
                          !onCheckForUpdates ||
                          updaterStatus?.state === "checking" ||
                          updaterStatus?.state === "downloading" ||
                          updaterStatus?.state === "verifying" ||
                          updaterStatus?.state === "installing"
                        }
                        onClick={() => onCheckForUpdates?.()}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-md bg-white/[0.10] px-2 py-0.5 text-[9.5px] font-medium text-white/88 ring-1 ring-white/[0.12] transition-colors hover:bg-white/[0.18] disabled:cursor-default disabled:opacity-55"
                      >
                        <RefreshCw
                          className={`h-2.5 w-2.5 ${
                            updaterStatus?.state === "checking" ? "animate-spin" : ""
                          }`}
                        />
                        Check Now
                      </button>
                    )}
                  </div>
                </div>

                {(updaterStatus?.state === "downloading" ||
                  updaterStatus?.state === "verifying" ||
                  updaterStatus?.state === "installing") && (
                  <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
                    <div
                      className="h-full rounded-full bg-emerald-300/90 transition-all duration-150"
                      style={{
                        width: `${Math.max(4, Math.min(100, updaterStatus.progressPercent))}%`,
                      }}
                    />
                  </div>
                )}
              </div>
            </motion.div>
          )}

          {tab === "position" && (
            <motion.div
              key="tab-position"
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
              className="grid h-full grid-cols-[1fr_1fr] gap-2"
            >
              {/* Left: Visual 7-spot Screen Position Mini-Monitor */}
              <div className="flex min-h-0 flex-col justify-between gap-1.5 rounded-2xl bg-black/22 px-2.5 py-2 ring-1 ring-white/10">
                <div className="flex items-center justify-between">
                  <span className="text-[10px] font-semibold text-white/85">
                    Screen Placement
                  </span>
                  <span className="text-[9px] font-medium text-white/44">
                    {activeSpot.label}
                  </span>
                </div>

                <div className="flex flex-1 flex-col items-center justify-center gap-1">
                  <div className="relative h-[108px] w-full overflow-hidden rounded-xl bg-gradient-to-br from-white/[0.09] via-white/[0.03] to-black/40 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)] ring-1 ring-white/16">
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-x-0 bottom-0 h-[17px] border-t border-white/[0.09] bg-white/[0.07]"
                    />
                    <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pb-2">
                      <span className="text-[10.5px] font-semibold tracking-[-0.01em] text-white/86">
                        {activeSpot.label}
                      </span>
                      <span className="text-[8.5px] text-white/45">
                        {activeSpot.hint}
                      </span>
                    </div>

                    {SCREEN_SPOTS.map((spot) => {
                      const selected = spot.id === preset;
                      return (
                        <button
                          key={spot.id}
                          type="button"
                          aria-label={`Place pill at ${spot.label}`}
                          aria-pressed={selected}
                          title={spot.label}
                          onClick={() =>
                            onChangeOffsets(
                              offsets.marginLeft,
                              offsets.marginBottom,
                              spot.id,
                              marginTop,
                            )
                          }
                          className={`group absolute flex cursor-pointer items-center justify-center p-1 transition-transform hover:scale-110 active:scale-95 ${spot.className}`}
                        >
                          <span
                            className={`block rounded-full transition-all duration-200 ${spot.pillClass} ${
                              selected
                                ? "bg-white shadow-[0_0_12px_rgba(255,255,255,0.75)] ring-2 ring-white/45"
                                : "bg-white/[0.20] ring-1 ring-white/18 group-hover:bg-white/[0.52]"
                            }`}
                          />
                        </button>
                      );
                    })}
                  </div>
                  <div aria-hidden="true" className="flex flex-col items-center opacity-45">
                    <div className="h-[3px] w-6 rounded-b-sm bg-white/25" />
                    <div className="h-[2px] w-12 rounded-full bg-white/22" />
                  </div>
                </div>
              </div>

              {/* Right: Fine-tune Edge Offsets + Display Info */}
              <div className="flex flex-col justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2.5 ring-1 ring-white/10">
                <div className="flex items-center justify-between">
                  <span className="text-[10px] font-semibold text-white/85">
                    Fine Offsets
                  </span>
                  <button
                    type="button"
                    onClick={onResetOffsets}
                    className="flex cursor-pointer items-center gap-1 rounded-full bg-white/[0.08] px-2 py-0.5 text-[9px] font-medium text-white/75 transition-colors hover:bg-white/[0.16] hover:text-white"
                  >
                    <RotateCcw className="h-2.5 w-2.5" />
                    Reset
                  </button>
                </div>

                <div className="flex flex-col gap-3">
                  <div className="flex flex-col gap-1.5">
                    <div className="flex items-center justify-between text-[10px]">
                      <span className="font-medium text-white/74">
                        {isCenterH ? "Horizontal" : horizLabel}
                      </span>
                      {isCenterH ? (
                        <span className="text-[9.5px] font-medium text-white/45">
                          Centered
                        </span>
                      ) : (
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                clamp(offsets.marginLeft - 1, 0, 200),
                                offsets.marginBottom,
                                preset,
                                marginTop,
                              )
                            }
                            aria-label="Decrease horizontal margin"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Minus className="h-2.5 w-2.5" />
                          </button>
                          <span className="tabular-nums w-8 text-center font-semibold text-white/95">
                            {offsets.marginLeft}px
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                clamp(offsets.marginLeft + 1, 0, 200),
                                offsets.marginBottom,
                                preset,
                                marginTop,
                              )
                            }
                            aria-label="Increase horizontal margin"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Plus className="h-2.5 w-2.5" />
                          </button>
                        </div>
                      )}
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={160}
                      disabled={isCenterH}
                      value={isCenterH ? 80 : Math.min(160, offsets.marginLeft)}
                      onChange={(e) =>
                        onChangeOffsets(
                          Number(e.target.value),
                          offsets.marginBottom,
                          preset,
                          marginTop,
                        )
                      }
                      className={`h-1.5 w-full appearance-none rounded-full bg-white/18 accent-white ${
                        isCenterH ? "cursor-default opacity-35" : "cursor-pointer"
                      }`}
                    />
                  </div>

                  <div className="flex flex-col gap-1.5">
                    <div className="flex items-center justify-between text-[10px]">
                      <span className="font-medium text-white/74">
                        {isTop ? "Top edge" : isBottom ? "Taskbar offset" : "Vertical"}
                      </span>
                      {isSide ? (
                        <span className="text-[9.5px] font-medium text-white/45">
                          Centered
                        </span>
                      ) : isTop ? (
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                offsets.marginLeft,
                                offsets.marginBottom,
                                preset,
                                clamp(marginTop - 1, 0, 120),
                              )
                            }
                            aria-label="Decrease top margin"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Minus className="h-2.5 w-2.5" />
                          </button>
                          <span className="tabular-nums w-8 text-center font-semibold text-white/95">
                            {marginTop}px
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                offsets.marginLeft,
                                offsets.marginBottom,
                                preset,
                                clamp(marginTop + 1, 0, 120),
                              )
                            }
                            aria-label="Increase top margin"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Plus className="h-2.5 w-2.5" />
                          </button>
                        </div>
                      ) : (
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                offsets.marginLeft,
                                clamp(displayedBottom - 1, 0, maxBottomOffset),
                                preset,
                                marginTop,
                              )
                            }
                            aria-label="Decrease bottom offset"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Minus className="h-2.5 w-2.5" />
                          </button>
                          <span className="tabular-nums w-8 text-center font-semibold text-white/95">
                            {displayedBottom}px
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              onChangeOffsets(
                                offsets.marginLeft,
                                clamp(displayedBottom + 1, 0, maxBottomOffset),
                                preset,
                                marginTop,
                              )
                            }
                            aria-label="Increase bottom offset"
                            className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                          >
                            <Plus className="h-2.5 w-2.5" />
                          </button>
                        </div>
                      )}
                    </div>
                    {isTop ? (
                      <input
                        type="range"
                        min={0}
                        max={80}
                        value={Math.min(80, marginTop)}
                        onChange={(e) =>
                          onChangeOffsets(
                            offsets.marginLeft,
                            offsets.marginBottom,
                            preset,
                            Number(e.target.value),
                          )
                        }
                        className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/18 accent-white"
                      />
                    ) : (
                      <input
                        type="range"
                        min={0}
                        max={Math.max(1, maxBottomOffset)}
                        disabled={isSide || maxBottomOffset === 0}
                        value={isSide ? Math.round(Math.max(1, maxBottomOffset) / 2) : displayedBottom}
                        onChange={(e) =>
                          onChangeOffsets(
                            offsets.marginLeft,
                            Number(e.target.value),
                            preset,
                            marginTop,
                          )
                        }
                        className={`h-1.5 w-full appearance-none rounded-full bg-white/18 accent-white ${
                          isSide || maxBottomOffset === 0
                            ? "cursor-default opacity-35"
                            : "cursor-pointer"
                        }`}
                      />
                    )}
                  </div>
                </div>

                <div className="rounded-xl bg-white/[0.05] px-2.5 py-1.5 text-[9.5px] text-white/50">
                  {displayInfo
                    ? `Anchor locked to rcMonitor · Taskbar ${taskbarH}px · ${dpiPct}% DPI`
                    : "Anchor locked to primary monitor rcMonitor"}
                </div>
              </div>
            </motion.div>
          )}

          {tab === "visuals" && (
            <motion.div
              key="tab-visuals"
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
              data-scrollable="true"
              className="island-scroll flex h-full flex-col gap-2 overflow-y-auto pr-0.5"
            >
              {/* Top: Full-width Collapsed Pill Widget selector with instant live preview */}
              <div className="flex shrink-0 flex-col gap-1.5 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex flex-col">
                    <span className="text-[10px] font-semibold text-white/88">
                      Collapsed Pill Widget
                    </span>
                    <span className="text-[8.5px] text-white/44">
                      Shown neatly beside eyes when idle
                    </span>
                  </div>
                  {/* Tiny live pill preview */}
                  <div
                    aria-hidden="true"
                    className="flex h-[24px] items-center gap-1.5 rounded-full border border-white/22 bg-white/[0.08] px-2.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                  >
                    <span className="flex items-center gap-[3px]">
                      <span className="h-[8px] w-[3.5px] rounded-full bg-white/92" />
                      <span className="h-[8px] w-[3.5px] rounded-full bg-white/92" />
                    </span>
                    {preferences.collapsedWidget !== "none" && (
                      <CollapsedMicroWidget
                        mode={preferences.collapsedWidget}
                        weather={weather}
                        weatherConfig={weatherConfig}
                        agenda={agenda}
                        powerStatus={powerStatus}
                        nowMs={previewNow}
                        preview
                      />
                    )}
                  </div>
                </div>
                <div className="grid grid-cols-5 gap-1">
                  {COLLAPSED_WIDGET_OPTIONS.map((opt) => {
                    const active = preferences.collapsedWidget === opt.id;
                    return (
                      <motion.button
                        key={opt.id}
                        type="button"
                        whileTap={{ scale: 0.96 }}
                        transition={SPRING_FLUID}
                        onClick={() =>
                          onChangePreferences({ collapsedWidget: opt.id })
                        }
                        title={opt.label}
                        className={`cursor-pointer truncate rounded-lg px-1.5 py-[4px] text-[9px] font-medium transition-colors ${
                          active
                            ? "bg-white font-semibold text-[#0c0d12]"
                            : "bg-white/[0.07] text-white/74 hover:bg-white/[0.14] hover:text-white"
                        }`}
                      >
                        {opt.shortLabel}
                      </motion.button>
                    );
                  })}
                </div>
              </div>

              <div className="grid shrink-0 grid-cols-[1.08fr_0.92fr] gap-2 pb-1">
              {/* Left: Glass Presets + Fine-tune Blur / Opacity Sliders */}
              <div className="flex flex-col justify-between rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                <div className="flex items-center justify-between">
                  <span className="text-[10px] font-semibold text-white/86">
                    Glass Appearance
                  </span>
                  <div className="flex items-center gap-2">
                    {!isGlass && onToggleTheme && (
                      <button
                        type="button"
                        onClick={onToggleTheme}
                        className="cursor-pointer text-[9px] font-medium text-sky-300 hover:text-sky-200"
                      >
                        Switch to Glass
                      </button>
                    )}
                    {isVisualCustomized && (
                      <button
                        type="button"
                        onClick={handleResetVisuals}
                        className="cursor-pointer text-[9px] font-medium text-white/48 underline decoration-white/25 underline-offset-2 transition-colors hover:text-white/88"
                      >
                        Reset
                      </button>
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-1.5">
                  {GLASS_PRESET_ORDER.map((id) => {
                    const spec = GLASS_PRESETS[id];
                    const selected = preferences.glassPreset === id;
                    return (
                      <motion.button
                        key={id}
                        type="button"
                        whileTap={{ scale: 0.975 }}
                        transition={SPRING_FLUID}
                        onClick={() => handleSelectGlassPreset(id)}
                        className={`flex cursor-pointer flex-col items-start gap-1 rounded-xl p-1.5 text-left transition-all ${
                          selected
                            ? "bg-white/[0.18] ring-1 ring-white/55 shadow-[0_0_12px_rgba(255,255,255,0.08)]"
                            : "bg-white/[0.05] ring-1 ring-white/[0.09] hover:bg-white/[0.11]"
                        }`}
                      >
                        {/* Tiny visual swatch preview */}
                        <div
                          className="relative h-5 w-full overflow-hidden rounded-md"
                          style={{
                            backgroundColor: `rgba(${spec.baseRgb}, ${spec.defaultOpacity / 100})`,
                            border: `1px solid ${spec.rimBorder}`,
                            backgroundImage:
                              id === "clear"
                                ? "linear-gradient(135deg, rgba(255,255,255,0.16), rgba(255,255,255,0.03))"
                                : id === "smoked"
                                  ? "linear-gradient(135deg, rgba(255,255,255,0.08), rgba(0,0,0,0.48))"
                                  : "linear-gradient(135deg, rgba(255,255,255,0.28), rgba(220,235,255,0.08))",
                          }}
                        >
                          {selected && (
                            <span className="absolute right-1 top-1 flex h-2.5 w-2.5 items-center justify-center rounded-full bg-white text-[#0c0d12]">
                              <Check className="h-2 w-2 stroke-[3]" />
                            </span>
                          )}
                        </div>
                        <span className="text-[9.5px] font-semibold leading-tight text-white/92">
                          {spec.label}
                        </span>
                        <span className="text-[8px] leading-tight text-white/44">
                          {spec.tagline}
                        </span>
                      </motion.button>
                    );
                  })}
                </div>

                {/* Fine-tune sliders with live preview on pill */}
                <div className="flex flex-col gap-2 pt-0.5">
                  <div className="flex flex-col gap-0.5">
                    <div className="flex items-center justify-between text-[9.5px]">
                      <span className="font-medium text-white/72">Blur Strength</span>
                      <span className="tabular-nums font-semibold text-white/92">
                        {preferences.blurStrength}px
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={32}
                      value={preferences.blurStrength}
                      onChange={(e) =>
                        onChangePreferences({ blurStrength: Number(e.target.value) })
                      }
                      className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/18 accent-white"
                    />
                  </div>
                  <div className="flex flex-col gap-0.5">
                    <div className="flex items-center justify-between text-[9.5px]">
                      <span className="font-medium text-white/72">Glass Opacity</span>
                      <span className="tabular-nums font-semibold text-white/92">
                        {preferences.glassOpacity}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={10}
                      max={90}
                      value={preferences.glassOpacity}
                      onChange={(e) =>
                        onChangePreferences({ glassOpacity: Number(e.target.value) })
                      }
                      className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/18 accent-white"
                    />
                  </div>
                </div>
              </div>

              {/* Right: Reactive Visual & Companion Toggles */}
              <div className="flex flex-col justify-between gap-1.5">
                <div className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                  <div className="flex min-w-0 flex-col">
                    <span className="text-[10px] font-semibold text-white/88">
                      Cursor-Tracking Rim Sheen
                    </span>
                    <span className="text-[8.5px] leading-tight text-white/44">
                      Specular border highlight on hover
                    </span>
                  </div>
                  <MiniToggle
                    checked={preferences.cursorSheenEnabled}
                    label="Cursor-Tracking Rim Sheen"
                    onChange={(next) =>
                      onChangePreferences({ cursorSheenEnabled: next })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                  <div className="flex min-w-0 flex-col">
                    <span className="text-[10px] font-semibold text-white/88">
                      Adaptive Album-Art Glow
                    </span>
                    <span className="text-[8.5px] leading-tight text-white/44">
                      Subtle halo tinted to current song
                    </span>
                  </div>
                  <MiniToggle
                    checked={preferences.adaptiveAlbumGlow}
                    label="Adaptive Album-Art Glow"
                    onChange={(next) =>
                      onChangePreferences({ adaptiveAlbumGlow: next })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
                  <div className="flex min-w-0 flex-col">
                    <span className="text-[10px] font-semibold text-white/88">
                      Idle Sleep &amp; Wake
                    </span>
                    <span className="text-[8.5px] leading-tight text-white/44">
                      Eyes rest (u u) after 10m idle
                    </span>
                  </div>
                  <MiniToggle
                    checked={preferences.idleSleepEnabled}
                    label="Idle Sleep and Wake"
                    onChange={(next) =>
                      onChangePreferences({ idleSleepEnabled: next })
                    }
                  />
                </div>

                <div className="rounded-xl bg-white/[0.045] px-2.5 py-1 text-[8.5px] text-white/42">
                  Active: {activePresetSpec.label} · Saved locally to config.json
                </div>
              </div>
              </div>
            </motion.div>
          )}

          {tab === "integrations" && (
            <motion.div
              key="tab-integrations"
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
              className="flex h-full flex-col justify-between gap-2"
            >
              {/* Google Calendar & Gmail */}
              <div className="flex items-center justify-between gap-3 rounded-2xl bg-black/22 px-3.5 py-3 ring-1 ring-white/10">
                <div className="flex min-w-0 items-center gap-3">
                  <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-white/[0.09] text-white/86">
                    <Calendar className="h-4 w-4" />
                  </div>
                  <div className="flex min-w-0 flex-col">
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] font-semibold text-white/94">
                        Google Calendar &amp; Gmail
                      </span>
                      <span
                        className={`rounded-full px-1.5 py-[1px] text-[8.5px] font-semibold ${
                          agenda.connected
                            ? "bg-emerald-400/20 text-emerald-200"
                            : "bg-white/[0.10] text-white/56"
                        }`}
                      >
                        {agenda.connected ? "Connected" : "Not connected"}
                      </span>
                    </div>
                    <span className="mt-0.5 truncate text-[9.5px] text-white/48">
                      {agenda.connected
                        ? agenda.gmailScopeGranted
                          ? "Agenda, Tasks, Lock-In classes & Tray Gmail drafts ready."
                          : "Calendar connected. Reconnect to enable Tray Gmail drafts."
                        : "Optional zero-domain OAuth for agenda, tasks & Tray Gmail drafts."}
                    </span>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {agenda.connected && !agenda.gmailScopeGranted && onReconnectGoogleForGmail && (
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.975 }}
                      onClick={onReconnectGoogleForGmail}
                      className="cursor-pointer rounded-xl bg-amber-400/20 px-2.5 py-1 text-[9.5px] font-semibold text-amber-200 hover:bg-amber-400/30"
                    >
                      Add Gmail
                    </motion.button>
                  )}
                  {onOpenCalendar && (
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.975 }}
                      onClick={onOpenCalendar}
                      className="cursor-pointer rounded-xl bg-white/[0.10] px-2.5 py-1 text-[9.5px] font-medium text-white/88 hover:bg-white/[0.18]"
                    >
                      {agenda.connected ? "Open" : "Connect"}
                    </motion.button>
                  )}
                </div>
              </div>

              {/* Equalizer APO 150% Boost */}
              <div className="flex items-center justify-between gap-3 rounded-2xl bg-black/22 px-3.5 py-3 ring-1 ring-white/10">
                <div className="flex min-w-0 items-center gap-3">
                  <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-white/[0.09] text-white/86">
                    <Volume2 className="h-4 w-4" />
                  </div>
                  <div className="flex min-w-0 flex-col">
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] font-semibold text-white/94">
                        Equalizer APO (150% Boost)
                      </span>
                      <span
                        className={`rounded-full px-1.5 py-[1px] text-[8.5px] font-semibold ${
                          audio.boostAvailable
                            ? "bg-emerald-400/20 text-emerald-200"
                            : audio.boostStatus === "no_permission"
                              ? "bg-amber-400/20 text-amber-200"
                              : "bg-white/[0.10] text-white/56"
                        }`}
                      >
                        {audio.boostAvailable
                          ? "Active"
                          : audio.boostStatus === "no_permission"
                            ? "Needs write access"
                            : "Not installed"}
                      </span>
                    </div>
                    <span className="mt-0.5 truncate text-[9.5px] text-white/48">
                      {audio.boostAvailable
                        ? "Drag volume past 100% for real +12 dB hardware preamp boost."
                        : audio.boostStatus === "no_permission"
                          ? "Grant Users write permission to Equalizer APO config folder."
                          : "Optional free Windows driver that unlocks 100–150% volume boost."}
                    </span>
                  </div>
                </div>
                {!audio.boostAvailable && (
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.975 }}
                    onClick={() => onOpenExternal?.(EQ_APO_DOWNLOAD_URL)}
                    className="flex shrink-0 cursor-pointer items-center gap-1 rounded-xl bg-white/[0.10] px-2.5 py-1 text-[9.5px] font-medium text-white/88 hover:bg-white/[0.18]"
                  >
                    <span>Get APO</span>
                    <ExternalLink className="h-2.5 w-2.5" />
                  </motion.button>
                )}
              </div>

              <div className="rounded-xl bg-white/[0.045] px-3 py-1.5 text-[9px] text-white/44">
                All credentials stay encrypted locally with Windows DPAPI inside %APPDATA%\gemini-island\.
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}
