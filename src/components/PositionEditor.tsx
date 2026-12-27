import { Minus, Move, Plus, RotateCcw } from "lucide-react";
import { motion } from "framer-motion";
import type {
  AppPreferences,
  DisplayInfo,
  PositionPreset,
  PreferredBrowser,
  WindowOffsets,
} from "../types";

interface PositionEditorProps {
  offsets: WindowOffsets;
  displayInfo: DisplayInfo | null;
  preferences: AppPreferences;
  onChangeOffsets: (
    marginLeft: number,
    marginBottom: number,
    positionPreset?: PositionPreset,
  ) => void;
  onChangePreferences: (next: Partial<AppPreferences>) => void;
  onReset: () => void;
  onDone: () => void;
}

const BROWSER_OPTIONS: Array<{ value: PreferredBrowser; label: string }> = [
  { value: "default", label: "System Default" },
  { value: "brave", label: "Brave" },
  { value: "chrome", label: "Chrome" },
  { value: "edge", label: "Edge" },
  { value: "firefox", label: "Firefox" },
];

export function PositionEditor({
  offsets,
  displayInfo,
  preferences,
  onChangeOffsets,
  onChangePreferences,
  onReset,
  onDone,
}: PositionEditorProps) {
  const clamp = (val: number, max: number) => Math.max(0, Math.min(max, val));
  const preset: PositionPreset =
    offsets.positionPreset === "bottom-right" ? "bottom-right" : "bottom-left";
  const horizLabel = preset === "bottom-right" ? "Right margin" : "Left margin";
  const dpiPct = displayInfo ? Math.round(displayInfo.dpiScale * 100) : null;

  return (
    <div
      className="flex h-full flex-col justify-between gap-2 px-5 pb-3 pt-1"
      data-no-swipe="true"
    >
      {/* Header */}
      <div className="flex items-center justify-between rounded-2xl bg-black/22 px-3.5 py-2 ring-1 ring-white/10">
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
                ? `Taskbar ${displayInfo.taskbarHeightPx}px · ${dpiPct}% DPI scaling`
                : "Align flush with your taskbar strip"}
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

      {/* Position Preset + X / Y Pixel Offsets */}
      <div className="flex flex-col gap-2 rounded-2xl bg-black/22 px-3.5 py-2.5 ring-1 ring-white/10">
        <div className="flex items-center justify-between">
          <span className="text-[10.5px] font-medium text-white/64">
            Corner anchor
          </span>
          <div className="flex items-center gap-1 rounded-full bg-white/[0.06] p-0.5">
            {(
              [
                { id: "bottom-left", label: "Bottom-Left" },
                { id: "bottom-right", label: "Bottom-Right" },
              ] as const
            ).map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() =>
                  onChangeOffsets(offsets.marginLeft, offsets.marginBottom, opt.id)
                }
                className={`cursor-pointer rounded-full px-2.5 py-0.5 text-[10px] font-semibold transition-colors ${
                  preset === opt.id
                    ? "bg-white/[0.22] text-white"
                    : "text-white/54 hover:text-white/86"
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          {/* Horizontal margin */}
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-medium text-white/74">{horizLabel}</span>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() =>
                    onChangeOffsets(
                      clamp(offsets.marginLeft - 1, 400),
                      offsets.marginBottom,
                      preset,
                    )
                  }
                  aria-label="Decrease horizontal margin"
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                >
                  <Minus className="h-2.5 w-2.5" />
                </button>
                <span className="tabular-nums w-9 text-center font-semibold text-white/95">
                  {offsets.marginLeft}px
                </span>
                <button
                  type="button"
                  onClick={() =>
                    onChangeOffsets(
                      clamp(offsets.marginLeft + 1, 400),
                      offsets.marginBottom,
                      preset,
                    )
                  }
                  aria-label="Increase horizontal margin"
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                >
                  <Plus className="h-2.5 w-2.5" />
                </button>
              </div>
            </div>
            <input
              type="range"
              min={0}
              max={200}
              value={Math.min(200, offsets.marginLeft)}
              onChange={(e) =>
                onChangeOffsets(Number(e.target.value), offsets.marginBottom, preset)
              }
              className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/18 accent-white"
            />
          </div>

          {/* Bottom margin */}
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-medium text-white/74">Bottom margin</span>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() =>
                    onChangeOffsets(
                      offsets.marginLeft,
                      clamp(offsets.marginBottom - 1, 300),
                      preset,
                    )
                  }
                  aria-label="Decrease bottom margin"
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                >
                  <Minus className="h-2.5 w-2.5" />
                </button>
                <span className="tabular-nums w-9 text-center font-semibold text-white/95">
                  {offsets.marginBottom}px
                </span>
                <button
                  type="button"
                  onClick={() =>
                    onChangeOffsets(
                      offsets.marginLeft,
                      clamp(offsets.marginBottom + 1, 300),
                      preset,
                    )
                  }
                  aria-label="Increase bottom margin"
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.10] text-white/80 hover:bg-white/[0.18]"
                >
                  <Plus className="h-2.5 w-2.5" />
                </button>
              </div>
            </div>
            <input
              type="range"
              min={0}
              max={160}
              value={Math.min(160, offsets.marginBottom)}
              onChange={(e) =>
                onChangeOffsets(offsets.marginLeft, Number(e.target.value), preset)
              }
              className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/18 accent-white"
            />
          </div>
        </div>
      </div>

      {/* Browser & Optional Tab Preferences */}
      <div className="grid grid-cols-2 gap-2.5">
        <label className="flex items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/10">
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
            className="cursor-pointer rounded-lg bg-white/[0.10] px-2 py-1 text-[10.5px] font-medium text-white outline-none hover:bg-white/[0.16] [color-scheme:dark]"
          >
            {BROWSER_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value} className="bg-[#181a20] text-white">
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
          className="flex cursor-pointer items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 text-left ring-1 ring-white/10 transition-colors hover:bg-black/30"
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
  );
}
