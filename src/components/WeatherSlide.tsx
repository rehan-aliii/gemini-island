import { useEffect, useRef, useState } from "react";
import {
  ChevronDown,
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudMoon,
  CloudRain,
  CloudSnow,
  CloudSun,
  Droplets,
  MapPin,
  Moon,
  RefreshCw,
  Search,
  Star,
  Sun,
  Wind,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "framer-motion";
import * as ipc from "../lib/ipc";
import { formatTime12h } from "../lib/time";
import {
  convertTemp,
  formatLocationLabel,
  locationsMatch,
} from "../lib/weather";
import type {
  WeatherConfig,
  WeatherData,
  WeatherLocation,
  WeatherUnit,
} from "../types";

interface WeatherSlideProps {
  weather: WeatherData | null;
  config: WeatherConfig | null;
  loading: boolean;
  error: string | null;
  onRefresh: () => void;
  onSelectLocation: (loc: WeatherLocation) => void;
  onTogglePin: (loc: WeatherLocation) => void;
  onRemovePin: (loc: WeatherLocation) => void;
  onToggleUnit: (unit: WeatherUnit) => void;
}

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;

function WeatherGlyph({
  iconKey,
  code,
  isDay = true,
  className = "h-4 w-4",
}: {
  iconKey?: string;
  code?: number;
  isDay?: boolean;
  className?: string;
}) {
  if (iconKey) {
    switch (iconKey) {
      case "clear_day":
        return <Sun className={className} />;
      case "clear_night":
        return <Moon className={className} />;
      case "partly_cloudy_day":
        return <CloudSun className={className} />;
      case "partly_cloudy_night":
        return <CloudMoon className={className} />;
      case "cloudy":
        return <Cloud className={className} />;
      case "fog":
        return <CloudFog className={className} />;
      case "drizzle":
        return <CloudDrizzle className={className} />;
      case "rain":
        return <CloudRain className={className} />;
      case "snow":
        return <CloudSnow className={className} />;
      case "thunderstorm":
        return <CloudLightning className={className} />;
      default:
        break;
    }
  }
  const c = code ?? 0;
  if (c === 0 || c === 1) {
    return isDay ? <Sun className={className} /> : <Moon className={className} />;
  }
  if (c === 2) {
    return isDay ? <CloudSun className={className} /> : <CloudMoon className={className} />;
  }
  if (c === 3) return <Cloud className={className} />;
  if (c === 45 || c === 48) return <CloudFog className={className} />;
  if (c >= 51 && c <= 57) return <CloudDrizzle className={className} />;
  if ((c >= 61 && c <= 67) || (c >= 80 && c <= 82)) {
    return <CloudRain className={className} />;
  }
  if ((c >= 71 && c <= 77) || c === 85 || c === 86) {
    return <CloudSnow className={className} />;
  }
  if (c >= 95) return <CloudLightning className={className} />;
  return isDay ? <Sun className={className} /> : <Moon className={className} />;
}

export function WeatherSlide({
  weather,
  config,
  loading,
  error,
  onRefresh,
  onSelectLocation,
  onTogglePin,
  onRemovePin,
  onToggleUnit,
}: WeatherSlideProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<WeatherLocation[]>([]);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const unit: WeatherUnit = config?.unit === "C" ? "C" : "F";
  const pinned = config?.pinned ?? [];
  const activeLoc = weather?.location ?? config?.active ?? null;
  const activeLabel =
    weather?.locationLabel ??
    (activeLoc ? formatLocationLabel(activeLoc) : "Select location");
  const isActivePinned = Boolean(
    activeLoc && pinned.some((p) => locationsMatch(p, activeLoc)),
  );

  // Auto-focus search input when picker opens.
  useEffect(() => {
    if (!pickerOpen) return;
    const t = window.setTimeout(() => inputRef.current?.focus(), 60);
    return () => window.clearTimeout(t);
  }, [pickerOpen]);

  // Debounced Rust city/ZIP search.
  useEffect(() => {
    if (!pickerOpen) return;
    const trimmed = query.trim();
    if (trimmed.length < 2) {
      setResults([]);
      setSearching(false);
      setSearchError(null);
      return;
    }

    let cancelled = false;
    setSearching(true);
    setSearchError(null);
    const timer = window.setTimeout(() => {
      void ipc
        .searchWeatherLocations(trimmed)
        .then((res) => {
          if (cancelled) return;
          setResults(res);
          setSearchError(res.length === 0 ? "No matching locations" : null);
        })
        .catch(() => {
          if (cancelled) return;
          setResults([]);
          setSearchError("Search unavailable right now");
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 320);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, pickerOpen]);

  const handleChooseLocation = (loc: WeatherLocation) => {
    onSelectLocation(loc);
    setPickerOpen(false);
    setQuery("");
    setResults([]);
    setSearchError(null);
  };

  const displayTemp = (tempF: number) => convertTemp(tempF, unit);

  const tooltipText = weather
    ? `${weather.provider}${weather.isCached ? " (cached)" : ""} · Updated ${formatTime12h(new Date(weather.updatedAt))}`
    : "Refresh weather";

  const showLocationButton = (
    <motion.button
      type="button"
      whileTap={{ scale: 0.97 }}
      transition={{ duration: 0.18, ease: SMOOTH_EASE }}
      onClick={() => setPickerOpen((v) => !v)}
      data-no-swipe="true"
      className="group flex min-w-0 cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 -ml-1.5 text-[12px] font-semibold tracking-[-0.01em] text-white/82 transition-colors hover:bg-white/[0.10] hover:text-white"
      title="Change weather location"
    >
      <span className="truncate">{activeLabel}</span>
      <ChevronDown
        className={`h-3 w-3 shrink-0 text-white/55 transition-transform duration-200 group-hover:text-white/85 ${
          pickerOpen ? "rotate-180" : ""
        }`}
      />
    </motion.button>
  );

  return (
    <div className="relative h-full w-full overflow-hidden">
      <AnimatePresence mode="wait" initial={false}>
        {pickerOpen ? (
          <motion.div
            key="picker"
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.22, ease: SMOOTH_EASE }}
            data-no-swipe="true"
            className="flex h-full w-full flex-col justify-start gap-2.5 px-6 pb-3.5 pt-1.5"
          >
            {/* Header row */}
            <div className="flex items-center justify-between gap-2">
              {showLocationButton}
              <div className="flex items-center gap-1.5">
                {activeLoc && (
                  <button
                    type="button"
                    onClick={() => onTogglePin(activeLoc)}
                    title={isActivePinned ? "Unpin current city" : "Pin current city"}
                    className={`flex h-6 cursor-pointer items-center gap-1 rounded-full px-2 text-[10.5px] font-medium transition-colors ${
                      isActivePinned
                        ? "bg-white/[0.14] text-white/92"
                        : "text-white/55 hover:bg-white/[0.09] hover:text-white/85"
                    }`}
                  >
                    <Star
                      className={`h-3 w-3 ${isActivePinned ? "fill-white/90 text-white/90" : ""}`}
                    />
                    {isActivePinned ? "Pinned" : "Pin"}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setPickerOpen(false)}
                  aria-label="Close location picker"
                  className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/55 transition-colors hover:bg-white/[0.12] hover:text-white/92"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {/* Frosted search input */}
            <div className="flex items-center gap-2 rounded-full border border-white/[0.14] bg-white/[0.08] px-3 py-1.5 backdrop-blur-md">
              <Search className="h-3.5 w-3.5 shrink-0 text-white/52" />
              <input
                ref={inputRef}
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setPickerOpen(false);
                  } else if (e.key === "Enter" && results.length > 0) {
                    handleChooseLocation(results[0]);
                  }
                }}
                placeholder="Search city or ZIP…"
                className="w-full bg-transparent text-[12px] text-white/92 placeholder-white/42 outline-none"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => {
                    setQuery("");
                    setResults([]);
                    setSearchError(null);
                    inputRef.current?.focus();
                  }}
                  aria-label="Clear search"
                  className="flex h-4 w-4 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/45 hover:text-white/85"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            {/* Search results list OR saved/pinned chips */}
            {query.trim().length >= 2 ? (
              <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto pr-0.5">
                {searching && (
                  <div className="px-2 py-2 text-[11.5px] text-white/55">
                    Searching…
                  </div>
                )}
                {!searching && searchError && (
                  <div className="px-2 py-2 text-[11.5px] text-white/50">
                    {searchError}
                  </div>
                )}
                {!searching &&
                  results.map((loc, idx) => {
                    const label = formatLocationLabel(loc);
                    const isPinned = pinned.some((p) => locationsMatch(p, loc));
                    return (
                      <div
                        key={`${loc.lat}-${loc.lon}-${idx}`}
                        className="flex items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 transition-colors hover:bg-white/[0.10]"
                      >
                        <button
                          type="button"
                          onClick={() => handleChooseLocation(loc)}
                          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
                        >
                          <MapPin className="h-3.5 w-3.5 shrink-0 text-white/50" />
                          <div className="min-w-0">
                            <div className="truncate text-[12px] font-medium text-white/90">
                              {label}
                            </div>
                            {loc.country && (
                              <div className="truncate text-[10px] text-white/45">
                                {loc.country}
                              </div>
                            )}
                          </div>
                        </button>
                        <button
                          type="button"
                          onClick={() => onTogglePin(loc)}
                          title={isPinned ? "Unpin city" : "Pin city"}
                          className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/45 transition-colors hover:bg-white/[0.12] hover:text-white/90"
                        >
                          <Star
                            className={`h-3 w-3 ${isPinned ? "fill-white/88 text-white/88" : ""}`}
                          />
                        </button>
                      </div>
                    );
                  })}
              </div>
            ) : (
              <div className="flex flex-1 flex-col gap-2 pt-0.5">
                <span className="text-[10px] font-semibold uppercase tracking-[0.06em] text-white/42">
                  Saved Cities
                </span>
                {pinned.length === 0 ? (
                  <span className="text-[11.5px] text-white/48">
                    Search above and tap the star to pin favorite cities.
                  </span>
                ) : (
                  <div className="flex flex-wrap gap-1.5">
                    {pinned.map((loc, idx) => {
                      const isActive = Boolean(activeLoc && locationsMatch(loc, activeLoc));
                      const label = formatLocationLabel(loc);
                      return (
                        <div
                          key={`${loc.lat}-${loc.lon}-${idx}`}
                          className={`group flex items-center gap-1 rounded-full border pl-2.5 pr-1.5 py-1 text-[11.5px] transition-colors ${
                            isActive
                              ? "border-white/[0.24] bg-white/[0.15] text-white/96"
                              : "border-white/[0.10] bg-white/[0.06] text-white/78 hover:bg-white/[0.12] hover:text-white/94"
                          }`}
                        >
                          <button
                            type="button"
                            onClick={() => handleChooseLocation(loc)}
                            className="flex cursor-pointer items-center gap-1.5"
                          >
                            <Star
                              className={`h-2.5 w-2.5 ${
                                isActive ? "fill-white/92 text-white/92" : "fill-white/48 text-white/48"
                              }`}
                            />
                            <span className="whitespace-nowrap font-medium">{label}</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => onRemovePin(loc)}
                            aria-label={`Remove ${label}`}
                            className="ml-0.5 flex h-4 w-4 cursor-pointer items-center justify-center rounded-full text-white/38 transition-colors hover:bg-white/[0.16] hover:text-white/90"
                          >
                            <X className="h-2.5 w-2.5" />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
          </motion.div>
        ) : !weather ? (
          <motion.div
            key="empty"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.22, ease: SMOOTH_EASE }}
            className="flex h-full w-full flex-col items-center justify-center gap-2 px-6"
          >
            <Cloud className="h-6 w-6 text-white/45" />
            <span className="max-w-[360px] text-center text-[13px] font-medium text-white/75">
              {loading ? "Loading weather…" : error || "Weather unavailable"}
            </span>
            {!loading && (
              <div className="mt-1 flex items-center gap-2">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                  onClick={onRefresh}
                  data-no-swipe="true"
                  className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.12] px-3 py-1 text-[11px] font-semibold text-white/88 hover:bg-white/[0.18]"
                >
                  <RefreshCw className="h-3 w-3" />
                  Retry
                </motion.button>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                  onClick={() => setPickerOpen(true)}
                  data-no-swipe="true"
                  className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.08] px-3 py-1 text-[11px] font-medium text-white/75 hover:bg-white/[0.14] hover:text-white/92"
                >
                  <MapPin className="h-3 w-3" />
                  Pick city
                </motion.button>
              </div>
            )}
          </motion.div>
        ) : (
          <motion.div
            key="forecast"
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.24, ease: SMOOTH_EASE }}
            className="flex h-full w-full items-center justify-between gap-6 px-6 pb-4 pt-1.5"
          >
            {/* LEFT SIDE: Clickable location + unit/refresh controls + big temp + condition */}
            <div className="flex w-[198px] shrink-0 flex-col justify-between py-1">
              <div>
                <div className="flex items-center justify-between gap-1.5">
                  {showLocationButton}
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={() => onToggleUnit(unit === "F" ? "C" : "F")}
                      data-no-swipe="true"
                      title="Switch °F / °C"
                      className="flex h-5 cursor-pointer items-center justify-center rounded-full px-1.5 text-[10px] font-semibold tracking-tight text-white/55 transition-colors hover:bg-white/[0.12] hover:text-white/92"
                    >
                      °{unit}
                    </button>
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.94 }}
                      transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                      onClick={onRefresh}
                      data-no-swipe="true"
                      title={tooltipText}
                      aria-label="Refresh weather"
                      className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/45 transition-colors hover:bg-white/12 hover:text-white/90"
                    >
                      <RefreshCw className={`h-3 w-3 ${loading ? "animate-spin" : ""}`} />
                    </motion.button>
                  </div>
                </div>

                <div className="mt-2 flex items-start gap-2">
                  <span className="tabular-nums text-[54px] font-light leading-[0.92] tracking-[-0.04em] text-white/96 drop-shadow-[0_2px_12px_rgba(0,0,0,0.2)]">
                    {displayTemp(weather.currentTempF)}°
                  </span>
                  <WeatherGlyph
                    iconKey={weather.iconKey}
                    code={weather.code}
                    isDay={weather.isDay}
                    className="mt-1.5 h-6 w-6 text-white/82 stroke-[1.7]"
                  />
                </div>

                <div className="mt-1.5 flex items-center gap-1.5">
                  <span className="truncate text-[13.5px] font-semibold tracking-[-0.015em] text-white/90">
                    {weather.condition}
                  </span>
                  {weather.isCached && (
                    <span className="shrink-0 rounded-full bg-white/[0.10] px-1.5 py-0.5 text-[9px] font-medium text-white/58">
                      Cached
                    </span>
                  )}
                </div>
                <div className="tabular-nums mt-0.5 text-[11.5px] font-medium text-white/56">
                  Feels like {displayTemp(weather.feelsLikeF)}° · H:{displayTemp(weather.highF)}° L:{displayTemp(weather.lowF)}°
                </div>
              </div>

              {/* Minimal inline humidity & wind */}
              <div className="mt-4 flex items-center gap-4 text-[11.5px] font-medium text-white/68">
                <span className="tabular-nums flex items-center gap-1.5">
                  <Droplets className="h-3.5 w-3.5 text-white/56" />
                  {weather.humidityPct}%
                </span>
                <span className="tabular-nums flex items-center gap-1.5">
                  <Wind className="h-3.5 w-3.5 text-white/56" />
                  {weather.windMph} mph
                </span>
              </div>
            </div>

            {/* Subtle hairline vertical divider */}
            <div className="h-[172px] w-[1px] shrink-0 bg-white/12" />

            {/* RIGHT SIDE: Next 6 hours strip stacked above compact 4-day outlook */}
            <div className="flex min-w-0 flex-1 flex-col justify-between gap-4 py-1">
              {/* Next 6 hours (12-hour labels like 10 PM) */}
              <div className="grid grid-cols-6 gap-1">
                {weather.hourly.slice(0, 6).map((hr, idx) => (
                  <div
                    key={`${hr.timeLabel}-${idx}`}
                    className="flex flex-col items-center gap-1.5"
                  >
                    <span className="tabular-nums whitespace-nowrap text-[10px] font-medium text-white/56">
                      {hr.timeLabel}
                    </span>
                    <WeatherGlyph
                      iconKey={hr.iconKey}
                      code={hr.code}
                      isDay={hr.isDay}
                      className="h-4 w-4 text-white/84 stroke-[1.7]"
                    />
                    <span className="tabular-nums text-[12px] font-semibold text-white/92">
                      {displayTemp(hr.tempF)}°
                    </span>
                  </div>
                ))}
              </div>

              <div className="h-[1px] w-full bg-white/10" />

              {/* Compact 4-day outlook */}
              {(() => {
                const days = weather.daily.slice(0, 4);
                const weekMin = days.length ? Math.min(...days.map((d) => d.lowF)) : 0;
                const weekMax = days.length ? Math.max(...days.map((d) => d.highF)) : 1;
                const weekSpan = Math.max(1, weekMax - weekMin);
                return (
                  <div className="flex flex-col gap-2">
                    {days.map((day) => {
                      const leftPct = ((day.lowF - weekMin) / weekSpan) * 100;
                      const widthPct = Math.max(8, ((day.highF - day.lowF) / weekSpan) * 100);
                      return (
                        <div
                          key={day.dayLabel}
                          className="flex items-center gap-2.5 text-[11.5px]"
                        >
                          <span className="w-[40px] shrink-0 font-semibold text-white/88">
                            {day.dayLabel}
                          </span>
                          <div className="flex w-[48px] shrink-0 items-center gap-1 text-white/62">
                            <WeatherGlyph
                              iconKey={day.iconKey}
                              code={day.code}
                              isDay
                              className="h-3.5 w-3.5 text-white/78 stroke-[1.75]"
                            />
                            <span className="tabular-nums text-[10px] text-white/52">
                              {day.precipChance > 0 ? `${day.precipChance}%` : ""}
                            </span>
                          </div>
                          <span className="tabular-nums w-[26px] shrink-0 text-right font-medium text-white/56">
                            {displayTemp(day.lowF)}°
                          </span>
                          <div className="relative h-[4px] flex-1 overflow-hidden rounded-full bg-white/14">
                            <div
                              className="absolute top-0 bottom-0 rounded-full bg-white/78"
                              style={{
                                left: `${leftPct}%`,
                                width: `${widthPct}%`,
                              }}
                            />
                          </div>
                          <span className="tabular-nums w-[26px] shrink-0 font-semibold text-white/92">
                            {displayTemp(day.highF)}°
                          </span>
                        </div>
                      );
                    })}
                  </div>
                );
              })()}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
