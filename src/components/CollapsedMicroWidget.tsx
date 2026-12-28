import {
  Cloud,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  CloudSun,
  Moon,
  Sun,
  Zap,
} from "lucide-react";
import { MiniBatteryIcon } from "./MiniBatteryIcon";
import { convertTemp } from "../lib/weather";
import type {
  CalendarAgenda,
  CollapsedWidgetMode,
  PowerStatus,
  WeatherConfig,
  WeatherData,
} from "../types";

export const COLLAPSED_WIDGET_OPTIONS: Array<{
  id: CollapsedWidgetMode;
  label: string;
  shortLabel: string;
}> = [
  { id: "none", label: "Minimal (Eyes Only)", shortLabel: "Minimal" },
  { id: "weather", label: "Live Weather", shortLabel: "Weather" },
  { id: "next_event", label: "Next Event", shortLabel: "Next Event" },
  { id: "battery", label: "Battery %", shortLabel: "Battery %" },
  { id: "clock", label: "Mini Clock", shortLabel: "Clock" },
];

export interface NextEventInfo {
  title: string;
  countdown: string;
  label: string;
}

const SIX_HOURS_MS = 6 * 60 * 60 * 1000;

function eventStartMs(date: string, startSortKey: number): number | null {
  if (startSortKey > 1_000_000_000) {
    return startSortKey * 1000;
  }
  // Demo-mode HHMM fallback (e.g. 1330 -> 13:30 local on `date`).
  const parts = date.split("-").map(Number);
  if (parts.length !== 3 || parts.some((n) => Number.isNaN(n))) return null;
  const hh = Math.floor(startSortKey / 100);
  const mm = startSortKey % 100;
  const dt = new Date(parts[0], parts[1] - 1, parts[2], hh, mm, 0, 0);
  return Number.isNaN(dt.getTime()) ? null : dt.getTime();
}

export function formatCountdownCompact(diffMs: number): string {
  const totalMins = Math.ceil(diffMs / 60_000);
  if (totalMins <= 1) return "<1m";
  if (totalMins < 60) return `${totalMins}m`;
  const hrs = Math.floor(totalMins / 60);
  const mins = totalMins % 60;
  return mins === 0 ? `${hrs}h` : `${hrs}h ${mins}m`;
}

function compactEventTitle(raw: string): string {
  const clean = raw.trim();
  if (clean.length <= 10) return clean;
  // Prefer the first short word/code (e.g. "Lab Session" -> "Lab", "CS 2340" -> "CS 2340")
  const firstWord = clean.split(/\s+/)[0] ?? clean;
  if (firstWord.length >= 2 && firstWord.length <= 9) {
    return firstWord;
  }
  return `${clean.slice(0, 9).trimEnd()}…`;
}

export function getNextEventCountdown(
  agenda: CalendarAgenda,
  nowMs: number,
): NextEventInfo | null {
  if (!agenda.connected || agenda.events.length === 0) return null;
  let best: { title: string; startMs: number } | null = null;
  for (const evt of agenda.events) {
    if (evt.isAllDay) continue;
    const startMs = eventStartMs(evt.date, evt.startSortKey);
    if (startMs === null) continue;
    const diff = startMs - nowMs;
    if (diff > 0 && diff <= SIX_HOURS_MS) {
      if (!best || startMs < best.startMs) {
        best = { title: evt.title, startMs };
      }
    }
  }
  if (!best) return null;
  const countdown = formatCountdownCompact(best.startMs - nowMs);
  const title = compactEventTitle(best.title);
  return {
    title,
    countdown,
    label: `${title} · ${countdown}`,
  };
}

export function formatMiniClock(nowMs: number): string {
  const d = new Date(nowMs);
  let hours = d.getHours() % 12;
  if (hours === 0) hours = 12;
  const mins = String(d.getMinutes()).padStart(2, "0");
  return `${hours}:${mins}`;
}

