import { Minus, Move, Plus, RotateCcw, Sparkles } from "lucide-react";
import { motion } from "framer-motion";
import { AI_PROVIDER_OPTIONS } from "./AiProviderIcon";
import { WORKSPACE_TOOL_OPTIONS } from "./WorkspaceToolMeta";
import {
  ISLAND_GEOMETRY,
  normalizePositionPreset,
  type AppPreferences,
  type DisplayInfo,
  type PositionPreset,
  type PreferredBrowser,
  type WindowOffsets,
} from "../types";

interface PositionEditorProps {
  offsets: WindowOffsets;
  displayInfo: DisplayInfo | null;
  preferences: AppPreferences;
  onChangeOffsets: (
    marginLeft: number,
    marginBottom: number,
    positionPreset?: PositionPreset,
    marginTop?: number,
  ) => void;
  onChangePreferences: (next: Partial<AppPreferences>) => void;
  onReset: () => void;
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

export function PositionEditor({
  offsets,
  displayInfo,
  preferences,
  onChangeOffsets,
  onChangePreferences,
  onReset,
  onDone,
  onReplayOnboarding,
}: PositionEditorProps) {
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

  return (
    <div
      className="flex h-full flex-col justify-between gap-2 px-4 pb-2.5 pt-0.5"
      data-no-swipe="true"
    >
      {/* Header */}
      <div className="flex shrink-0 items-center justify-between rounded-2xl bg-black/22 px-3 py-1 ring-1 ring-white/10">
        <div className="flex items-center gap-2">
          <div className="flex h-6.5 w-6.5 items-center justify-center rounded-xl bg-white/12 text-white/90">
            <Move className="h-3.5 w-3.5" />
          </div>
          <div>
            <h3 className="text-[12px] font-semibold tracking-[-0.02em] text-white/96">
              Settings &amp; Position
            </h3>
            <p className="text-[9.5px] text-white/50">
              {displayInfo
                ? `${activeSpot.label} · Taskbar ${taskbarH}px · ${dpiPct}% DPI`
                : `${activeSpot.label} · ${activeSpot.hint}`}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={{ type: "spring", stiffness: 280, damping: 26 }}
            onClick={onReset}
            className="flex cursor-pointer items-center gap-1 rounded-xl bg-white/[0.08] px-2.5 py-1 text-[10px] font-medium text-white/78 hover:bg-white/[0.15] hover:text-white"
          >
            <RotateCcw className="h-3 w-3" />
            Reset
          </motion.button>
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={{ type: "spring", stiffness: 280, damping: 26 }}
            onClick={onDone}
            className="cursor-pointer rounded-xl bg-white px-3 py-1 text-[10px] font-semibold text-[#0c0d12] hover:opacity-92"
          >
            Done
          </motion.button>
        </div>
      </div>

      {/* Main Content: Mini-Monitor Picker (Left) + Scrollable Customization Stack (Right) */}
      <div className="grid min-h-0 flex-1 grid-cols-[0.88fr_1.12fr] gap-2">
        {/* Left: Visual Screen Position Mini-Monitor */}
        <div className="flex min-h-0 flex-col justify-between gap-1.5 rounded-2xl bg-black/22 px-2.5 py-2 ring-1 ring-white/10">
          <div className="flex items-center justify-between">
            <span className="text-[10px] font-medium text-white/68">
              Screen Position
            </span>
            <span className="text-[9px] font-medium text-white/44">
              {activeSpot.label}
            </span>
          </div>

          <div className="flex flex-1 flex-col items-center justify-center gap-1">
            <div className="relative h-[96px] w-full overflow-hidden rounded-xl bg-gradient-to-br from-white/[0.09] via-white/[0.03] to-black/40 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)] ring-1 ring-white/16">
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-x-0 bottom-0 h-[17px] border-t border-white/[0.09] bg-white/[0.07]"
              />
              <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pb-2">
                <span className="text-[10px] font-semibold tracking-[-0.01em] text-white/82">
                  {activeSpot.label}
                </span>
                <span className="text-[8px] text-white/42">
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
            <div
              aria-hidden="true"
              className="flex flex-col items-center opacity-45"
            >
              <div className="h-[3px] w-6 rounded-b-sm bg-white/25" />
              <div className="h-[2px] w-12 rounded-full bg-white/22" />
            </div>
          </div>

          {onReplayOnboarding && (
            <button
              type="button"
              onClick={onReplayOnboarding}
              className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl bg-white/[0.07] py-1 text-[9.5px] font-medium text-white/76 ring-1 ring-white/[0.09] transition-colors hover:bg-white/[0.13] hover:text-white"
            >
              <Sparkles className="h-3 w-3 text-white/65" />
              Replay Welcome Tour
            </button>
          )}
        </div>

        {/* Right: AI Assistant, Coding/Agent Tab, Browser & Edge Offsets */}
        <div
          data-scrollable="true"
          className="island-scroll flex min-h-0 flex-col gap-1.5 overflow-y-auto pr-0.5"
        >
          {/* AI Assistant Selector */}
          <div className="rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
            <div className="mb-1 flex items-center justify-between">
              <span className="text-[10px] font-semibold text-white/82">
                AI Assistant
              </span>
              <span className="text-[8.5px] text-white/40">Zero APIs</span>
            </div>
            <div className="grid grid-cols-3 gap-1">
              {AI_PROVIDER_OPTIONS.map((opt) => {
                const active = preferences.aiProvider === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => onChangePreferences({ aiProvider: opt.id })}
                    className={`cursor-pointer truncate rounded-lg px-1.5 py-[3px] text-[9.5px] font-medium transition-colors ${
                      active
                        ? "bg-white text-[#0c0d12] font-semibold"
                        : "bg-white/[0.07] text-white/72 hover:bg-white/[0.14] hover:text-white"
                    }`}
                  >
                    {opt.shortLabel}
                  </button>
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

          {/* Coding / Agent Tab Selector */}
          <div className="rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
            <div className="mb-1 flex items-center justify-between">
              <span className="text-[10px] font-semibold text-white/82">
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
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      onChangePreferences({
                        workspaceTool: opt.id,
                        showAntigravityTab: opt.id !== "hidden",
                      })
                    }
                    className={`cursor-pointer rounded-lg px-2 py-[3px] text-[9.5px] font-medium transition-colors ${
                      active
                        ? opt.id === "hidden"
                          ? "bg-rose-400/90 text-[#19080c] font-semibold"
                          : "bg-white text-[#0c0d12] font-semibold"
                        : "bg-white/[0.07] text-white/72 hover:bg-white/[0.14] hover:text-white"
                    }`}
                  >
                    {opt.id === "hidden" ? "Hide Tab" : opt.shortLabel}
                  </button>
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

          {/* Browser selector */}
          <label className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-2.5 py-1.5 ring-1 ring-white/10">
            <span className="text-[10px] font-medium text-white/68">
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

          {/* Fine-tune edge offsets */}
          <div className="flex flex-col gap-2 rounded-2xl bg-black/22 px-2.5 py-2 ring-1 ring-white/10">
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[10px]">
                <span className="font-medium text-white/70">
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

            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[10px]">
                <span className="font-medium text-white/70">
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
        </div>
      </div>
    </div>
  );
}
