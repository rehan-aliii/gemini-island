import { useMemo } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { formatDurationCompact } from "../lib/time";
import type { SandPourEvent } from "../lib/useFocusMode";
import type { FocusSandData } from "../types";

interface SandTimerProps {
  sand: FocusSandData;
  pouringEvent: SandPourEvent | null;
  onOpenSummary: () => void;
  compact?: boolean;
}

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;

/**
 * Progressive milestones so the bottom chamber always shows satisfying fill progress
 * without maxing out permanently.
 */
export function computeSandMilestone(totalSeconds: number) {
  const H = 3600;
  const tiers = [10 * H, 25 * H, 50 * H, 100 * H];
  let start = 0;
  for (let i = 0; i < tiers.length; i++) {
    const cap = tiers[i];
    if (totalSeconds < cap) {
      const span = Math.max(1, cap - start);
      const ratio = Math.min(1, Math.max(0, (totalSeconds - start) / span));
      return {
        level: i + 1,
        goalLabel: `${Math.round(cap / H)}h`,
        ratio,
      };
    }
    start = cap;
  }
  const extra = totalSeconds - 100 * H;
  const cycle = 50 * H;
  const level = 5 + Math.floor(extra / cycle);
  const ratio = (extra % cycle) / cycle;
  return {
    level,
    goalLabel: `${Math.round((100 * H + (level - 4) * cycle) / H)}h`,
    ratio,
  };
}

/**
 * Sleek minimalist frosted-glass digital hourglass / capsule sand vessel.
 * Clicking opens the full Lock-In Summary view; animates a ~1.5s sand grain stream on session end.
 */
