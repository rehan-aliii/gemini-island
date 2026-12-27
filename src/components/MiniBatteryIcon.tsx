interface MiniBatteryIconProps {
  percent: number;
  className?: string;
}

/**
 * Minimalist monochrome inline SVG battery glyph (~18px × 10px).
 * Shifts ONLY the tiny inner fill bar to soft low-tone coral/amber when <= 20%.
 */
export function MiniBatteryIcon({ percent, className = "" }: MiniBatteryIconProps) {
  const clamped = Math.max(0, Math.min(100, Math.round(percent)));
  const isLow = clamped <= 20;
  // Inner track spans x=2..13.5 (max width 11.5px)
  const fillWidth = Math.max(clamped > 0 ? 1.5 : 0, (clamped / 100) * 11.5);

  return (
    <svg
      width="18"
      height="10"
      viewBox="0 0 18 10"
      fill="none"
      aria-hidden="true"
      className={`shrink-0 ${className}`}
    >
      {/* Outer battery body */}
      <rect
        x="0.6"
        y="0.6"
        width="14.3"
        height="8.8"
        rx="2.4"
        stroke="currentColor"
        strokeWidth="1.1"
        strokeOpacity="0.58"
      />
      {/* Proportional inner fill */}
      {fillWidth > 0 && (
        <rect
          x="2"
          y="2"
          width={fillWidth}
          height="6"
          rx="1.2"
          fill={isLow ? "#F09B8E" : "currentColor"}
          fillOpacity={isLow ? 0.92 : 0.88}
        />
      )}
      {/* Positive terminal cap */}
      <rect
        x="15.8"
        y="3.1"
        width="1.6"
        height="3.8"
        rx="0.8"
        fill="currentColor"
        fillOpacity="0.5"
      />
    </svg>
  );
}
