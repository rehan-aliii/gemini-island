import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { Headphones, Plus } from "lucide-react";
import { AiProviderIcon, getAiOpenLabel } from "./AiProviderIcon";
import { getWorkspaceToolIcon, getWorkspaceToolLabel } from "./WorkspaceToolMeta";
import { AudioVisualizer } from "./AudioVisualizer";
import {
  CompanionEyes,
  useOrbBounce,
  type CompanionReaction,
  type EyeExpression,
  type SleepPhase,
} from "./CompanionFace";
import { MiniBatteryIcon } from "./MiniBatteryIcon";
import { formatClock12hParts } from "../lib/time";
import type { AlbumAccent } from "../lib/albumAccent";
import type {
  AccentKind,
  ActivityState,
  AppPreferences,
  AudioSnapshot,
  CalendarAgenda,
  MediaTrack,
} from "../types";

interface HomeSlideProps {
  agenda: CalendarAgenda;
  activity: ActivityState;
  audio: AudioSnapshot;
  media: MediaTrack;
  preferences: AppPreferences;
  audioLevels: readonly number[];
  audioPeak: number;
  liveAudioActive: boolean;
  look: { x: number; y: number };
  reaction: CompanionReaction | null;
  expressionOverride?: EyeExpression;
  disableBlink?: boolean;
  bounceKey?: number;
  albumAccent?: AlbumAccent | null;
  volumeBoostActive?: boolean;
  volumeMutedActive?: boolean;
  pluggedInPulse?: boolean;
  lowBattery?: boolean;
  sleepPhase?: SleepPhase;
  wakeKey?: number;
  onLaunchAi: () => void;
  onJumpToAntigravity: () => void;
  onJumpToMusic: () => void;
  onJumpToCalendar: () => void;
  onJumpToVolume: () => void;
}

function formatDate(now: Date): string {
  const weekday = now.toLocaleDateString("en-US", { weekday: "short" });
  const day = now.getDate();
  const month = now.toLocaleDateString("en-US", { month: "short" });
  return `${weekday} ${day} ${month}`;
}

