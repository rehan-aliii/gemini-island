import { useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import {
  Disc3,
  Headphones,
  MessageSquareQuote,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
} from "lucide-react";
import { motion } from "framer-motion";
import { AudioVisualizer } from "./AudioVisualizer";
import { MiniBatteryIcon } from "./MiniBatteryIcon";
import * as ipc from "../lib/ipc";
import { DEMO_LYRICS } from "../lib/demoData";
import { formatTime12h } from "../lib/time";
import type { AccentKind, AudioSnapshot, LyricsResult, MediaTrack } from "../types";

interface MediaSlideProps {
  track: MediaTrack;
  audio: AudioSnapshot;
  audioLevels: readonly number[];
  audioActive: boolean;
  accentKind: AccentKind;
  isActive: boolean;
  demoMode?: boolean;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
  onSeek: (positionMs: number) => void;
  onTickPosition: (positionMs: number) => void;
}

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function formatTime(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const min = Math.floor(totalSec / 60);
  const sec = totalSec % 60;
  return `${min}:${sec.toString().padStart(2, "0")}`;
}

export function MediaSlide({
  track,
  audio,
  audioLevels,
  audioActive,
  accentKind,
  isActive,
  demoMode = false,
  onPlayPause,
  onNext,
  onPrevious,
  onSeek,
  onTickPosition,
}: MediaSlideProps) {
  const barRef = useRef<HTMLDivElement>(null);
  const [showLyrics, setShowLyrics] = useState(true);
  const [lyrics, setLyrics] = useState<LyricsResult | null>(null);
  const [lyricsLoading, setLyricsLoading] = useState(false);

  // Tick progress only when visible on Music tab and actively playing.
  useEffect(() => {
    if (!isActive || !track.isPlaying || track.durationMs <= 0) return;
    const id = window.setInterval(() => {
      const nextPos = track.positionMs + 1000;
      onTickPosition(nextPos >= track.durationMs ? track.durationMs : nextPos);
    }, 1000);
    return () => window.clearInterval(id);
  }, [isActive, track.isPlaying, track.positionMs, track.durationMs, onTickPosition]);

  // Fetch cached synced lyrics ONLY when Music tab is active & track changes.
  const trackKey = track.hasSession
    ? `${track.title.trim()}|${track.artist.trim()}`
    : "";
  useEffect(() => {
    if (demoMode) {
      setLyrics(DEMO_LYRICS);
      setLyricsLoading(false);
      return;
    }
    if (!isActive || !track.hasSession || !track.title.trim() || !isTauriEnv()) {
      if (!track.hasSession) setLyrics(null);
      return;
    }
    let cancelled = false;
    setLyricsLoading(true);
    void ipc
      .fetchTrackLyrics(track.title, track.artist, track.durationSecs)
      .then((res) => {
        if (!cancelled) setLyrics(res);
      })
      .catch(() => {
        if (!cancelled) setLyrics({ found: false, synced: false, lines: [] });
      })
      .finally(() => {
        if (!cancelled) setLyricsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [demoMode, isActive, trackKey, track.durationSecs, track.hasSession, track.title, track.artist]);

  const activeLyricIdx = useMemo(() => {
    if (!lyrics?.found || lyrics.lines.length === 0) return -1;
    if (!lyrics.synced) return 0;
    const pos = track.positionMs + 300;
    let idx = 0;
    for (let i = 0; i < lyrics.lines.length; i++) {
      if (lyrics.lines[i].timeMs <= pos) idx = i;
      else break;
    }
    return idx;
  }, [lyrics, track.positionMs]);

  const progress =
    track.durationMs > 0
      ? Math.min(100, Math.max(0, (track.positionMs / track.durationMs) * 100))
      : 0;

  const seekFromClientX = (clientX: number) => {
    const el = barRef.current;
    if (!el || !track.hasSession || track.durationMs <= 0) return;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    onSeek(Math.round(ratio * track.durationMs));
  };

  const handleBarPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    e.stopPropagation();
    seekFromClientX(e.clientX);
  };

  const hasArtwork = Boolean(track.thumbnailBase64);
  const displayTitle = track.hasSession
    ? track.title || track.sourceApp || "Playing Media"
    : audioActive
      ? "System Audio"
      : "Nothing Playing";
  const displayArtist = track.hasSession
    ? track.artist || track.sourceApp || "Media Session"
    : audioActive
      ? "WASAPI Output"
      : "Play Spotify, YouTube, or any media";
  const displaySource = track.hasSession
    ? track.sourceApp || track.source || "Media"
    : audioActive
      ? "Audio"
      : "Idle";

  const nowTime = formatTime12h(new Date());

  const vizAccent: AccentKind =
    accentKind === "idle" || accentKind === "gemini" ? "audio" : accentKind;

  return (
    <div className="flex h-full flex-col justify-between px-5 pb-4 pt-1">
      {/* Subtle metadata strip with active Bluetooth device & battery */}
      <div className="flex items-center justify-between gap-2 text-[11px] font-medium text-white/66">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="shrink-0">{displaySource}</span>
          {typeof audio.audioDeviceBattery === "number" ? (
            <>
              <span className="text-white/32">·</span>
              <span className="flex min-w-0 items-center gap-1 text-white/84">
                <Headphones className="h-3 w-3 shrink-0 text-white/68" />
                <span className="max-w-[120px] truncate">
                  {audio.audioDeviceName || audio.deviceName}
                </span>
              </span>
              <span className="text-white/32">·</span>
              <span className="flex shrink-0 items-center gap-1 text-white/85">
                <MiniBatteryIcon percent={audio.audioDeviceBattery} />
                <span className="tabular-nums text-[10.5px]">
                  {Math.round(audio.audioDeviceBattery)}%
                </span>
              </span>
            </>
          ) : (
            track.album && (
              <>
                <span className="text-white/34">·</span>
                <span className="max-w-[140px] truncate text-white/52">
                  {track.album}
                </span>
              </>
            )
          )}
        </div>
        <div className="flex shrink-0 items-center gap-2.5">
          <span className="tabular-nums text-white/58">{nowTime}</span>
          <AudioVisualizer
            levels={audioLevels}
            active={track.isPlaying || audioActive}
            accentKind={vizAccent}
            compact
            bars={4}
          />
        </div>
      </div>

      {/* Main 2-column landscape body matching Screenshot 1 */}
      <div className="flex min-h-0 flex-1 items-center gap-5 pt-1">
        {/* Left Column: Art + Title/Artist + Scrubber + Transport */}
        <div
          className={`flex shrink-0 flex-col justify-between gap-2.5 ${
            showLyrics ? "w-[238px]" : "w-full"
          }`}
        >
          <div className="flex items-center gap-3.5">
            <div
              className="relative flex h-[86px] w-[86px] shrink-0 items-center justify-center overflow-hidden rounded-[18px] shadow-[0_8px_22px_rgba(0,0,0,0.36)]"
              style={{
                background: hasArtwork
                  ? "#111216"
                  : `linear-gradient(135deg, ${track.accentFrom || "#6366F1"} 0%, ${track.accentTo || "#A855F7"} 100%)`,
              }}
            >
              {hasArtwork ? (
                <img
                  src={track.thumbnailBase64!}
                  alt={displayTitle}
                  draggable={false}
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-10 w-10 items-center justify-center rounded-full bg-black/25">
                  {audioActive && !track.hasSession ? (
                    <Volume2 className="h-5 w-5 text-white/90" />
                  ) : (
                    <Disc3 className="h-5 w-5 text-white/90" />
                  )}
                </div>
              )}
              <span className="pointer-events-none absolute inset-0 rounded-[18px] shadow-[inset_0_1px_1px_rgba(255,255,255,0.24)]" />
            </div>

            <div className="flex min-w-0 flex-1 flex-col">
              <h3 className="truncate text-[16px] font-semibold leading-tight tracking-[-0.02em] text-white/96">
                {displayTitle}
              </h3>
              <p className="mt-1 truncate text-[12.5px] font-medium text-white/62">
                {displayArtist}
              </p>
            </div>
          </div>

          {/* Scrubber */}
          <div className="flex items-center gap-2" data-no-swipe="true">
            <span className="tabular-nums w-8 text-[10px] font-medium text-white/56">
              {track.durationMs > 0 ? formatTime(track.positionMs) : "0:00"}
            </span>
            <div
              ref={barRef}
              onPointerDown={handleBarPointerDown}
              role="slider"
              aria-label="Playback progress"
              aria-valuemin={0}
              aria-valuemax={Math.round(track.durationMs / 1000)}
              aria-valuenow={Math.round(track.positionMs / 1000)}
              className={`group relative flex h-4 flex-1 items-center ${
                track.hasSession && track.durationMs > 0
                  ? "cursor-pointer"
                  : "cursor-default opacity-45"
              }`}
            >
              <div className="h-[3.5px] w-full overflow-hidden rounded-full bg-white/20 transition-all group-hover:h-[5px]">
                <div
                  className="h-full rounded-full bg-white/95 transition-[width] duration-200"
                  style={{ width: `${progress}%` }}
                />
              </div>
              {track.hasSession && track.durationMs > 0 && (
                <div
                  className="pointer-events-none absolute h-2.5 w-2.5 -translate-x-1/2 rounded-full bg-white shadow-sm"
                  style={{ left: `${progress}%` }}
                />
              )}
            </div>
            <span className="tabular-nums w-9 text-right text-[10px] font-medium text-white/56">
              {track.durationMs > 0
                ? `-${formatTime(Math.max(0, track.durationMs - track.positionMs))}`
                : "--:--"}
            </span>
          </div>

          {/* Transport + lyrics toggle */}
          <div className="flex items-center justify-between px-2" data-no-swipe="true">
            <div className="w-7" />
            <div className="flex items-center gap-4">
              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                transition={{ type: "spring", stiffness: 280, damping: 26 }}
                onClick={onPrevious}
                disabled={!track.hasSession}
                aria-label="Previous track"
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-white/84 transition-colors hover:bg-white/12 hover:text-white disabled:cursor-default disabled:opacity-30"
              >
                <SkipBack className="h-4.5 w-4.5 fill-current" />
              </motion.button>

              <motion.button
                type="button"
                whileHover={track.hasSession ? { scale: 1.025 } : undefined}
                whileTap={track.hasSession ? { scale: 0.97 } : undefined}
                transition={{ type: "spring", stiffness: 280, damping: 26 }}
                onClick={onPlayPause}
                disabled={!track.hasSession}
                aria-label={track.isPlaying ? "Pause" : "Play"}
                className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full text-white transition-colors hover:bg-white/14 disabled:cursor-default disabled:opacity-30"
              >
                {track.isPlaying ? (
                  <Pause className="h-5.5 w-5.5 fill-current" />
                ) : (
                  <Play className="ml-0.5 h-5.5 w-5.5 fill-current" />
                )}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                transition={{ type: "spring", stiffness: 280, damping: 26 }}
                onClick={onNext}
                disabled={!track.hasSession}
                aria-label="Next track"
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-white/84 transition-colors hover:bg-white/12 hover:text-white disabled:cursor-default disabled:opacity-30"
              >
                <SkipForward className="h-4.5 w-4.5 fill-current" />
              </motion.button>
            </div>

            <motion.button
              type="button"
              whileTap={{ scale: 0.97 }}
              transition={{ type: "spring", stiffness: 280, damping: 26 }}
              onClick={() => setShowLyrics((v) => !v)}
              title="Toggle Lyrics"
              aria-label="Toggle Lyrics"
              className={`flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg transition-colors ${
                showLyrics
                  ? "bg-white/16 text-white"
                  : "text-white/52 hover:bg-white/10 hover:text-white/86"
              }`}
            >
              <MessageSquareQuote className="h-3.5 w-3.5" />
            </motion.button>
          </div>
        </div>

        {/* Right Column: Synced Lyrics view matching Screenshot 1 */}
        {showLyrics && (
          <div className="flex h-full min-w-0 flex-1 flex-col justify-center overflow-hidden pl-2">
            {lyrics?.found && lyrics.lines.length > 0 ? (
              <div className="flex flex-col gap-2">
                {[-1, 0, 1].map((offset) => {
                  const idx = activeLyricIdx + offset;
                  const line = idx >= 0 && idx < lyrics.lines.length ? lyrics.lines[idx] : null;
                  if (!line) return null;
                  const isCurrent = offset === 0;
                  return (
                    <p
                      key={`${idx}-${line.timeMs}`}
                      className={`line-clamp-2 transition-all duration-300 ${
                        isCurrent
                          ? "text-[16px] font-semibold leading-snug tracking-[-0.02em] text-white/96"
                          : "text-[13.5px] font-medium leading-snug tracking-[-0.015em] text-white/42"
                      }`}
                    >
                      {line.text}
                    </p>
                  );
                })}
              </div>
            ) : (
              <div className="flex flex-col justify-center gap-1 pr-2">
                <p className="text-[14.5px] font-semibold tracking-[-0.015em] text-white/78">
                  {lyricsLoading
                    ? "Looking up lyrics…"
                    : track.hasSession
                      ? "No synced lyrics found"
                      : "Lyrics appear while music plays"}
                </p>
                <p className="text-[11.5px] text-white/44">
                  {track.hasSession
                    ? `${displayTitle} · ${displayArtist}`
                    : "Supports Spotify, YouTube Music & Windows SMTC"}
                </p>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
