import { useCallback, useEffect, useRef, useState, type PointerEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Bell,
  Check,
  Crop,
  Keyboard,
  MapPin,
  MonitorOff,
  Search,
  Smartphone,
  Sparkles,
  X,
} from "lucide-react";
import { CompanionEyes, type CompanionReaction } from "./CompanionFace";
import * as ipc from "../lib/ipc";
import { formatLocationLabel, locationsMatch } from "../lib/weather";
import {
  GLASS_PRESETS,
  ISLAND_GEOMETRY,
  normalizePositionPreset,
  type AiProviderId,
  type AppPreferences,
  type AudioSnapshot,
  type CollapsedWidgetMode,
  type GlassPreset,
  type IslandTheme,
  type PositionPreset,
  type WeatherConfig,
  type WeatherLocation,
  type WeatherUnit,
  type WindowOffsets,
} from "../types";

interface OnboardingWizardProps {
  theme: IslandTheme;
  backdropUrl: string | null;
  offsets: WindowOffsets;
  audio: AudioSnapshot;
  preferences: AppPreferences;
  weatherConfig: WeatherConfig | null;
  demoMode: boolean;
  initialStep?: number;
  onChangePlacement: (preset: PositionPreset) => void;
  onChangePreferences: (next: Partial<AppPreferences>) => void;
  onSelectWeatherLocation: (loc: WeatherLocation) => void;
  onToggleWeatherUnit: (unit: WeatherUnit) => void;
  onFinish: () => void;
  onSkip: () => void;
}

const ONBOARDING_AI_CHOICES: Array<{ id: AiProviderId; label: string }> = [
  { id: "gemini", label: "Gemini" },
  { id: "chatgpt", label: "ChatGPT" },
  { id: "claude", label: "Claude" },
  { id: "perplexity", label: "Perplexity" },
  { id: "grok", label: "Grok" },
  { id: "custom", label: "Other" },
];

const GLASS_PRESET_CHOICES: GlassPreset[] = ["clear", "smoked", "frosted"];

const WIDGET_CHOICES: Array<{ id: CollapsedWidgetMode; label: string }> = [
  { id: "none", label: "Eyes Only" },
  { id: "weather", label: "Weather" },
  { id: "next_event", label: "Next Event" },
  { id: "battery", label: "Battery %" },
  { id: "clock", label: "Clock" },
];

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;

const TOTAL_STEPS = 4;

const NOISE_SVG_DATA_URL =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='120' height='120' viewBox='0 0 120 120'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.85' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='120' height='120' filter='url(%23n)' opacity='1'/%3E%3C/svg%3E\")";

interface PlacementZone {
  id: PositionPreset;
  label: string;
  directionHint: string;
  zoneClass: string;
  pillClass: string;
  cardArrow: "up" | "down" | "left" | "right";
}

const PLACEMENT_ZONES: PlacementZone[] = [
  {
    id: "top-left",
    label: "Top Left",
    directionHint: "Expands down · Stretches right",
    zoneClass: "left-3 top-2.5",
    pillClass: "h-3 w-9",
    cardArrow: "down",
  },
  {
    id: "top-middle",
    label: "Top Middle",
    directionHint: "Expands down · Stretches outward",
    zoneClass: "left-1/2 top-2.5 -translate-x-1/2",
    pillClass: "h-3 w-10",
    cardArrow: "down",
  },
  {
    id: "top-right",
    label: "Top Right",
    directionHint: "Expands down · Stretches left",
    zoneClass: "right-3 top-2.5",
    pillClass: "h-3 w-9",
    cardArrow: "down",
  },
  {
    id: "left-side",
    label: "Left Side",
    directionHint: "Expands right · Centered vertically",
    zoneClass: "left-3 top-1/2 -translate-y-1/2",
    pillClass: "h-7 w-3",
    cardArrow: "right",
  },
  {
    id: "right-side",
    label: "Right Side",
    directionHint: "Expands left · Centered vertically",
    zoneClass: "right-3 top-1/2 -translate-y-1/2",
    pillClass: "h-7 w-3",
    cardArrow: "left",
  },
  {
    id: "bottom-left",
    label: "Bottom Left",
    directionHint: "Expands up · Stretches right",
    zoneClass: "bottom-[6px] left-3",
    pillClass: "h-3 w-9",
    cardArrow: "up",
  },
  {
    id: "bottom-right",
    label: "Bottom Right",
    directionHint: "Expands up · Stretches left",
    zoneClass: "bottom-[6px] right-3",
    pillClass: "h-3 w-9",
    cardArrow: "up",
  },
];