export function SandTimer({
  sand,
  pouringEvent,
  onOpenSummary,
  compact = false,
}: SandTimerProps) {
  const isPouring = Boolean(pouringEvent);
  const milestone = useMemo(
    () => computeSandMilestone(sand.totalSeconds),
    [sand.totalSeconds],
  );

  const visualFill =
    sand.totalSeconds > 0 ? Math.max(0.08, milestone.ratio) : 0;

  const sandTopY = 58 - visualFill * 23; // bottom chamber spans y=35..58 (height 23)
  const sandColor =
    pouringEvent?.color && pouringEvent.color !== "#FFFFFF"
      ? pouringEvent.color
      : "#FDE68A";

  const vesselW = compact ? 38 : 44;
  const vesselH = compact ? 54 : 62;

  return (
    <motion.button
      type="button"
      onClick={onOpenSummary}
      whileHover={{ scale: 1.045, y: -2 }}
      whileTap={{ scale: 0.96 }}
      transition={{ type: "spring", stiffness: 280, damping: 26 }}
      aria-label="View Lock-In Summary"
      title="View Summary"
      data-no-swipe="true"
      className="group relative flex shrink-0 cursor-pointer flex-col items-center gap-1 rounded-2xl px-2 py-1.5 transition-colors hover:bg-white/[0.07]"
    >
      <svg
        width={vesselW}
        height={vesselH}
        viewBox="0 0 44 62"
        fill="none"
        overflow="visible"
        aria-hidden="true"
      >
        <defs>
          <clipPath id="sand-bottom-chamber">
            <path d="M 19 31 C 17 36, 9 41, 9 50 C 9 55, 13.5 58, 22 58 C 30.5 58, 35 55, 35 50 C 35 41, 27 36, 25 31 Z" />
          </clipPath>
          <clipPath id="sand-top-chamber">
            <path d="M 9 12 C 9 7, 13.5 4, 22 4 C 30.5 4, 35 7, 35 12 C 35 21, 27 26, 25 31 L 19 31 C 17 26, 9 21, 9 12 Z" />
          </clipPath>
          <linearGradient id="sand-fill-grad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={sandColor} stopOpacity="0.96" />
            <stop offset="100%" stopColor="#F59E0B" stopOpacity="0.82" />
          </linearGradient>
          <linearGradient id="glass-rim-grad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgba(255,255,255,0.45)" />
            <stop offset="50%" stopColor="rgba(255,255,255,0.18)" />
            <stop offset="100%" stopColor="rgba(255,255,255,0.34)" />
          </linearGradient>
        </defs>

        <rect x="7" y="2" width="30" height="2.4" rx="1.2" fill="rgba(255,255,255,0.32)" />
        <rect x="7" y="57.6" width="30" height="2.4" rx="1.2" fill="rgba(255,255,255,0.32)" />

        <path
          d="M 9 12 C 9 7, 13.5 4, 22 4 C 30.5 4, 35 7, 35 12 C 35 21, 27 26, 25 31 C 27 36, 35 41, 35 50 C 35 55, 30.5 58, 22 58 C 13.5 58, 9 55, 9 50 C 9 41, 17 36, 19 31 C 17 26, 9 21, 9 12 Z"
          fill="rgba(255,255,255,0.06)"
          stroke="url(#glass-rim-grad)"
          strokeWidth="1.25"
        />

        <AnimatePresence>
          {isPouring && (
            <motion.g
              clipPath="url(#sand-top-chamber)"
              initial={{ opacity: 0.9 }}
              animate={{ opacity: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 1.5, ease: "easeInOut" }}
            >
              <motion.rect
                x="8"
                width="28"
                height="18"
                initial={{ y: 14 }}
                animate={{ y: 31 }}
                transition={{ duration: 1.45, ease: "easeInOut" }}
                fill="url(#sand-fill-grad)"
                opacity={0.78}
              />
            </motion.g>
          )}
        </AnimatePresence>

        <g clipPath="url(#sand-bottom-chamber)">
          <motion.path
            initial={false}
            animate={{
              d: `M 7 ${sandTopY + 1.5} Q 22 ${Math.max(33, sandTopY - (isPouring ? 3.2 : 1.5))} 37 ${sandTopY + 1.5} L 37 60 L 7 60 Z`,
            }}
            transition={{ duration: isPouring ? 1.45 : 0.6, ease: SMOOTH_EASE }}
            fill="url(#sand-fill-grad)"
          />
          <motion.path
            initial={false}
            animate={{
              d: `M 9 ${sandTopY + 1.8} Q 22 ${Math.max(33, sandTopY - (isPouring ? 3.0 : 1.3))} 35 ${sandTopY + 1.8}`,
              opacity: visualFill > 0 ? 0.7 : 0,
            }}
            transition={{ duration: isPouring ? 1.45 : 0.6, ease: SMOOTH_EASE }}
            stroke="rgba(255,255,255,0.72)"
            strokeWidth="0.9"
            fill="none"
          />
        </g>

        <AnimatePresence>
          {isPouring && (
            <motion.g
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.22 }}
            >
              <motion.line
                x1="22"
                y1="30"
                x2="22"
                y2={Math.max(34, sandTopY + 1)}
                stroke={sandColor}
                strokeWidth="1.6"
                strokeLinecap="round"
                initial={{ pathLength: 0, opacity: 0.9 }}
                animate={{ pathLength: 1, opacity: [0.95, 0.75, 0.95, 0] }}
                transition={{ duration: 1.5, ease: "easeInOut" }}
                style={{ filter: `drop-shadow(0 0 4px ${sandColor})` }}
              />
              {[0, 0.22, 0.44, 0.66].map((delay, i) => (
                <motion.circle
                  key={`grain-${i}`}
                  cx={22 + (i % 2 === 0 ? -0.6 : 0.6)}
                  r="1.15"
                  fill="#FFFBEB"
                  initial={{ cy: 31, opacity: 0 }}
                  animate={{
                    cy: [31, Math.max(35, sandTopY)],
                    opacity: [0, 1, 0.9, 0],
                  }}
                  transition={{
                    duration: 0.55,
                    delay,
                    repeat: 1,
                    ease: "easeIn",
                  }}
                />
              ))}
            </motion.g>
          )}
        </AnimatePresence>

        <path
          d="M 13 11 C 13 17, 16 21, 18 25"
          stroke="rgba(255,255,255,0.28)"
          strokeWidth="1.2"
          strokeLinecap="round"
        />
        <path
          d="M 13 48 C 13 51, 15 53, 18 54"
          stroke="rgba(255,255,255,0.22)"
          strokeWidth="1.1"
          strokeLinecap="round"
        />
      </svg>

      <div className="flex flex-col items-center leading-tight">
        <span className="tabular-nums text-[10px] font-semibold text-white/88">
          {formatDurationCompact(sand.totalSeconds)}
        </span>
        <span className="text-[8.5px] font-medium tracking-[0.02em] text-white/44 group-hover:text-white/68">
          Lv.{milestone.level} · {milestone.goalLabel}
        </span>
      </div>
    </motion.button>
  );
}