function WeatherGlyph({ iconKey, isDay }: { iconKey: string; isDay: boolean }) {
  const cls = "h-3.5 w-3.5 shrink-0 text-white/86 stroke-[1.9]";
  switch (iconKey) {
    case "clear":
    case "clear_day":
      return isDay ? <Sun className={cls} /> : <Moon className={cls} />;
    case "clear_night":
      return <Moon className={cls} />;
    case "partly-cloudy":
    case "partly_cloudy_day":
    case "partly_cloudy_night":
      return isDay ? <CloudSun className={cls} /> : <Moon className={cls} />;
    case "cloudy":
      return <Cloud className={cls} />;
    case "fog":
      return <CloudFog className={cls} />;
    case "rain":
    case "drizzle":
      return <CloudRain className={cls} />;
    case "snow":
      return <CloudSnow className={cls} />;
    case "thunder":
    case "thunderstorm":
      return <CloudLightning className={cls} />;
    default:
      return isDay ? <CloudSun className={cls} /> : <Cloud className={cls} />;
  }
}

export function resolveCollapsedWidgetAvailability(
  mode: CollapsedWidgetMode,
  weather: WeatherData | null,
  agenda: CalendarAgenda,
  powerStatus: PowerStatus,
  nowMs: number,
): CollapsedWidgetMode {
  switch (mode) {
    case "weather":
      return weather ? "weather" : "none";
    case "next_event":
      return getNextEventCountdown(agenda, nowMs) ? "next_event" : "none";
    case "battery":
      return powerStatus.hasBattery && powerStatus.batteryPercent !== null
        ? "battery"
        : "none";
    case "clock":
      return "clock";
    default:
      return "none";
  }
}

interface CollapsedMicroWidgetProps {
  mode: CollapsedWidgetMode;
  weather: WeatherData | null;
  weatherConfig: WeatherConfig | null;
  agenda: CalendarAgenda;
  powerStatus: PowerStatus;
  nowMs: number;
  preview?: boolean;
}

export function CollapsedMicroWidget({
  mode,
  weather,
  weatherConfig,
  agenda,
  powerStatus,
  nowMs,
  preview = false,
}: CollapsedMicroWidgetProps) {
  if (mode === "none") return null;

  const textCls = preview
    ? "tabular-nums whitespace-nowrap text-[10px] font-semibold tracking-[-0.015em] text-white/88"
    : "tabular-nums whitespace-nowrap text-[12px] font-semibold tracking-[-0.015em] text-white/90 drop-shadow-[0_1px_2px_rgba(0,0,0,0.28)]";

  if (mode === "weather") {
    if (!weather) {
      return preview ? (
        <span className={`${textCls} text-white/50`}>72°</span>
      ) : null;
    }
    const unit = weatherConfig?.unit === "C" ? "C" : "F";
    const temp = convertTemp(weather.currentTempF, unit);
    return (
      <span className="flex items-center gap-1.5">
        <WeatherGlyph iconKey={weather.iconKey} isDay={weather.isDay} />
        <span className={textCls}>{temp}°</span>
      </span>
    );
  }

  if (mode === "next_event") {
    const next = getNextEventCountdown(agenda, nowMs);
    if (!next) {
      return preview ? (
        <span className={`${textCls} text-white/48`}>Lab · 14m</span>
      ) : null;
    }
    return (
      <span className="flex min-w-0 items-center gap-1">
        <span className={`${textCls} max-w-[74px] truncate`}>{next.title}</span>
        <span className="text-[10px] text-white/45">·</span>
        <span className={`${textCls} text-white/76`}>{next.countdown}</span>
      </span>
    );
  }

  if (mode === "battery") {
    const pct =
      powerStatus.hasBattery && powerStatus.batteryPercent !== null
        ? Math.round(powerStatus.batteryPercent)
        : preview
          ? 84
          : null;
    if (pct === null) return null;
    return (
      <span className="flex items-center gap-1 text-white/88">
        <MiniBatteryIcon percent={pct} />
        {powerStatus.onAc && (
          <Zap
            className="h-2.5 w-2.5 shrink-0 text-emerald-300/90"
            fill="currentColor"
          />
        )}
        <span className={textCls}>{pct}%</span>
      </span>
    );
  }

  if (mode === "clock") {
    return <span className={textCls}>{formatMiniClock(nowMs)}</span>;
  }

  return null;
}
