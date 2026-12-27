import { useRef, type KeyboardEvent, type PointerEvent } from "react";
import { ExternalLink, Volume1, Volume2, VolumeX, Zap } from "lucide-react";
import { motion } from "framer-motion";
import type { AudioSnapshot } from "../types";

interface VolumeSlideProps {
  audio: AudioSnapshot;
  onSetVolume: (percent: number) => void;
  onToggleMute: () => void;
  onOpenExternal: (url: string) => void;
}

const EQ_APO_DOWNLOAD_URL = "https://sourceforge.net/projects/equalizerapo/";

export function VolumeSlide({
  audio,
  onSetVolume,
  onToggleMute,
  onOpenExternal,
}: VolumeSlideProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);

  const maxVolume = audio.boostAvailable ? 150 : 100;
  const presets = audio.boostAvailable ? [25, 50, 100, 125, 150] : [25, 50, 75, 100];
  const rawPercent = audio.muted ? 0 : audio.volumePercent;
  const effectivePercent = Math.min(maxVolume, rawPercent);
  const isBoosted = !audio.muted && audio.volumePercent > 100 && audio.boostAvailable;
  const normalFillPct = (Math.min(100, effectivePercent) / maxVolume) * 100;
  const boostFillPct =
    audio.boostAvailable && effectivePercent > 100
      ? ((effectivePercent - 100) / maxVolume) * 100
      : 0;
  const thumbLeftPct = (effectivePercent / maxVolume) * 100;
  const notchLeftPct = (100 / maxVolume) * 100;

  const updateFromClientX = (clientX: number) => {
    const el = trackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    onSetVolume(Math.round(ratio * maxVolume));
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    e.stopPropagation();
    draggingRef.current = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    updateFromClientX(e.clientX);
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    e.stopPropagation();
    updateFromClientX(e.clientX);
  };

  const handlePointerUp = (e: PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    e.stopPropagation();
    e.currentTarget.releasePointerCapture(e.pointerId);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 10 : 5;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      e.preventDefault();
      onSetVolume(Math.min(maxVolume, audio.volumePercent + step));
    } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      e.preventDefault();
      onSetVolume(Math.max(0, audio.volumePercent - step));
    } else if (e.key === "m" || e.key === "M") {
      e.preventDefault();
      onToggleMute();
    }
  };

  const VolumeIcon =
    audio.muted || audio.volumePercent === 0
      ? VolumeX
      : audio.volumePercent <= 55
        ? Volume1
        : Volume2;

  return (
    <div className="flex h-full flex-col justify-between px-5 pb-3.5 pt-1.5">
      {/* Header row */}
      <div
        className="flex items-center justify-between rounded-2xl bg-black/22 px-4 py-2.5 ring-1 ring-white/10"
        style={{
          boxShadow: "inset 0 1px 0 rgba(255,255,255,0.06)",
        }}
      >
        <div className="flex items-center gap-3">
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={{ type: "spring", stiffness: 280, damping: 26 }}
            onClick={onToggleMute}
            data-no-swipe="true"
            aria-label={audio.muted ? "Unmute" : "Mute"}
            className={`flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl transition-colors ${
              audio.muted
                ? "bg-rose-500/24 text-rose-200"
                : isBoosted
                  ? "bg-amber-500/24 text-amber-200"
                  : "bg-white/[0.10] text-white/90 hover:bg-white/[0.16]"
            }`}
          >
            <VolumeIcon className="h-4.5 w-4.5" />
          </motion.button>

          <div className="flex flex-col">
            <span className="text-[13px] font-semibold tracking-[-0.015em] text-white/95">
              Master Output
            </span>
            <span className="max-w-[260px] truncate text-[11px] text-white/52">
              {audio.deviceName}
            </span>
          </div>
        </div>

        <div className="flex flex-col items-end">
          <div className="flex items-baseline gap-0.5">
            <span
              className={`tabular-nums text-[26px] font-semibold leading-none tracking-[-0.03em] transition-colors ${
                audio.muted
                  ? "text-white/36"
                  : isBoosted
                    ? "text-amber-300 drop-shadow-[0_0_12px_rgba(245,158,11,0.45)]"
                    : "text-white/96"
              }`}
            >
              {effectivePercent}
            </span>
            <span className="text-[11px] font-medium text-white/48">%</span>
          </div>
          {isBoosted ? (
            <span className="tabular-nums mt-0.5 flex items-center gap-0.5 text-[9.5px] font-semibold tracking-wider text-amber-300 uppercase">
              <Zap className="h-2.5 w-2.5 fill-current" />
              APO +{audio.boostDb.toFixed(1)} dB
            </span>
          ) : (
            <span className="mt-0.5 text-[9.5px] font-medium tracking-wider text-white/42 uppercase">
              {audio.muted
                ? "Muted"
                : audio.boostAvailable
                  ? "WASAPI + Equalizer APO"
                  : "WASAPI Output"}
            </span>
          )}
        </div>
      </div>

      {/* 0–100% (or 0–150% with Equalizer APO) Slider */}
      <div className="flex flex-col gap-1 px-0.5" data-no-swipe="true">
        <div
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label={audio.boostAvailable ? "System volume with boost" : "System volume"}
          aria-valuemin={0}
          aria-valuemax={maxVolume}
          aria-valuenow={effectivePercent}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onKeyDown={handleKeyDown}
          className="relative flex h-8 cursor-pointer items-center rounded-full outline-none focus-visible:ring-1 focus-visible:ring-white/45"
        >
          <div className="relative h-3.5 w-full overflow-hidden rounded-full bg-white/[0.12]">
            {audio.boostAvailable && (
              <div
                className="pointer-events-none absolute top-0 right-0 bottom-0 bg-gradient-to-r from-amber-500/18 to-orange-500/24"
                style={{ left: `${notchLeftPct}%` }}
              />
            )}
            <div
              className="pointer-events-none absolute top-0 bottom-0 left-0 bg-gradient-to-r from-white/75 to-white/95"
              style={{ width: `${normalFillPct}%` }}
            />
            {boostFillPct > 0 && (
              <div
                className="pointer-events-none absolute top-0 bottom-0 bg-gradient-to-r from-amber-400 via-orange-400 to-amber-500"
                style={{
                  left: `${notchLeftPct}%`,
                  width: `${boostFillPct}%`,
                  boxShadow: "0 0 16px rgba(245, 158, 11, 0.65)",
                }}
              />
            )}
            {audio.boostAvailable && (
              <div
                className="pointer-events-none absolute top-0 bottom-0 w-[1.5px] bg-white/55"
                style={{ left: `${notchLeftPct}%` }}
              />
            )}
          </div>

          <div
            className={`pointer-events-none absolute h-5 w-5 -translate-x-1/2 rounded-full bg-white shadow-md transition-shadow ${
              isBoosted
                ? "shadow-[0_0_14px_rgba(245,158,11,0.75)] ring-2 ring-amber-300/60"
                : "shadow-black/50"
            }`}
            style={{ left: `${thumbLeftPct}%` }}
          />
        </div>

        <div className="tabular-nums relative flex items-center justify-between text-[10px] font-medium text-white/46">
          <span>0%</span>
          {audio.boostAvailable ? (
            <>
              <span
                className="absolute -translate-x-1/2 text-white/70"
                style={{ left: `${notchLeftPct}%` }}
              >
                100%
              </span>
              <span className={isBoosted ? "font-semibold text-amber-300" : "text-amber-200/72"}>
                150% Boost (+12 dB)
              </span>
            </>
          ) : (
            <span className="text-white/58">100%</span>
          )}
        </div>
      </div>

      {/* Presets + Equalizer APO install hint when unavailable */}
      <div className="flex flex-col gap-1.5" data-no-swipe="true">
        <div className="flex items-center justify-between gap-2">
          {presets.map((preset) => {
            const active = !audio.muted && audio.volumePercent === preset;
            const isBoostPreset = preset > 100;
            return (
              <motion.button
                key={preset}
                type="button"
                whileTap={{ scale: 0.97 }}
                transition={{ type: "spring", stiffness: 280, damping: 26 }}
                onClick={() => onSetVolume(preset)}
                className={`tabular-nums flex-1 cursor-pointer rounded-xl py-1.5 text-[11.5px] font-medium transition-colors ${
                  active
                    ? isBoostPreset
                      ? "bg-amber-500/26 text-amber-100 ring-1 ring-amber-300/40"
                      : "bg-white/[0.2] text-white ring-1 ring-white/25"
                    : isBoostPreset
                      ? "bg-white/[0.07] text-amber-200/80 hover:bg-amber-500/18"
                      : "bg-white/[0.07] text-white/68 hover:bg-white/[0.13] hover:text-white"
                }`}
              >
                {preset}%
              </motion.button>
            );
          })}
        </div>

        {!audio.boostAvailable && (
          <div className="flex items-center justify-between rounded-xl bg-amber-500/12 px-3 py-1 text-[10.5px] text-amber-100/90 ring-1 ring-amber-300/20">
            <span>
              {audio.boostStatus === "no_permission"
                ? "Equalizer APO config isn't writable — allow Users write access for 150% boost."
                : "Optional: install Equalizer APO to unlock 150% boost"}
            </span>
            <button
              type="button"
              onClick={() => onOpenExternal(EQ_APO_DOWNLOAD_URL)}
              className="ml-2 flex shrink-0 cursor-pointer items-center gap-1 font-semibold text-amber-200 hover:text-white"
            >
              <span>Get APO</span>
              <ExternalLink className="h-3 w-3" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