const FEATURE_CARDS = [
  {
    icon: Sparkles,
    title: "Expressive Companion & Glass",
    body: "Eyes react to music, volume, charging, and idle naps—and the pill automatically hides during fullscreen games and videos.",
  },
  {
    icon: Crop,
    title: "Snip, Convert & Compress",
    body: "Take a quick screenshot straight into the Tray, or drop images, PDFs, CSVs, and docs to convert, merge, zip, or shrink offline.",
  },
  {
    icon: Smartphone,
    title: "Instant Phone Transfer",
    body: "Two-way Wi-Fi transfer—beam files, screenshots, or links between your laptop and phone via QR with no apps or cloud.",
  },
  {
    icon: Bell,
    title: "Tasks, Reminders & Focus",
    body: "Flip on Remind Me for gentle hourly nudges, track focus with a live sand timer, control media & volume, and check weather.",
  },
] as const;

const STEP_VARIANTS = {
  enter: (direction: number) => ({
    x: direction >= 0 ? 18 : -18,
    opacity: 0,
  }),
  center: {
    x: 0,
    opacity: 1,
  },
  exit: (direction: number) => ({
    x: direction >= 0 ? -18 : 18,
    opacity: 0,
  }),
};

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function OnboardingWizard({
  theme,
  backdropUrl,
  offsets,
  audio: _audio,
  preferences,
  weatherConfig,
  demoMode,
  initialStep = 0,
  onChangePlacement,
  onChangePreferences,
  onSelectWeatherLocation,
  onToggleWeatherUnit,
  onFinish,
  onSkip,
}: OnboardingWizardProps) {
  const clampedInitial = Math.max(0, Math.min(TOTAL_STEPS - 1, initialStep));
  const [step, setStep] = useState(clampedInitial);
  const [direction, setDirection] = useState(1);
  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [look, setLook] = useState({ x: 0, y: 0 });
  const [orbHovered, setOrbHovered] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [orbReaction, setOrbReaction] = useState<CompanionReaction | null>(null);

  // Step 4 Weather location search state
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<WeatherLocation[]>([]);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);

  const cardRef = useRef<HTMLDivElement>(null);
  const reactionIdRef = useRef(0);
  const launchTimerRef = useRef<number | undefined>(undefined);

  const activePreset = normalizePositionPreset(offsets.positionPreset);
  const activeZone =
    PLACEMENT_ZONES.find((z) => z.id === activePreset) ?? PLACEMENT_ZONES[5];
  const isGlass = theme === "glass";
  const glassPresetKey: GlassPreset =
    preferences.glassPreset === "smoked" || preferences.glassPreset === "frosted"
      ? preferences.glassPreset
      : "clear";
  const glassSpec = GLASS_PRESETS[glassPresetKey];
  const glassBlur = Math.max(0, Math.min(32, preferences.blurStrength ?? glassSpec.defaultBlur));
  const glassOpacityAlpha = Math.max(
    0.1,
    Math.min(0.9, (preferences.glassOpacity ?? glassSpec.defaultOpacity) / 100),
  );

  const unit: WeatherUnit = weatherConfig?.unit === "C" ? "C" : "F";
  const activeLocation = weatherConfig?.active ?? null;
  const activeLocationLabel = activeLocation
    ? formatLocationLabel(activeLocation)
    : "Choose a city or ZIP";

  // Hydrate live Windows Startup registry setting.
  useEffect(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc
      .getAutostartEnabled()
      .then(setAutostart)
      .catch(() => {});
  }, [demoMode]);

  useEffect(() => {
    return () => {
      window.clearTimeout(launchTimerRef.current);
    };
  }, []);

  // Debounced city / ZIP search via existing Rust command.
  useEffect(() => {
    if (step !== 3) return;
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
      if (!isTauriEnv()) {
        setSearching(false);
        return;
      }
      void ipc
        .searchWeatherLocations(trimmed)
        .then((res) => {
          if (cancelled) return;
          setResults(res.slice(0, 5));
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
  }, [query, step]);

  const handlePointerMove = useCallback((e: PointerEvent<HTMLDivElement>) => {
    const el = cardRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + 110;
    setLook({
      x: Math.max(-1, Math.min(1, (e.clientX - cx) / (rect.width * 0.42))),
      y: Math.max(-1, Math.min(1, (e.clientY - cy) / 170)),
    });
  }, []);

  const handleToggleAutostart = async () => {
    if (autostartBusy) return;
    const next = !autostart;
    setAutostart(next);
    if (!isTauriEnv() || demoMode) return;
    setAutostartBusy(true);
    try {
      const saved = await ipc.setAutostartEnabled(next);
      setAutostart(saved);
    } catch {
      setAutostart(!next);
    } finally {
      setAutostartBusy(false);
    }
  };

  const handleSelectGlassPreset = (preset: GlassPreset) => {
    const spec = GLASS_PRESETS[preset];
    onChangePreferences({
      glassPreset: preset,
      blurStrength: spec.defaultBlur,
      glassOpacity: spec.defaultOpacity,
    });
  };

  const goToStep = (next: number) => {
    const target = Math.max(0, Math.min(TOTAL_STEPS - 1, next));
    if (target === step) return;
    setDirection(target > step ? 1 : -1);
    setStep(target);
  };

  const handleLaunchClick = () => {
    if (launching) return;
    setLaunching(true);
    reactionIdRef.current += 1;
    setOrbReaction({ id: reactionIdRef.current, kind: "happy" });
    launchTimerRef.current = window.setTimeout(() => {
      onFinish();
    }, 460);
  };

  const handlePickLocation = (loc: WeatherLocation) => {
    onSelectWeatherLocation(loc);
    setQuery("");
    setResults([]);
    setSearchError(null);
  };

  // Keyboard support (Esc to skip).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (query.trim()) {
          setQuery("");
          setResults([]);
        } else {
          onSkip();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onSkip, query]);

  const cardShadow = isGlass
    ? "inset 0 1px 0 rgba(255,255,255,0.18), inset 0 -1px 0 rgba(255,255,255,0.06), 0 18px 46px rgba(0,0,0,0.40), 0 4px 12px rgba(0,0,0,0.24)"
    : "inset 0 1px 0 rgba(255,255,255,0.10), 0 20px 48px rgba(0,0,0,0.68)";

  const renderDirectionBadge = () => {
    const CardArrowIcon =
      activeZone.cardArrow === "up"
        ? ArrowUp
        : activeZone.cardArrow === "down"
          ? ArrowDown
          : activeZone.cardArrow === "left"
            ? ArrowLeft
            : ArrowRight;

    return (
      <div className="flex items-center gap-1.5 rounded-full bg-white/[0.08] px-2.5 py-0.5 text-[10px] font-medium text-white/82 ring-1 ring-white/[0.12]">
        <CardArrowIcon className="h-2.5 w-2.5 text-white/76" />
        <span>{activeZone.directionHint}</span>
      </div>
    );
  };

  const renderPreviewArrows = (zone: PlacementZone) => {
    const base = "pointer-events-none absolute flex items-center justify-center text-white/70";
    switch (zone.id) {
      case "bottom-left":
        return (
          <>
            <span className={`${base} bottom-[26px] left-[25px]`}>
              <ArrowUp className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} bottom-[9px] left-[55px]`}>
              <ArrowRight className="h-2.5 w-2.5" />
            </span>
          </>
        );
      case "bottom-right":
        return (
          <>
            <span className={`${base} bottom-[26px] right-[25px]`}>
              <ArrowUp className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} bottom-[9px] right-[55px]`}>
              <ArrowLeft className="h-2.5 w-2.5" />
            </span>
          </>
        );
      case "top-left":
        return (
          <>
            <span className={`${base} left-[25px] top-[28px]`}>
              <ArrowDown className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} left-[55px] top-[13px]`}>
              <ArrowRight className="h-2.5 w-2.5" />
            </span>
          </>
        );
      case "top-middle":
        return (
          <>
            <span className={`${base} left-1/2 top-[28px] -translate-x-1/2`}>
              <ArrowDown className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} left-[calc(50%-38px)] top-[13px]`}>
              <ArrowLeft className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} left-[calc(50%+28px)] top-[13px]`}>
              <ArrowRight className="h-2.5 w-2.5" />
            </span>
          </>
        );
      case "top-right":
        return (
          <>
            <span className={`${base} right-[25px] top-[28px]`}>
              <ArrowDown className="h-2.5 w-2.5" />
            </span>
            <span className={`${base} right-[55px] top-[13px]`}>
              <ArrowLeft className="h-2.5 w-2.5" />
            </span>
          </>
        );
      case "left-side":
        return (
          <span className={`${base} left-[30px] top-1/2 -translate-y-1/2`}>
            <ArrowRight className="h-2.5 w-2.5" />
          </span>
        );
      case "right-side":
        return (
          <span className={`${base} right-[30px] top-1/2 -translate-y-1/2`}>
            <ArrowLeft className="h-2.5 w-2.5" />
          </span>
        );
    }
  };

  return (
    <div className="flex h-screen w-screen items-center justify-center bg-transparent">
      <motion.div
        ref={cardRef}
        initial={{ opacity: 0, scale: 0.96, y: 6 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        exit={{ opacity: 0, scale: 0.95, y: 6 }}
        transition={{ duration: 0.34, ease: SMOOTH_EASE }}
        onPointerMove={handlePointerMove}
        onPointerLeave={() => setLook({ x: 0, y: 0 })}
        style={{
          width: ISLAND_GEOMETRY.onboardingCardWidth,
          height: ISLAND_GEOMETRY.onboardingCardHeight,
          borderRadius: 28,
          border: isGlass
            ? `1px solid ${glassSpec.rimBorder}`
            : "1px solid rgba(255, 255, 255, 0.14)",
          backgroundColor: isGlass
            ? `rgba(${glassSpec.baseRgb}, ${glassOpacityAlpha.toFixed(2)})`
            : "rgba(9, 10, 12, 0.94)",
          boxShadow: cardShadow,
          transition:
            "background-color 280ms cubic-bezier(0.22,1,0.36,1), border-color 280ms cubic-bezier(0.22,1,0.36,1)",
        }}
        className="relative flex flex-col overflow-hidden"
      >
        {/* Live-preview frosted glass backdrop synced to selected preset */}
        {isGlass && backdropUrl && (
          <img
            src={backdropUrl}
            alt=""
            aria-hidden="true"
            draggable={false}
            style={{
              position: "absolute",
              inset: -ISLAND_GEOMETRY.onboardingShadowPad,
              width:
                ISLAND_GEOMETRY.onboardingCardWidth +
                ISLAND_GEOMETRY.onboardingShadowPad * 2,
              height:
                ISLAND_GEOMETRY.onboardingCardHeight +
                ISLAND_GEOMETRY.onboardingShadowPad * 2,
              maxWidth: "none",
              objectFit: "fill",
              filter: `blur(${glassBlur}px) saturate(${glassSpec.saturate}%) brightness(${glassSpec.brightness})`,
              transition: "filter 280ms cubic-bezier(0.22,1,0.36,1)",
              pointerEvents: "none",
            }}
          />
        )}

        {isGlass && (
          <>
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0"
              style={{
                background: glassSpec.washGradient,
                transition: "background 280ms cubic-bezier(0.22,1,0.36,1)",
              }}
            />
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0"
              style={{
                backgroundImage: NOISE_SVG_DATA_URL,
                backgroundSize: "120px 120px",
                opacity: glassPresetKey === "frosted" ? 0.036 : 0.022,
              }}
            />
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-x-10 top-0 h-[1px]"
              style={{
                background: glassSpec.topHighlight,
              }}
            />
          </>
        )}

        {/* Top Bar: Subtle brand mark + muted Skip button */}
        <div className="relative z-10 flex h-10 shrink-0 items-center justify-between px-6 pt-1.5">
          <div className="flex items-center gap-2 text-[11px] font-medium tracking-[-0.01em] text-white/52">
            <span>Gemini Island</span>
            <span className="rounded-full bg-white/[0.10] px-1.5 py-[1px] text-[9.5px] font-semibold text-white/78 ring-1 ring-white/[0.14]">
              2.0
            </span>
            <span className="text-white/25">·</span>
            <span className="tabular-nums text-white/44">
              {step + 1} of {TOTAL_STEPS}
            </span>
          </div>

          <button
            type="button"
            onClick={onSkip}
            className="cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-medium text-white/48 transition-colors hover:bg-white/[0.08] hover:text-white/85"
          >
            Skip
          </button>
        </div>

        {/* Step Content Area */}
        <div className="relative z-10 min-h-0 flex-1 overflow-hidden px-6">
          <AnimatePresence mode="wait" custom={direction} initial={false}>
            {step === 0 && (
              <motion.div
                key="step-welcome"
                custom={direction}
                variants={STEP_VARIANTS}
                initial="enter"
                animate="center"
                exit="exit"
                transition={{ duration: 0.3, ease: SMOOTH_EASE }}
                className="flex h-full flex-col items-center justify-center pb-1 text-center"
              >
                {/* Interactive 72px black eye orb */}
                <motion.div
                  onMouseEnter={() => setOrbHovered(true)}
                  onMouseLeave={() => setOrbHovered(false)}
                  whileHover={{ scale: 1.04 }}
                  transition={{ type: "spring", stiffness: 240, damping: 20 }}
                  style={{
                    width: 72,
                    height: 72,
                    backgroundColor: "#050507",
                    boxShadow:
                      "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(255,255,255,0.18), 0 12px 28px rgba(0,0,0,0.42)",
                  }}
                  className="mb-4 flex items-center justify-center rounded-full"
                >
                  <CompanionEyes
                    variant="ready"
                    hovered={orbHovered}
                    lookX={look.x}
                    lookY={look.y}
                    reaction={orbReaction}
                  />
                </motion.div>

                <div className="flex items-center justify-center gap-2">
                  <h1 className="text-[24px] font-semibold tracking-[-0.03em] text-white/96">
                    Welcome to Gemini Island
                  </h1>
                  <span className="rounded-full bg-white/[0.12] px-2 py-0.5 text-[11px] font-semibold tracking-[-0.01em] text-white/90 ring-1 ring-white/[0.20] backdrop-blur-md">
                    2.0
                  </span>
                </div>
                <p className="mt-2 max-w-[430px] text-[12.5px] leading-relaxed text-white/64">
                  A lightweight frosted-glass companion for Windows 11—stay
                  focused, move files faster, and keep essentials one glance
                  away.
                </p>

                {/* Autostart toggle */}
                <button
                  type="button"
                  onClick={() => void handleToggleAutostart()}
                  disabled={autostartBusy}
                  className="mt-5 flex w-full max-w-[320px] cursor-pointer items-center justify-between rounded-2xl bg-black/22 px-4 py-2.5 text-left ring-1 ring-white/[0.11] transition-colors hover:bg-black/30"
                >
                  <span className="text-[12px] font-medium text-white/84">
                    Start automatically with Windows
                  </span>
                  <span
                    className={`relative flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 ${
                      autostart ? "bg-emerald-400/85" : "bg-white/18"
                    }`}
                  >
                    <span
                      className={`h-4 w-4 rounded-full bg-white shadow transition-transform duration-200 ${
                        autostart ? "translate-x-4" : "translate-x-0"
                      }`}
                    />
                  </span>
                </button>

                {/* Primary Get Started pill */}
                <motion.button
                  type="button"
                  whileHover={{ scale: 1.02 }}
                  whileTap={{ scale: 0.97 }}
                  transition={{ duration: 0.2, ease: SMOOTH_EASE }}
                  onClick={() => goToStep(1)}
                  className="mt-5 flex cursor-pointer items-center gap-2 rounded-full bg-white px-6 py-2.5 text-[13px] font-semibold text-[#0c0d12] shadow-[0_8px_22px_rgba(255,255,255,0.16)] transition-opacity hover:opacity-92"
                >
                  <span>Get Started</span>
                  <ArrowRight className="h-3.5 w-3.5" />
                </motion.button>
              </motion.div>
            )}

            {step === 1 && (
              <motion.div
                key="step-layout"
                custom={direction}
                variants={STEP_VARIANTS}
                initial="enter"
                animate="center"
                exit="exit"
                transition={{ duration: 0.3, ease: SMOOTH_EASE }}
                className="island-scroll flex h-full flex-col items-center justify-center overflow-y-auto pb-0.5 pr-0.5"
              >
                <h2 className="text-[20px] font-semibold tracking-[-0.025em] text-white/96">
                  Pick your spot &amp; style
                </h2>
                <p className="mt-0.5 text-[11.5px] text-white/56">
                  Preview glass presets live and choose what sits beside the eyes.
                </p>

                {/* Interactive mini-monitor diagram with all 7 clickable placement zones */}
                <div className="mt-3 flex w-full max-w-[464px] flex-col items-center">
                  <div className="relative h-[142px] w-full overflow-hidden rounded-2xl bg-gradient-to-br from-white/[0.09] via-white/[0.03] to-black/42 shadow-[inset_0_1px_0_rgba(255,255,255,0.16)] ring-1 ring-white/[0.18]">
                    {/* Faint Windows taskbar strip */}
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-x-0 bottom-0 flex h-[23px] items-center justify-center gap-2 border-t border-white/[0.10] bg-white/[0.06]"
                    >
                      <span className="h-2 w-2 rounded-[2px] bg-white/18" />
                      <span className="h-2 w-2 rounded-[2px] bg-white/14" />
                      <span className="h-2 w-2 rounded-[2px] bg-white/14" />
                      <span className="h-2 w-2 rounded-[2px] bg-white/14" />
                    </div>

                    {/* Center readout showing selected spot + directions */}
                    <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1.5 pb-4">
                      <span className="text-[13.5px] font-semibold tracking-[-0.015em] text-white/92">
                        {activeZone.label}
                      </span>
                      {renderDirectionBadge()}
                    </div>

                    {/* Directional expansion arrows around active pill */}
                    {renderPreviewArrows(activeZone)}

                    {/* 7 clickable placement zones */}
                    {PLACEMENT_ZONES.map((zone) => {
                      const selected = zone.id === activePreset;
                      return (
                        <button
                          key={zone.id}
                          type="button"
                          aria-label={`Place pill at ${zone.label}`}
                          aria-pressed={selected}
                          title={zone.label}
                          onClick={() => onChangePlacement(zone.id)}
                          className={`group absolute flex cursor-pointer items-center justify-center rounded-full p-1 transition-transform duration-200 hover:scale-110 active:scale-95 ${zone.zoneClass}`}
                        >
                          <span
                            className={`block rounded-full transition-all duration-200 ${zone.pillClass} ${
                              selected
                                ? "bg-white/95 shadow-[0_0_16px_rgba(255,255,255,0.78),inset_0_1px_0_rgba(255,255,255,0.9)] ring-2 ring-white/45"
                                : "bg-white/[0.18] ring-1 ring-white/[0.20] backdrop-blur-sm group-hover:bg-white/[0.48]"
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
                    <div className="h-[5px] w-10 rounded-b-md bg-white/24" />
                    <div className="h-[2.5px] w-20 rounded-full bg-white/20" />
                  </div>
                </div>

                {/* Inline Glass Preset pills (live preview on onboarding card) */}
                <div className="mt-2.5 flex w-full max-w-[464px] items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/[0.11]">
                  <span className="shrink-0 text-[11px] font-medium text-white/70">
                    Glass Style
                  </span>
                  <div className="flex items-center gap-1.5">
                    {GLASS_PRESET_CHOICES.map((preset) => {
                      const selected = glassPresetKey === preset;
                      return (
                        <button
                          key={preset}
                          type="button"
                          onClick={() => handleSelectGlassPreset(preset)}
                          className={`cursor-pointer rounded-full px-2.5 py-1 text-[10.5px] font-semibold transition-all duration-200 ${
                            selected
                              ? "bg-white text-[#0c0d12] shadow-[0_2px_10px_rgba(255,255,255,0.2)]"
                              : "bg-white/[0.07] text-white/70 ring-1 ring-white/[0.08] hover:bg-white/[0.14] hover:text-white"
                          }`}
                        >
                          {GLASS_PRESETS[preset].label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Compact Collapsed Pill Widget selector */}
                <div className="mt-2 flex w-full max-w-[464px] items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/[0.11]">
                  <span className="shrink-0 text-[11px] font-medium text-white/70">
                    Pill Widget
                  </span>
                  <div className="flex flex-wrap items-center justify-end gap-1">
                    {WIDGET_CHOICES.map((w) => {
                      const selected = preferences.collapsedWidget === w.id;
                      return (
                        <button
                          key={w.id}
                          type="button"
                          onClick={() => onChangePreferences({ collapsedWidget: w.id })}
                          className={`cursor-pointer rounded-full px-2 py-0.5 text-[10.5px] font-semibold transition-all duration-200 ${
                            selected
                              ? "bg-white text-[#0c0d12]"
                              : "bg-white/[0.07] text-white/68 hover:bg-white/[0.14] hover:text-white"
                          }`}
                        >
                          {w.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </motion.div>
            )}

            {step === 2 && (
              <motion.div
                key="step-guide"
                custom={direction}
                variants={STEP_VARIANTS}
                initial="enter"
                animate="center"
                exit="exit"
                transition={{ duration: 0.3, ease: SMOOTH_EASE }}
                className="island-scroll flex h-full flex-col items-center justify-center overflow-y-auto pb-0.5 pr-0.5"
              >
                <h2 className="text-[20px] font-semibold tracking-[-0.025em] text-white/96">
                  Everything your pill can do
                </h2>
                <p className="mt-1 text-[11.5px] text-white/56">
                  One calm surface for focus, files, media, and quick transfers.
                </p>

                <div className="mt-4 grid w-full max-w-[506px] grid-cols-2 gap-2.5">
                  {FEATURE_CARDS.map((card) => {
                    const Icon = card.icon;
                    return (
                      <div
                        key={card.title}
                        className="flex flex-col gap-2 rounded-2xl bg-black/22 p-3.5 ring-1 ring-white/[0.11]"
                      >
                        <div className="flex items-center gap-2.5">
                          <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-xl bg-white/[0.10] text-white/92 ring-1 ring-white/[0.12]">
                            <Icon className="h-3.5 w-3.5 stroke-[1.9]" />
                          </div>
                          <h3 className="text-[12px] font-semibold leading-tight tracking-[-0.015em] text-white/94">
                            {card.title}
                          </h3>
                        </div>
                        <p className="text-[10.8px] leading-[1.45] text-white/62">
                          {card.body}
                        </p>
                      </div>
                    );
                  })}
                </div>
              </motion.div>
            )}

            {step === 3 && (
              <motion.div
                key="step-essentials"
                custom={direction}
                variants={STEP_VARIANTS}
                initial="enter"
                animate="center"
                exit="exit"
                transition={{ duration: 0.3, ease: SMOOTH_EASE }}
                className="island-scroll flex h-full flex-col items-center justify-center overflow-y-auto pb-0.5 pr-0.5"
              >
                {/* Mini expressive orb that gives a happy ^ ^ blink on Launch */}
                <motion.div
                  animate={launching ? { scale: 1.08, y: -2 } : { scale: 1, y: 0 }}
                  transition={{ duration: 0.3, ease: SMOOTH_EASE }}
                  style={{
                    width: 34,
                    height: 34,
                    backgroundColor: "#050507",
                    boxShadow:
                      "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(255,255,255,0.16), 0 8px 20px rgba(0,0,0,0.38)",
                  }}
                  className="mb-1.5 flex items-center justify-center rounded-full"
                >
                  <CompanionEyes
                    variant="face"
                    lookX={look.x}
                    lookY={look.y}
                    expressionOverride={launching ? "happy" : undefined}
                    disableBlink={launching}
                    reaction={orbReaction}
                  />
                </motion.div>

                <h2 className="text-[19px] font-semibold tracking-[-0.025em] text-white/96">
                  Quick essentials
                </h2>

                {/* Choose Your AI pill selector */}
                <div className="mt-2 w-full max-w-[506px] rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/[0.11]">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex shrink-0 items-center gap-1.5 text-[11px] font-medium text-white/78">
                      <Sparkles className="h-3.5 w-3.5 shrink-0 text-white/62" />
                      <span>Choose Your AI</span>
                    </div>
                    <div className="flex items-center gap-1">
                      {ONBOARDING_AI_CHOICES.map((choice) => {
                        const selected = preferences.aiProvider === choice.id;
                        return (
                          <button
                            key={choice.id}
                            type="button"
                            onClick={() => onChangePreferences({ aiProvider: choice.id })}
                            className={`cursor-pointer rounded-full px-2 py-0.5 text-[10px] font-semibold transition-colors ${
                              selected
                                ? "bg-white text-[#0c0d12]"
                                : "bg-white/[0.07] text-white/68 hover:bg-white/[0.14] hover:text-white"
                            }`}
                          >
                            {choice.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                  {preferences.aiProvider === "custom" && (
                    <div className="mt-1.5 grid grid-cols-[0.85fr_1.35fr] gap-1.5">
                      <input
                        type="text"
                        value={preferences.customAiName}
                        onChange={(e) =>
                          onChangePreferences({ customAiName: e.target.value })
                        }
                        placeholder="AI Name (e.g. DeepSeek)"
                        className="rounded-lg bg-white/[0.07] px-2 py-1 text-[10px] text-white placeholder:text-white/38 outline-none ring-1 ring-white/[0.10] focus:bg-white/[0.11]"
                      />
                      <input
                        type="text"
                        value={preferences.customAiUrl}
                        onChange={(e) =>
                          onChangePreferences({ customAiUrl: e.target.value })
                        }
                        placeholder="https://… (optional {q})"
                        className="rounded-lg bg-white/[0.07] px-2 py-1 text-[10px] text-white placeholder:text-white/38 outline-none ring-1 ring-white/[0.10] focus:bg-white/[0.11]"
                      />
                    </div>
                  )}
                </div>

                {/* Weather Location Picker + °F / °C Toggle */}
                <div className="mt-2 w-full max-w-[506px] rounded-2xl bg-black/22 px-3 py-2 ring-1 ring-white/[0.11]">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5 text-[11px] font-medium text-white/78">
                      <MapPin className="h-3.5 w-3.5 shrink-0 text-white/62" />
                      <span className="truncate">
                        Weather:{" "}
                        <span className="font-semibold text-white/94">
                          {activeLocationLabel}
                        </span>
                      </span>
                    </div>

                    {/* Compact °F / °C toggle */}
                    <div className="flex shrink-0 items-center rounded-full bg-white/[0.08] p-0.5 ring-1 ring-white/[0.10]">
                      {(["F", "C"] as const).map((u) => (
                        <button
                          key={u}
                          type="button"
                          onClick={() => onToggleWeatherUnit(u)}
                          className={`cursor-pointer rounded-full px-2 py-0.5 text-[10px] font-semibold transition-colors ${
                            unit === u
                              ? "bg-white text-[#0c0d12]"
                              : "text-white/58 hover:text-white/88"
                          }`}
                        >
                          °{u}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Inline search input */}
                  <div className="relative mt-1.5">
                    <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3 w-3 -translate-y-1/2 text-white/42" />
                    <input
                      type="text"
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                      placeholder="Search city or ZIP code..."
                      className="w-full rounded-xl bg-white/[0.07] py-1 pl-7 pr-7 text-[11px] text-white/94 placeholder:text-white/38 outline-none ring-1 ring-white/[0.10] transition-colors focus:bg-white/[0.10] focus:ring-white/[0.24]"
                    />
                    {query && (
                      <button
                        type="button"
                        aria-label="Clear search"
                        onClick={() => {
                          setQuery("");
                          setResults([]);
                          setSearchError(null);
                        }}
                        className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer text-white/45 hover:text-white/85"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    )}

                    {/* Search dropdown */}
                    {(searching || results.length > 0 || searchError) && (
                      <div className="island-scroll absolute inset-x-0 top-[calc(100%+4px)] z-30 max-h-[118px] overflow-y-auto rounded-xl bg-[#16181e]/95 p-1 shadow-[0_12px_28px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.14] backdrop-blur-xl">
                        {searching && (
                          <div className="px-2.5 py-1.5 text-[11px] text-white/52">
                            Searching...
                          </div>
                        )}
                        {!searching && searchError && (
                          <div className="px-2.5 py-1.5 text-[11px] text-white/52">
                            {searchError}
                          </div>
                        )}
                        {!searching &&
                          results.map((loc) => {
                            const selected = Boolean(
                              activeLocation && locationsMatch(activeLocation, loc),
                            );
                            return (
                              <button
                                key={`${loc.lat}-${loc.lon}`}
                                type="button"
                                onClick={() => handlePickLocation(loc)}
                                className="flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-white/88 transition-colors hover:bg-white/[0.11]"
                              >
                                <span className="truncate">
                                  {formatLocationLabel(loc)}
                                </span>
                                {selected && (
                                  <Check className="h-3.5 w-3.5 shrink-0 text-emerald-300" />
                                )}
                              </button>
                            );
                          })}
                      </div>
                    )}
                  </div>
                </div>

                {/* Smart Behavior Row: two compact side-by-side switches */}
                <div className="mt-2 grid w-full max-w-[506px] grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      onChangePreferences({
                        fullscreenAutoHide: !preferences.fullscreenAutoHide,
                      })
                    }
                    className="flex cursor-pointer items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 text-left ring-1 ring-white/[0.11] transition-colors hover:bg-black/30"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5 text-[11px] font-medium text-white/88">
                        <MonitorOff className="h-3 w-3 shrink-0 text-white/62" />
                        <span className="truncate">Auto-hide in fullscreen</span>
                      </div>
                      <div className="mt-0.5 truncate pl-[18px] text-[9.5px] text-white/46">
                        Tucks away for games &amp; video
                      </div>
                    </div>
                    <span
                      className={`relative flex h-4.5 w-8 shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 ${
                        preferences.fullscreenAutoHide
                          ? "bg-emerald-400/85"
                          : "bg-white/18"
                      }`}
                    >
                      <span
                        className={`h-3.5 w-3.5 rounded-full bg-white shadow transition-transform duration-200 ${
                          preferences.fullscreenAutoHide
                            ? "translate-x-3.5"
                            : "translate-x-0"
                        }`}
                      />
                    </span>
                  </button>

                  <button
                    type="button"
                    onClick={() =>
                      onChangePreferences({
                        hotkeys: {
                          ...preferences.hotkeys,
                          enabled: !preferences.hotkeys.enabled,
                        },
                      })
                    }
                    className="flex cursor-pointer items-center justify-between gap-2 rounded-2xl bg-black/22 px-3 py-2 text-left ring-1 ring-white/[0.11] transition-colors hover:bg-black/30"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5 text-[11px] font-medium text-white/88">
                        <Keyboard className="h-3 w-3 shrink-0 text-white/62" />
                        <span className="truncate">Global Hotkeys</span>
                      </div>
                      <div className="mt-0.5 truncate pl-[18px] text-[9.5px] text-white/46">
                        Alt+Space · Alt+Shift+S · Alt+Shift+P
                      </div>
                    </div>
                    <span
                      className={`relative flex h-4.5 w-8 shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 ${
                        preferences.hotkeys.enabled
                          ? "bg-emerald-400/85"
                          : "bg-white/18"
                      }`}
                    >
                      <span
                        className={`h-3.5 w-3.5 rounded-full bg-white shadow transition-transform duration-200 ${
                          preferences.hotkeys.enabled
                            ? "translate-x-3.5"
                            : "translate-x-0"
                        }`}
                      />
                    </span>
                  </button>
                </div>

                {/* Single compact optional extras note */}
                <p className="mt-2 max-w-[490px] truncate text-center text-[10px] text-white/48">
                  Connect Google Calendar/Gmail, swap the coding tab, or
                  customize glass &amp; updates anytime in Settings.
                </p>

                {/* Primary Launch button */}
                <motion.button
                  type="button"
                  whileHover={{ scale: 1.02 }}
                  whileTap={{ scale: 0.97 }}
                  transition={{ duration: 0.2, ease: SMOOTH_EASE }}
                  onClick={handleLaunchClick}
                  disabled={launching}
                  className="mt-2.5 flex cursor-pointer items-center gap-2 rounded-full bg-white px-6 py-2 text-[12.5px] font-semibold text-[#0c0d12] shadow-[0_8px_22px_rgba(255,255,255,0.16)] transition-opacity hover:opacity-92 disabled:opacity-80"
                >
                  <span>Launch Gemini Island 2.0</span>
                </motion.button>
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        {/* Bottom Navigation Bar: Back · Step Dots · Next */}
        <div className="relative z-10 flex h-12 shrink-0 items-center justify-between px-6 pb-1.5">
          <div className="w-[74px]">
            {step > 0 && (
              <button
                type="button"
                onClick={() => goToStep(step - 1)}
                className="flex cursor-pointer items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-medium text-white/60 transition-colors hover:bg-white/[0.08] hover:text-white/92"
              >
                <ArrowLeft className="h-3 w-3" />
                <span>Back</span>
              </button>
            )}
          </div>

          {/* Step indicator dots */}
          <div className="flex items-center gap-1.5" role="tablist" aria-label="Setup steps">
            {Array.from({ length: TOTAL_STEPS }).map((_, idx) => {
              const active = idx === step;
              return (
                <button
                  key={idx}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  aria-label={`Step ${idx + 1}`}
                  onClick={() => goToStep(idx)}
                  className={`h-1.5 cursor-pointer rounded-full transition-all duration-300 ${
                    active
                      ? "w-5 bg-white/92"
                      : idx < step
                        ? "w-1.5 bg-white/46 hover:bg-white/68"
                        : "w-1.5 bg-white/22 hover:bg-white/42"
                  }`}
                />
              );
            })}
          </div>

          <div className="flex w-[74px] justify-end">
            {step > 0 && step < TOTAL_STEPS - 1 && (
              <button
                type="button"
                onClick={() => goToStep(step + 1)}
                className="flex cursor-pointer items-center gap-1 rounded-full bg-white/[0.12] px-3 py-1 text-[11px] font-semibold text-white/92 ring-1 ring-white/[0.14] transition-colors hover:bg-white/[0.20]"
              >
                <span>Next</span>
                <ArrowRight className="h-3 w-3" />
              </button>
            )}
          </div>
        </div>
      </motion.div>
    </div>
  );
}
export default OnboardingWizard;
