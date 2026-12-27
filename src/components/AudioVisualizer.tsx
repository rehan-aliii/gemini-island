import { motion } from "framer-motion";
import type { AccentKind } from "../types";

interface AudioVisualizerProps {
  levels: readonly number[];
  active: boolean;
  accentKind: AccentKind;
  compact?: boolean;
  bars?: 4 | 5;
  className?: string;
}

const BAR_COLORS: Record<AccentKind, { from: string; to: string; glow: string }> = {
  idle: {
    from: "rgba(255,255,255,0.6)",
    to: "rgba(255,255,255,0.92)",
    glow: "rgba(255,255,255,0.45)",
  },
  gemini: {
    from: "#FBBF24",
    to: "#FDE68A",
    glow: "rgba(251,191,36,0.65)",
  },
  spotify: {
    from: "#10B981",
    to: "#6EE7B7",
    glow: "rgba(52,211,153,0.68)",
  },
  youtube: {
    from: "#F87171",
    to: "#FFFFFF",
    glow: "rgba(248,113,113,0.65)",
  },
  audio: {
    from: "#38BDF8",
    to: "#A5F3FC",
    glow: "rgba(56,189,248,0.68)",
  },
};

export function AudioVisualizer({
  levels,
  active,
  accentKind,
  compact = false,
  bars = 5,
  className = "",
}: AudioVisualizerProps) {
  const palette = BAR_COLORS[accentKind] ?? BAR_COLORS.audio;
  const maxHeight = compact ? 13 : 18;
  const minHeight = compact ? 3 : 4;
  const barWidth = compact ? 2.5 : 3;
  const gap = compact ? 2.5 : 3;

  const indices = bars === 4 ? [0, 1, 2, 3] : [0, 1, 2, 3, 4];

  return (
    <div
      className={`flex shrink-0 items-center ${className}`}
      style={{ height: maxHeight + 2, gap }}
      aria-hidden="true"
    >
      {indices.map((idx) => {
        const raw = levels[idx] ?? 0;
        const clamped = active ? Math.min(1, Math.max(0.08, raw)) : 0;
        const height = active
          ? minHeight + clamped * (maxHeight - minHeight)
          : minHeight;

        return (
          <motion.span
            key={idx}
            initial={false}
            animate={{
              height,
              opacity: active ? 0.72 + clamped * 0.28 : 0.32,
            }}
            transition={{
              type: "spring",
              stiffness: 180,
              damping: 26,
              mass: 0.7,
            }}
            style={{
              width: barWidth,
              background: active
                ? `linear-gradient(180deg, ${palette.to} 0%, ${palette.from} 100%)`
                : "rgba(255,255,255,0.45)",
              boxShadow:
                active && clamped > 0.22 ? `0 0 8px ${palette.glow}` : "none",
            }}
            className="rounded-full"
          />
        );
      })}
    </div>
  );
}
