import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowLeft,
  Check,
  Coffee,
  Droplets,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Square,
  X,
} from "lucide-react";
import { CompanionEyes, useOrbBounce, type CompanionReaction } from "./CompanionFace";
import { computeSandMilestone, SandTimer } from "./SandTimer";
import { formatDurationCompact, formatElapsedClock } from "../lib/time";
import type { FocusModeController } from "../lib/useFocusMode";

interface FocusSlideProps {
  focus: FocusModeController;
  look: { x: number; y: number };
  bounceKey?: number;
  reaction?: CompanionReaction | null;
  onWaterLogged?: () => void;
  onLockInStart?: () => void;
  onLockInEnd?: (saved: boolean) => void;
  initialShowSummary?: boolean;
}

const BREAK_PRESETS = [45, 50, 60, 0];
const WATER_PRESETS = [30, 45, 60, 0];

const SPRING_PRESS = {
  type: "spring" as const,
  stiffness: 280,
  damping: 26,
};

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;

type SummaryFilter = "all" | "class" | "extracurricular";

function formatCountdownShort(secs: number | null): string {
  if (secs === null) return "Off";
  if (secs <= 0) return "Now";
  const m = Math.ceil(secs / 60);
  return `${m}m`;
}

export function FocusSlide({
  focus,
  look,
  bounceKey,
  reaction,
  onWaterLogged,
  onLockInStart,
  onLockInEnd,
  initialShowSummary = false,
}: FocusSlideProps) {
  const {
    lockedIn,
    paused,
    sessionSeconds,
    todaySeconds,
    waterCount,
    settings,
    breakRemainingSecs,
    waterRemainingSecs,
    activeNudge,
    activeTag,
    selectTag,
    classes,
    classesLoading,
    classStartDate,
    setClassStartDate,
    refreshClasses,
    hideClass,
    addCustomClass,
    extracurriculars,
    addExtracurricular,
    removeExtracurricular,
    sand,
    pouringEvent,
    resetSand,
    startLockIn,
    togglePause,
    endLockIn,
    logWater,
    setBreakInterval,
    setWaterInterval,
    dismissNudge,
  } = focus;

  const orbControls = useOrbBounce(bounceKey, true);

  const [addingClass, setAddingClass] = useState(false);
  const [classDraft, setClassDraft] = useState("");
  const [addingEc, setAddingEc] = useState(false);
  const [ecDraft, setEcDraft] = useState("");

  // Full Lock-In Summary state
  const [showSummary, setShowSummary] = useState(initialShowSummary);
  const [summaryFilter, setSummaryFilter] = useState<SummaryFilter>("all");
  const [confirmReset, setConfirmReset] = useState(false);

  // Celebratory happy blink (^ ^) briefly after finishing a Lock-In session
  const [celebrating, setCelebrating] = useState(false);
  const celebrateTimerRef = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(celebrateTimerRef.current), []);

  const visibleClasses = classes.filter((c) => !c.hidden);

  const submitClass = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = classDraft.trim();
    if (trimmed) addCustomClass(trimmed);
    setClassDraft("");
    setAddingClass(false);
  };

  const submitEc = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = ecDraft.trim();
    if (trimmed) addExtracurricular(trimmed);
    setEcDraft("");
    setAddingEc(false);
  };

  const allEntries = useMemo(() => {
    const list = Object.values(sand.byTag).filter((e) => e.seconds > 0);
    list.sort((a, b) => b.seconds - a.seconds);
    return list;
  }, [sand.byTag]);

  const filteredEntries = useMemo(() => {
    if (summaryFilter === "all") return allEntries;
    return allEntries.filter((e) => e.category === summaryFilter);
  }, [allEntries, summaryFilter]);

  const totalSessions =
    sand.sessionCount ?? sand.sessions?.length ?? (sand.totalSeconds > 0 ? allEntries.length : 0);
  const milestone = useMemo(
    () => computeSandMilestone(sand.totalSeconds),
    [sand.totalSeconds],
  );

  const viewKey = showSummary ? "summary" : lockedIn ? "active" : "setup";

  return (
    <AnimatePresence mode="wait" initial={false}>
      {viewKey === "summary" ? (
        /* ================= FULL LOCK-IN SUMMARY VIEW ================= */
        <motion.div
          key="focus-summary"
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: 0.26, ease: SMOOTH_EASE }}
          className="flex h-full w-full flex-col px-5 pb-3 pt-1"
          data-no-swipe="true"
        >
          {/* Top header: Back button + Title + Filter pills */}
          <div className="mb-2 flex shrink-0 items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <motion.button
                type="button"
                whileHover={{ scale: 1.025 }}
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                onClick={() => {
                  setConfirmReset(false);
                  setShowSummary(false);
                }}
                className="flex cursor-pointer items-center gap-1 rounded-full bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-white/86 transition-colors hover:bg-white/[0.15] hover:text-white"
              >
                <ArrowLeft className="h-3 w-3" />
                Back
              </motion.button>
              <span className="text-[12.5px] font-semibold tracking-[-0.015em] text-white/95">
                Lock-In Summary
              </span>
            </div>

            {/* Clean borderless filter pills */}
            <div className="flex items-center gap-1">
              {(
                [
                  { id: "all", label: "All" },
                  { id: "class", label: "Classes" },
                  { id: "extracurricular", label: "Extracurriculars" },
                ] as const
              ).map((pill) => (
                <button
                  key={pill.id}
                  type="button"
                  onClick={() => setSummaryFilter(pill.id)}
                  className={`cursor-pointer rounded-full px-2.5 py-0.5 text-[10px] font-medium transition-colors ${
                    summaryFilter === pill.id
                      ? "bg-white/[0.2] text-white"
                      : "text-white/54 hover:bg-white/[0.08] hover:text-white/88"
                  }`}
                >
                  {pill.label}
                </button>
              ))}
            </div>
          </div>

          {/* Top Stats Strip + Proportional Segmented Bar */}
          <div className="mb-2 flex shrink-0 flex-col gap-1.5 rounded-2xl bg-white/[0.06] px-3 py-2">
            <div className="flex items-baseline justify-between gap-2">
              <div className="flex items-baseline gap-2">
                <span className="tabular-nums text-[18px] font-semibold leading-none tracking-[-0.025em] text-white/96">
                  {formatDurationCompact(sand.totalSeconds)}
                </span>
                <span className="text-[10.5px] font-medium text-white/52">
                  collected · {totalSessions} {totalSessions === 1 ? "session" : "sessions"}
                </span>
              </div>
              <span className="tabular-nums text-[10px] font-medium text-amber-200/80">
                Lv.{milestone.level} · Goal {milestone.goalLabel}
              </span>
            </div>

            {/* Segmented proportional time-share bar */}
            <div className="flex h-[6px] w-full gap-[1.5px] overflow-hidden rounded-full bg-white/[0.1]">
              {sand.totalSeconds > 0 &&
                allEntries.map((entry) => {
                  const pct = Math.max(1, (entry.seconds / sand.totalSeconds) * 100);
                  return (
                    <motion.div
                      key={`seg-${entry.category}-${entry.label}`}
                      initial={{ width: 0 }}
                      animate={{ width: `${pct}%` }}
                      transition={{ duration: 0.48, ease: SMOOTH_EASE }}
                      title={`${entry.label}: ${formatDurationCompact(entry.seconds)}`}
                      className="h-full rounded-full"
                      style={{ backgroundColor: entry.color || "#FFFFFF" }}
                    />
                  );
                })}
            </div>
          </div>

          {/* Ranked Time Breakdown List */}
          <div
            data-scrollable="true"
            className="island-scroll island-fade-mask flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto py-1 pr-1"
          >
            {filteredEntries.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center py-4 text-center">
                <span className="text-[12px] font-medium text-white/50">
                  No sessions recorded yet
                </span>
                <span className="mt-0.5 text-[10.5px] text-white/34">
                  Complete a Lock-In session (≥10s) to pour sand into your vessel.
                </span>
              </div>
            ) : (
              filteredEntries.map((entry) => {
                const share =
                  sand.totalSeconds > 0
                    ? Math.round((entry.seconds / sand.totalSeconds) * 100)
                    : 0;
                const badgeText =
                  entry.category === "class"
                    ? "Class"
                    : entry.category === "extracurricular"
                      ? "Extra"
                      : "General";
                return (
                  <div
                    key={`${entry.category}-${entry.label}`}
                    className="flex flex-col gap-1 rounded-xl bg-white/[0.06] px-2.5 py-1.5 transition-colors hover:bg-white/[0.1]"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-2">
                        <span
                          className="h-2 w-2 shrink-0 rounded-full"
                          style={{ backgroundColor: entry.color || "#FFFFFF" }}
                        />
                        <span className="truncate text-[11.5px] font-medium text-white/94">
                          {entry.label}
                        </span>
                        <span className="shrink-0 rounded-full bg-white/[0.09] px-1.5 py-[1px] text-[8.5px] font-semibold text-white/56">
                          {badgeText}
                        </span>
                      </div>
                      <div className="tabular-nums flex shrink-0 items-center gap-2 text-[10.5px]">
                        <span className="font-semibold text-white/90">
                          {formatDurationCompact(entry.seconds)}
                        </span>
                        <span className="w-[28px] text-right text-white/46">
                          {share}%
                        </span>
                      </div>
                    </div>
                    <div className="h-[3px] w-full overflow-hidden rounded-full bg-white/[0.1]">
                      <motion.div
                        initial={{ width: 0 }}
                        animate={{ width: `${Math.max(2, share)}%` }}
                        transition={{ duration: 0.45, ease: SMOOTH_EASE }}
                        className="h-full rounded-full"
                        style={{
                          backgroundColor: entry.color || "#FFFFFF",
                          opacity: 0.86,
                        }}
                      />
                    </div>
                  </div>
                );
              })
            )}
          </div>

          {/* Protected Reset Vessel footer */}
          <div className="mt-1.5 flex shrink-0 items-center justify-between px-1">
            <span className="text-[9.5px] text-white/38">
              Saved locally in focus_sand.json
            </span>
            {confirmReset ? (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setConfirmReset(false)}
                  className="cursor-pointer rounded-full px-2 py-0.5 text-[9.5px] font-medium text-white/58 hover:bg-white/[0.1]"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => {
                    resetSand();
                    setConfirmReset(false);
                  }}
                  className="cursor-pointer rounded-full bg-rose-500/28 px-2.5 py-0.5 text-[9.5px] font-semibold text-rose-100 hover:bg-rose-500/40"
                >
                  Confirm Reset
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmReset(true)}
                className="flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-[9.5px] font-medium text-white/44 transition-colors hover:bg-white/[0.08] hover:text-rose-200"
              >
                <RotateCcw className="h-2.5 w-2.5" />
                Reset Vessel
              </button>
            )}
          </div>
        </motion.div>
      ) : viewKey === "active" ? (
        /* ================= ACTIVE LOCK-IN LAYOUT ================= */
        <motion.div
          key="focus-active"
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: 0.26, ease: SMOOTH_EASE }}
          className="relative flex h-full w-full items-center justify-between px-5 pb-3.5 pt-1"
        >
          {/* LEFT: Active Class/EC tag + Large elapsed work timer + Pause / End controls */}
          <div className="flex w-[184px] shrink-0 flex-col justify-center">
            <div className="flex items-center gap-1.5">
              <span
                className="h-2 w-2 shrink-0 rounded-full"
                style={{ backgroundColor: activeTag.color || "#FFFFFF" }}
              />
              <span className="truncate text-[11px] font-semibold tracking-[-0.01em] text-white/80">
                {activeTag.label}
              </span>
            </div>
            <div className="mt-0.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-white/46">
              {paused ? "Paused" : "Locked In"}
            </div>
            <div className="tabular-nums mt-0.5 text-[38px] font-medium leading-[1.0] tracking-[-0.04em] text-white/96 drop-shadow-[0_2px_10px_rgba(0,0,0,0.2)]">
              {formatElapsedClock(sessionSeconds)}
            </div>
            <div className="tabular-nums mt-1 text-[11px] font-medium text-white/54">
              Today: {formatDurationCompact(todaySeconds)}
            </div>

            <div className="mt-3 flex items-center gap-2" data-no-swipe="true">
              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                onClick={togglePause}
                className="flex h-8 cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.16] px-3.5 text-[11.5px] font-semibold text-white transition-colors hover:bg-white/[0.24]"
              >
                {paused ? (
                  <>
                    <Play className="h-3.5 w-3.5 fill-current" />
                    Resume
                  </>
                ) : (
                  <>
                    <Pause className="h-3.5 w-3.5 fill-current" />
                    Pause
                  </>
                )}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                onClick={() => {
                  const res = endLockIn();
                  setCelebrating(true);
                  window.clearTimeout(celebrateTimerRef.current);
                  celebrateTimerRef.current = window.setTimeout(() => {
                    celebrateTimerRef.current = undefined;
                    setCelebrating(false);
                  }, 1800);
                  onLockInEnd?.(res.saved);
                }}
                title="End Session & Pour Sand"
                aria-label="End Session"
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full bg-white/[0.08] text-white/76 transition-colors hover:bg-white/[0.16] hover:text-white"
              >
                <Square className="h-3.5 w-3.5 fill-current" />
              </motion.button>
            </div>
          </div>

          {/* CENTER: Focused pitch-black circular eye orb with organic bounce */}
          <div className="flex shrink-0 items-center justify-center">
            <motion.div
              animate={orbControls}
              style={{
                width: 108,
                height: 108,
                backgroundColor: "#050507",
                boxShadow:
                  "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.16), 0 12px 28px rgba(0,0,0,0.36)",
              }}
              className="flex items-center justify-center rounded-full"
            >
              <CompanionEyes
                variant="hero"
                focused={!paused}
                nudgeCue={activeNudge !== null}
                lookX={paused ? 0 : look.x * 0.45}
                lookY={paused ? 0.1 : look.y * 0.35}
                reaction={reaction}
              />
            </motion.div>
          </div>

          {/* RIGHT: Break/Water counters + Clickable Sand Timer */}
          <div className="flex w-[198px] shrink-0 items-center justify-end gap-2.5 pl-2" data-no-swipe="true">
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <div className="flex items-center justify-between rounded-xl bg-white/[0.07] px-2.5 py-1.5">
                <span className="flex items-center gap-1.5 text-[10.5px] font-medium text-white/76">
                  <Coffee className="h-3 w-3 text-white/58" />
                  Break
                </span>
                <span className="tabular-nums text-[11px] font-semibold text-white/95">
                  {formatCountdownShort(breakRemainingSecs)}
                </span>
              </div>

              <div className="flex items-center justify-between rounded-xl bg-white/[0.07] px-2.5 py-1.5">
                <span className="flex items-center gap-1.5 text-[10.5px] font-medium text-white/76">
                  <Droplets className="h-3 w-3 text-white/58" />
                  Water
                </span>
                <span className="tabular-nums text-[11px] font-semibold text-white/95">
                  {formatCountdownShort(waterRemainingSecs)}
                </span>
              </div>

              {activeNudge ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={SPRING_PRESS}
                  onClick={() => {
                    if (activeNudge === "water") onWaterLogged?.();
                    dismissNudge();
                  }}
                  className="flex cursor-pointer items-center justify-center gap-1 rounded-full bg-white/[0.2] py-1 text-[10.5px] font-semibold text-white transition-colors hover:bg-white/[0.28]"
                >
                  <Check className="h-3 w-3" />
                  {activeNudge === "water" ? "Logged" : "Done"}
                </motion.button>
              ) : (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={SPRING_PRESS}
                  onClick={() => {
                    onWaterLogged?.();
                    logWater();
                  }}
                  className="flex cursor-pointer items-center justify-center gap-1 rounded-full bg-white/[0.08] py-1 text-[10.5px] font-medium text-white/80 transition-colors hover:bg-white/[0.15] hover:text-white"
                >
                  <Droplets className="h-2.5 w-2.5 text-white/68" />
                  <span className="tabular-nums">{waterCount} today</span>
                </motion.button>
              )}
            </div>

            <SandTimer
              sand={sand}
              pouringEvent={pouringEvent}
              onOpenSummary={() => setShowSummary(true)}
              compact
            />
          </div>
        </motion.div>
      ) : (
        /* ================= PRE-LOCK-IN SETUP VIEW ================= */
        <motion.div
          key="focus-setup"
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: 0.26, ease: SMOOTH_EASE }}
          className="flex h-full w-full items-stretch justify-between gap-3.5 px-5 pb-3 pt-1"
        >
          {/* LEFT: Calm eye orb + Start Lock-In CTA + Today/water */}
          <div className="flex w-[112px] shrink-0 flex-col items-center justify-center gap-2">
            <motion.div
              animate={orbControls}
              style={{
                width: 66,
                height: 66,
                backgroundColor: "#050507",
                boxShadow:
                  "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 8px 20px rgba(0,0,0,0.34)",
              }}
              className="flex items-center justify-center rounded-full"
            >
              <CompanionEyes
                variant="monitor"
                focused={false}
                expressionOverride={celebrating ? "happy" : undefined}
                disableBlink={celebrating}
                lookX={look.x * 0.45}
                lookY={look.y * 0.3}
                reaction={reaction}
              />
            </motion.div>

            <div className="text-center">
              <div className="flex items-center justify-center gap-1 text-[10.5px] font-semibold text-white/86">
                <span
                  className="h-1.5 w-1.5 shrink-0 rounded-full"
                  style={{ backgroundColor: activeTag.color || "#FFFFFF" }}
                />
                <span className="max-w-[96px] truncate">{activeTag.label}</span>
              </div>
              <div className="tabular-nums mt-0.5 text-[9.5px] text-white/48">
                Today: {formatDurationCompact(todaySeconds)}
              </div>
            </div>

            <motion.button
              type="button"
              whileHover={{ scale: 1.025 }}
              whileTap={{ scale: 0.97 }}
              transition={SPRING_PRESS}
              onClick={() => {
                startLockIn();
                onLockInStart?.();
              }}
              data-no-swipe="true"
              className="cursor-pointer rounded-full bg-white px-4 py-1 text-[11.5px] font-semibold text-[#0b0c10] shadow-[0_6px_16px_rgba(0,0,0,0.28)] transition-opacity hover:opacity-92"
            >
              Lock In
            </motion.button>

            <button
              type="button"
              onClick={() => {
                onWaterLogged?.();
                logWater();
              }}
              data-no-swipe="true"
              className="flex cursor-pointer items-center gap-1 text-[9.5px] font-medium text-white/50 transition-colors hover:text-white/86"
            >
              <Droplets className="h-2.5 w-2.5" />
              <span className="tabular-nums">{waterCount} water</span>
            </button>
          </div>

          <div className="my-2 w-[1px] shrink-0 bg-white/10" />

          {/* CENTER: Classes + Extracurriculars + Compact Intervals */}
          <div
            className="island-scroll flex min-w-0 flex-1 flex-col justify-between gap-2 overflow-y-auto py-0.5 pr-1"
            data-no-swipe="true"
            data-scrollable="true"
          >
            {/* A. Classes */}
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.06em] text-white/62">
                    Classes
                  </span>
                  <input
                    type="date"
                    value={classStartDate}
                    onChange={(e) => {
                      const next = e.target.value;
                      setClassStartDate(next);
                      if (next) void refreshClasses(true, next);
                    }}
                    title="Semester start date for Google Calendar class pull"
                    aria-label="Semester start date"
                    className="h-4 cursor-pointer rounded bg-white/[0.06] px-1 text-[9px] text-white/62 outline-none transition-colors hover:bg-white/[0.12] hover:text-white [color-scheme:dark]"
                  />
                </div>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  transition={SPRING_PRESS}
                  onClick={() => void refreshClasses(true)}
                  title="Refresh classes from Google Calendar"
                  aria-label="Refresh classes"
                  className="flex h-4.5 w-4.5 cursor-pointer items-center justify-center rounded-full text-white/46 transition-colors hover:bg-white/[0.12] hover:text-white"
                >
                  <RefreshCw className={`h-2.5 w-2.5 ${classesLoading ? "animate-spin text-sky-200" : ""}`} />
                </motion.button>
              </div>

              <div className="flex flex-wrap items-center gap-1">
                {visibleClasses.map((cls) => {
                  const selected =
                    activeTag.category === "class" && activeTag.label === cls.title;
                  return (
                    <div
                      key={cls.id}
                      className={`group flex max-w-[145px] items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors ${
                        selected
                          ? "bg-white/[0.22] text-white ring-1 ring-white/30"
                          : "bg-white/[0.07] text-white/78 hover:bg-white/[0.13] hover:text-white"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() =>
                          selectTag({
                            label: cls.title,
                            category: "class",
                            color: cls.color,
                          })
                        }
                        className="flex min-w-0 cursor-pointer items-center gap-1"
                      >
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: cls.color }}
                        />
                        <span className="truncate">{cls.title}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => hideClass(cls.id)}
                        aria-label={`Hide ${cls.title}`}
                        className="hidden h-3 w-3 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/48 hover:text-white group-hover:flex"
                      >
                        <X className="h-2.5 w-2.5" />
                      </button>
                    </div>
                  );
                })}

                {addingClass ? (
                  <form onSubmit={submitClass} className="inline-flex items-center">
                    <input
                      type="text"
                      autoFocus
                      value={classDraft}
                      onChange={(e) => setClassDraft(e.target.value)}
                      onBlur={() => {
                        if (!classDraft.trim()) setAddingClass(false);
                      }}
                      placeholder="Class name…"
                      className="h-5 w-[96px] rounded-full bg-white/[0.14] px-2 text-[10px] text-white placeholder:text-white/42 outline-none"
                    />
                  </form>
                ) : (
                  <button
                    type="button"
                    onClick={() => setAddingClass(true)}
                    className="flex cursor-pointer items-center gap-0.5 rounded-full bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-white/58 transition-colors hover:bg-white/[0.12] hover:text-white"
                  >
                    <Plus className="h-2.5 w-2.5" />
                    Add
                  </button>
                )}
              </div>
            </div>

            {/* B. Extracurriculars */}
            <div className="flex flex-col gap-1">
              <span className="text-[10px] font-semibold uppercase tracking-[0.06em] text-white/62">
                Extracurriculars
              </span>
              <div className="flex flex-wrap items-center gap-1">
                {extracurriculars.map((ec) => {
                  const selected =
                    activeTag.category === "extracurricular" &&
                    activeTag.label === ec.title;
                  return (
                    <div
                      key={ec.id}
                      className={`group flex max-w-[145px] items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors ${
                        selected
                          ? "bg-white/[0.22] text-white ring-1 ring-white/30"
                          : "bg-white/[0.07] text-white/78 hover:bg-white/[0.13] hover:text-white"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() =>
                          selectTag({
                            label: ec.title,
                            category: "extracurricular",
                            color: ec.color,
                          })
                        }
                        className="flex min-w-0 cursor-pointer items-center gap-1"
                      >
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: ec.color }}
                        />
                        <span className="truncate">{ec.title}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => removeExtracurricular(ec.id)}
                        aria-label={`Remove ${ec.title}`}
                        className="hidden h-3 w-3 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/48 hover:text-white group-hover:flex"
                      >
                        <X className="h-2.5 w-2.5" />
                      </button>
                    </div>
                  );
                })}

                {addingEc ? (
                  <form onSubmit={submitEc} className="inline-flex items-center">
                    <input
                      type="text"
                      autoFocus
                      value={ecDraft}
                      onChange={(e) => setEcDraft(e.target.value)}
                      onBlur={() => {
                        if (!ecDraft.trim()) setAddingEc(false);
                      }}
                      placeholder="Club / project…"
                      className="h-5 w-[104px] rounded-full bg-white/[0.14] px-2 text-[10px] text-white placeholder:text-white/42 outline-none"
                    />
                  </form>
                ) : (
                  <button
                    type="button"
                    onClick={() => setAddingEc(true)}
                    className="flex cursor-pointer items-center gap-0.5 rounded-full bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-white/58 transition-colors hover:bg-white/[0.12] hover:text-white"
                  >
                    <Plus className="h-2.5 w-2.5" />
                    Add
                  </button>
                )}
              </div>
            </div>

            {/* C. Compact Break & Water Intervals */}
            <div className="flex flex-col gap-1 pt-0.5">
              <div className="flex items-center justify-between gap-2 text-[10px]">
                <span className="flex w-[44px] shrink-0 items-center gap-1 font-medium text-white/58">
                  <Coffee className="h-2.5 w-2.5" />
                  Break
                </span>
                <div className="grid flex-1 grid-cols-4 gap-1">
                  {BREAK_PRESETS.map((mins) => (
                    <button
                      key={`b-${mins}`}
                      type="button"
                      onClick={() => setBreakInterval(mins)}
                      className={`tabular-nums cursor-pointer rounded-lg py-0.5 text-[9.5px] font-medium transition-colors ${
                        settings.breakIntervalMin === mins
                          ? "bg-white/[0.2] text-white"
                          : "bg-white/[0.05] text-white/54 hover:bg-white/[0.12] hover:text-white"
                      }`}
                    >
                      {mins === 0 ? "Off" : `${mins}m`}
                    </button>
                  ))}
                </div>
              </div>
              <div className="flex items-center justify-between gap-2 text-[10px]">
                <span className="flex w-[44px] shrink-0 items-center gap-1 font-medium text-white/58">
                  <Droplets className="h-2.5 w-2.5" />
                  Water
                </span>
                <div className="grid flex-1 grid-cols-4 gap-1">
                  {WATER_PRESETS.map((mins) => (
                    <button
                      key={`w-${mins}`}
                      type="button"
                      onClick={() => setWaterInterval(mins)}
                      className={`tabular-nums cursor-pointer rounded-lg py-0.5 text-[9.5px] font-medium transition-colors ${
                        settings.waterIntervalMin === mins
                          ? "bg-white/[0.2] text-white"
                          : "bg-white/[0.05] text-white/54 hover:bg-white/[0.12] hover:text-white"
                      }`}
                    >
                      {mins === 0 ? "Off" : `${mins}m`}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </div>

          <div className="my-2 w-[1px] shrink-0 bg-white/10" />

          {/* RIGHT: Clickable Digital Modern Sand Timer Vessel */}
          <div className="flex w-[64px] shrink-0 items-center justify-center">
            <SandTimer
              sand={sand}
              pouringEvent={pouringEvent}
              onOpenSummary={() => setShowSummary(true)}
            />
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