function formatElapsed(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, "0")}`;
}

export function HomeSlide({
  agenda,
  activity,
  audio,
  media,
  preferences,
  audioLevels,
  audioPeak,
  liveAudioActive,
  look,
  reaction,
  expressionOverride,
  disableBlink = false,
  bounceKey,
  albumAccent = null,
  volumeBoostActive = false,
  volumeMutedActive = false,
  pluggedInPulse = false,
  lowBattery = false,
  sleepPhase = "awake",
  wakeKey = 0,
  onLaunchAi,
  onJumpToAntigravity,
  onJumpToMusic,
  onJumpToCalendar,
  onJumpToVolume,
}: HomeSlideProps) {
  const aiOpenLabel = getAiOpenLabel(preferences);
  const toolHidden = preferences.workspaceTool === "hidden";
  const toolLabel = getWorkspaceToolLabel(preferences);
  const ToolIcon = getWorkspaceToolIcon(preferences.workspaceTool);
  const [now, setNow] = useState(() => new Date());
  const [orbHovered, setOrbHovered] = useState(false);
  const orbControls = useOrbBounce(bounceKey, true);

  // Sync clock cleanly on minute boundaries without busy polling.
  useEffect(() => {
    let timeoutId: number | undefined;
    const scheduleTick = () => {
      const d = new Date();
      setNow(d);
      const msToNextMin = (60 - d.getSeconds()) * 1000 - d.getMilliseconds() + 40;
      timeoutId = window.setTimeout(scheduleTick, Math.max(500, msToNextMin));
    };
    scheduleTick();
    return () => window.clearTimeout(timeoutId);
  }, []);

  const progress =
    media.durationMs > 0
      ? Math.min(100, Math.max(0, (media.positionMs / media.durationMs) * 100))
      : liveAudioActive
        ? 36
        : 0;

  const isAntigravityActive = activity.processActive || activity.mode === "gemini";
  const displayTrackTitle = media.hasSession
    ? media.title || media.sourceApp || "Now Playing"
    : liveAudioActive
      ? "System Audio"
      : "Nothing Playing";
  const displayTrackArtist = media.hasSession
    ? media.artist || media.sourceApp || "Media"
    : liveAudioActive
      ? "WASAPI Output"
      : "Standby";

  const nextEventText =
    agenda.nextEventLabel && agenda.nextEventLabel !== "Calendar"
      ? agenda.nextEventLabel
      : agenda.connected
        ? "Clear schedule today"
        : "Connect Google Calendar";

  const vizAccent: AccentKind =
    activity.accentKind === "spotify" || activity.accentKind === "youtube"
      ? activity.accentKind
      : "audio";

  const clock = formatClock12hParts(now);

  return (
    <div className="relative flex h-full w-full items-center justify-between px-6 pb-3 pt-1">
      {/* LEFT COLUMN: Large tabular 12-hour clock + bold date + next calendar event */}
      <div className="flex w-[184px] shrink-0 flex-col justify-center">
        <div className="flex items-baseline gap-1.5">
          <span className="tabular-nums text-[46px] font-medium leading-[0.98] tracking-[-0.04em] text-white/96 drop-shadow-[0_2px_10px_rgba(0,0,0,0.22)]">
            {clock.time}
          </span>
          <span className="text-[13px] font-semibold tracking-[0.04em] text-white/58">
            {clock.period}
          </span>
        </div>
        <div className="mt-2 text-[14px] font-semibold tracking-[-0.015em] text-white/92">
          {formatDate(now)}
        </div>
        <button
          type="button"
          onClick={onJumpToCalendar}
          data-no-swipe="true"
          className="mt-1 max-w-full cursor-pointer truncate text-left text-[12px] font-medium text-white/58 transition-colors hover:text-white/88"
        >
          {nextEventText}
        </button>
      </div>

      {/* CENTER: Large 116px pitch-black circular eye orb */}
      <div className="relative flex shrink-0 items-center justify-center">
        {/* Soft ambient halo behind eyes tinted to album art when playing */}
        {albumAccent && (media.isPlaying || liveAudioActive) && (
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -inset-4 rounded-full transition-opacity duration-500"
            style={{
              background: `radial-gradient(circle, ${albumAccent.haloCss} 0%, transparent 68%)`,
              filter: "blur(10px)",
            }}
          />
        )}
        <motion.button
          type="button"
          onClick={onLaunchAi}
          onMouseEnter={() => setOrbHovered(true)}
          onMouseLeave={() => setOrbHovered(false)}
          whileHover={{ scale: 1.025 }}
          whileTap={{ scale: 0.975 }}
          animate={orbControls}
          transition={{ type: "spring", stiffness: 260, damping: 28, mass: 0.9 }}
          data-no-swipe="true"
          aria-label={aiOpenLabel}
          title={aiOpenLabel}
          style={{
            width: 116,
            height: 116,
            backgroundColor: "#050507",
            boxShadow: pluggedInPulse
              ? "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(52,211,153,0.58), 0 0 22px rgba(52,211,153,0.28), 0 12px 28px rgba(0,0,0,0.38)"
              : isAntigravityActive
                ? "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(167,139,250,0.34), 0 0 16px rgba(96,165,250,0.16), 0 12px 28px rgba(0,0,0,0.38)"
                : albumAccent && (media.isPlaying || liveAudioActive)
                  ? `inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px ${albumAccent.rimCss}, 0 0 18px ${albumAccent.haloCss}, 0 12px 28px rgba(0,0,0,0.36)`
                  : "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 12px 28px rgba(0,0,0,0.36)",
          }}
          className="relative flex cursor-pointer items-center justify-center rounded-full transition-shadow duration-500"
        >
          <CompanionEyes
            variant="hero"
            hovered={orbHovered}
            lookX={look.x}
            lookY={look.y}
            audioPeak={audioPeak}
            audioActive={liveAudioActive}
            thinking={isAntigravityActive}
            volumeBoostActive={volumeBoostActive}
            volumeMutedActive={volumeMutedActive}
            pluggedInPulse={pluggedInPulse}
            lowBattery={lowBattery}
            sleepPhase={sleepPhase}
            wakeKey={wakeKey}
            boostWarm={false}
            expressionOverride={expressionOverride}
            disableBlink={disableBlink}
            reaction={reaction}
          />
        </motion.button>
      </div>

      {/* RIGHT COLUMN: Now Playing + mini progress + clickable Antigravity status */}
      <div className="flex w-[178px] shrink-0 flex-col justify-center pl-4">
        <button
          type="button"
          onClick={onJumpToMusic}
          data-no-swipe="true"
          className="group flex cursor-pointer flex-col text-left"
        >
          <span className="truncate text-[14.5px] font-semibold leading-tight tracking-[-0.015em] text-white/95 transition-colors group-hover:text-white">
            {displayTrackTitle}
          </span>
          <span className="mt-0.5 truncate text-[12px] font-medium text-white/56">
            {displayTrackArtist}
          </span>

          <div className="mt-2.5 flex items-center gap-2.5">
            <AudioVisualizer
              levels={audioLevels}
              active={media.isPlaying || liveAudioActive}
              accentKind={vizAccent}
              compact
              bars={4}
            />
            <div className="h-[3px] flex-1 overflow-hidden rounded-full bg-white/20">
              <div
                className="h-full rounded-full bg-white/92 transition-[width] duration-300"
                style={{ width: `${progress}%` }}
              />
            </div>
          </div>
        </button>

        {/* Live coding/agent status link (hidden when user turns off the tab) */}
        {!toolHidden && (
          <button
            type="button"
            onClick={onJumpToAntigravity}
            data-no-swipe="true"
            className="mt-3.5 flex cursor-pointer items-center gap-2 text-left text-[12px] font-medium transition-colors hover:text-white"
          >
            <ToolIcon
              className={`h-3.5 w-3.5 shrink-0 ${
                isAntigravityActive ? "text-sky-300/90" : "text-white/55"
              }`}
            />
            <span
              className={`tabular-nums truncate ${
                isAntigravityActive ? "text-white/90" : "text-white/62"
              }`}
            >
              {isAntigravityActive
                ? `${activity.processLabel || activity.title || toolLabel} · ${formatElapsed(activity.geminiElapsedSecs)}`
                : preferences.workspaceTool === "antigravity"
                  ? "Idle"
                  : toolLabel}
            </span>
          </button>
        )}

        {/* Compact Bluetooth listening device battery row (hidden for speakers) */}
        {typeof audio.audioDeviceBattery === "number" && (
          <button
            type="button"
            onClick={onJumpToVolume}
            data-no-swipe="true"
            title={`${audio.audioDeviceName || audio.deviceName} · ${Math.round(audio.audioDeviceBattery)}% battery`}
            className="mt-2.5 flex max-w-full cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.06] px-2 py-1 text-left text-[10.5px] font-medium text-white/82 transition-colors hover:bg-white/[0.12] hover:text-white"
          >
            <Headphones className="h-3 w-3 shrink-0 text-white/66" />
            <span className="min-w-0 flex-1 truncate">
              {audio.audioDeviceName || audio.deviceName}
            </span>
            <MiniBatteryIcon percent={audio.audioDeviceBattery} />
            <span className="tabular-nums shrink-0 text-[10px] text-white/88">
              {Math.round(audio.audioDeviceBattery)}%
            </span>
          </button>
        )}
      </div>

      {/* Subtle bottom-left quick AI launcher button */}
      <motion.button
        type="button"
        whileHover={{ scale: 1.025 }}
        whileTap={{ scale: 0.97 }}
        transition={{ type: "spring", stiffness: 280, damping: 26 }}
        onClick={onLaunchAi}
        data-no-swipe="true"
        title={aiOpenLabel}
        aria-label={aiOpenLabel}
        className="absolute bottom-2.5 left-5 flex h-6 cursor-pointer items-center gap-1 rounded-full px-1.5 text-white/52 transition-colors hover:bg-white/12 hover:text-white/92"
      >
        <AiProviderIcon provider={preferences.aiProvider} className="h-3.5 w-3.5" />
        <Plus className="h-2.5 w-2.5 opacity-75" />
      </motion.button>
    </div>
  );
}
