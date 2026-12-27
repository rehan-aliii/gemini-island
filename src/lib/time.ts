/**
 * Consistent 12-hour clock formatting utilities for Gemini Island.
 * Never outputs leading zeros on single-digit hours (e.g. "9:48", "9 PM", "2:30 PM").
 */

export interface Clock12Parts {
  time: string; // e.g. "9:48"
  period: "AM" | "PM";
}

export function formatClock12hParts(date: Date): Clock12Parts {
  const rawHour = date.getHours();
  const period: "AM" | "PM" = rawHour >= 12 ? "PM" : "AM";
  const hour12 = rawHour % 12 === 0 ? 12 : rawHour % 12;
  const min = date.getMinutes().toString().padStart(2, "0");
  return { time: `${hour12}:${min}`, period };
}

export function formatTime12h(date: Date): string {
  const { time, period } = formatClock12hParts(date);
  return `${time} ${period}`;
}

export function formatHour12h(hour24: number): string {
  const h = ((hour24 % 24) + 24) % 24;
  const period = h >= 12 ? "PM" : "AM";
  const h12 = h % 12 === 0 ? 12 : h % 12;
  return `${h12} ${period}`;
}

export function formatElapsedClock(secs: number): string {
  const total = Math.max(0, Math.floor(secs));
  const hours = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const remSecs = total % 60;
  if (hours > 0) {
    return `${hours}:${mins.toString().padStart(2, "0")}:${remSecs.toString().padStart(2, "0")}`;
  }
  return `${mins.toString().padStart(2, "0")}:${remSecs.toString().padStart(2, "0")}`;
}

export function formatDurationCompact(secs: number): string {
  const total = Math.max(0, Math.floor(secs));
  const hours = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  if (hours > 0) {
    return `${hours}h ${mins}m`;
  }
  return `${mins}m`;
}
