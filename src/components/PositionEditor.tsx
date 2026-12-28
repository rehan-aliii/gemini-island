import { Minus, Move, Plus, RotateCcw, Sparkles } from "lucide-react";
import { motion } from "framer-motion";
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
    pillClass: "h-2.5 w-7",
  },
  {
    id: "top-middle",
    label: "Top Middle",
    hint: "Centered · expands down",
    className: "left-1/2 top-2 -translate-x-1/2",
    pillClass: "h-2.5 w-8",
  },
  {
    id: "top-right",
    label: "Top Right",
    hint: "Expands down · left",
    className: "right-2 top-2",
    pillClass: "h-2.5 w-7",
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
    pillClass: "h-2.5 w-7",
  },
  {
    id: "bottom-right",
    label: "Bottom Right",
    hint: "Taskbar · expands up",
    className: "bottom-[5px] right-2",
    pillClass: "h-2.5 w-7",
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
      className="flex h-full flex-col justify-between gap-2 px-5 pb-3 pt-1"
      data-no-swipe="true"
    >
      {/* Header */}
      <div className="flex items-center justify-between rounded-2xl bg-black/22 px-3.5 py-1.5 ring-1 ring-white/10">
        <div className="flex items-center gap-2.5">
          <div className="flex h-7 w-7 items-center justify-center rounded-xl bg-white/12 text-white/90">
            <Move className="h-3.5 w-3.5" />
          </div>
          <div>
            <h3 className="text-[12.5px] font-semibold tracking-[-0.02em] text-white/96">
              Position &amp; Preferences
            </h3>
            <p className="text-[10px] text-white/50">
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
            className="flex cursor-pointer items-center gap-1 rounded-xl bg-white/[0.08] px-2.5 py-1 text-[10.5px] font-medium text-white/78 hover:bg-white/[0.15] hover:text-white"
          >
            <RotateCcw className="h-3 w-3" />
            Reset
          </motion.button>
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={{ type: "spring", stiffness: 280, damping: 26 }}
            onClick={onDone}
            className="cursor-pointer rounded-xl bg-white px-3.5 py-1 text-[10.5px] font-semibold text-[#0c0d12] hover:opacity-92"
          >
            Done
          </motion.button>
        </div>
      </div>

      {/* Main Content: Mini-Monitor Picker + Edge Sliders & Preferences */}
      <div className="grid min-h-0 flex-1 grid-cols-[1.06fr_1fr] gap-2.5">
        {/* Visual Screen Position Mini-Monitor */}
        <div className="flex flex-col justify-between gap-1.5 rounded-2xl bg-black/22 px-3 py-2.5 ring-1 ring-white/10">
          <div className="flex items-center justify-between">
            <span className="text-[10.5px] font-medium text-white/68">
              Screen Position
            </span>
            <span className="text-[9.5px] font-medium text-white/46">
              {activeSpot.hint}
            </span>
          </div>

          <div className="flex flex-1 flex-col items-center justify-center gap-1">
            <div className="relative h-[102px] w-full overflow-hidden rounded-xl bg-gradient-to-br from-white/[0.09] via-white/[0.03] to-black/40 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)] ring-1 ring-white/16">
              {/* Faint bottom taskbar strip representing Shell_TrayWnd */}
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-x-0 bottom-0 h-[19px] border-t border-white/[0.09] bg-white/[0.07]"
              />

              {/* Subtle center readout */}
              <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pb-2">
                <span className="text-[10.5px] font-semibold tracking-[-0.01em] text-white/82">
                  {activeSpot.label}
                </span>
                <span className="text-[8.5px] text-white/42">
                  Click any spot to move
                </span>
              </div>

              {/* 7 Clickable Capsule Anchors */}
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
            {/* Subtle monitor stand */}
            <div
              aria-hidden="true"
              className="flex flex-col items-center opacity-45"
            >
              <div className="h-[4px] w-7 rounded-b-sm bg-white/25" />
              <div className="h-[2px] w-14 rounded-full bg-white/22" />
            </div>
          </div>

          {onReplayOnboarding && (
            <button
              type="button"
              onClick={onReplayOnboarding}
              className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl bg-white/[0.07] py-1 text-[10px] font-medium text-white/76 ring-1 ring-white/[0.09] transition-colors hover:bg-white/[0.13] hover:text-white"
            >
              <Sparkles className="h-3 w-3 text-white/65" />
              Replay Welcome Tour
            </button>
          )}
        </div>

        {/* Right Column: Fine-Tune Margins + Browser & Tab Preferences */}
        <div className="flex flex-col justify-between gap-2">
          {/* Fine-tune offsets */}
          <div className="flex flex-1 flex-col justify-center gap-2.5 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
            {/* Horizontal edge offset */}
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[10.5px]">
                <span className="font-medium text-white/70">
                  {isCenterH ? "Horizontal" : horizLabel}
                </span>
                {isCenterH ? (
                  <span className="text-[10px] font-medium text-white/45">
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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

            {/* Vertical edge offset */}
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[10.5px]">
                <span className="font-medium text-white/70">
                  {isTop ? "Top edge" : isBottom ? "Taskbar offset" : "Vertical"}
                </span>
                {isSide ? (
                  <span className="text-[10px] font-medium text-white/45">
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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
                      className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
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

          {/* Browser & Optional Tab Preferences */}
          <div className="flex flex-col gap-1.5">
            <label className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-1.5 ring-1 ring-white/10">
              <span className="text-[10.5px] font-medium text-white/68">
                Gmail browser
              </span>
              <select
                value={preferences.preferredBrowser}
                onChange={(e) =>
                  onChangePreferences({
                    preferredBrowser: e.target.value as PreferredBrowser,
                  })
                }
                className="cursor-pointer rounded-lg bg-white/[0.10] px-2 py-0.5 text-[10.5px] font-medium text-white outline-none hover:bg-white/[0.16] [color-scheme:dark]"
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

            <button
              type="button"
              onClick={() =>
                onChangePreferences({
                  showAntigravityTab: !preferences.showAntigravityTab,
                })
              }
              className="flex cursor-pointer items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-1.5 text-left ring-1 ring-white/10 transition-colors hover:bg-black/30"
            >
              <span className="text-[10.5px] font-medium text-white/68">
                Antigravity tab
              </span>
              <span
                className={`relative flex h-4.5 w-8 items-center rounded-full p-0.5 transition-colors ${
                  preferences.showAntigravityTab ? "bg-emerald-400/80" : "bg-white/18"
                }`}
              >
                <span
                  className={`h-3.5 w-3.5 rounded-full bg-white shadow transition-transform ${
                    preferences.showAntigravityTab ? "translate-x-3.5" : "translate-x-0"
                  }`}
                />
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
