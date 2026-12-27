import type { WeatherLocation, WeatherUnit } from "../types";

export const WEATHER_REFRESH_MS = 20 * 60 * 1000;

export function convertTemp(tempF: number, unit: WeatherUnit): number {
  if (unit === "C") {
    return Math.round(((tempF - 32) * 5) / 9);
  }
  return Math.round(tempF);
}

export function formatLocationLabel(loc: WeatherLocation): string {
  const name = loc.name.trim();
  const region = loc.region.trim();
  const country = loc.country.trim();
  if (region && country.toUpperCase() === "US") {
    return `${name}, ${region}`;
  }
  if (region && region.toLowerCase() !== name.toLowerCase()) {
    return `${name}, ${region}`;
  }
  if (country) {
    return `${name}, ${country}`;
  }
  return name;
}

export function locationsMatch(a: WeatherLocation, b: WeatherLocation): boolean {
  return Math.abs(a.lat - b.lat) < 0.01 && Math.abs(a.lon - b.lon) < 0.01;
}
