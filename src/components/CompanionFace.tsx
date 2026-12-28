import { useEffect, useRef, useState } from "react";
import { motion, useAnimationControls, useMotionValue, useSpring, useTransform } from "framer-motion";
import type { AccentKind } from "../types";

export interface CompanionReaction {
  id: number;
  kind: "joy" | "happy" | "glance" | "wink";
  glanceX?: number;
  glanceY?: number;
}

export type EyeExpression =
  | "idle"
  | "curious"
  | "eager"
  | "happy"
  | "contented"
  | "focused"
  | "thinking"
  | "vibing"
  | "sleepy"
  | "drowsy"
  | "sleep"
  | "braced"
  | "muted"
  | "tired"
  | "perk";

export type SleepPhase = "awake" | "drowsy" | "asleep";

interface CompanionEyesProps {
  /** Sizing preset for collapsed pill, active capsule, orb, tray, mini-orb, hero, or Antigravity monitor. */
  variant:
    | "idle"
    | "active"
    | "face"
    | "hero"
    | "monitor"
    | "tray"
    | "ready"
    | "mini"
    | "miniPop";
  hovered?: boolean;
  lookX?: number; // -1..1
  lookY?: number; // -1..1
  audioPeak?: number; // 0..1
  audioActive?: boolean;
  boostWarm?: boolean; // >100% volume boost amber glow
  volumeBoostActive?: boolean; // active volume drag >100% -> playful braced > < squint
  volumeMutedActive?: boolean; // active volume 0% / muted -> calm flat - -
  volumeRatio?: number; // 0..1.5 (slightly widens eyes as volume rises)
  focused?: boolean; // crisp narrowed eyes with subtle inner brow tilt during Lock-In Mode
  thinking?: boolean; // smooth side-to-side scanning gaze when Antigravity runs
  nudgeCue?: boolean; // soft half-lidded gentle blink cue for Break/Water reminders
  reminderPeek?: boolean; // curious attentive look for reminder pill peek
  dragActive?: boolean; // distance-aware file dragging reaction
  dragProximity?: number; // 0 (far) .. 1 (right over orb)
  pluggedInPulse?: boolean; // brief 2s energetic wide-eyed perk-up on charger plug-in
  lowBattery?: boolean; // <20% on battery when idle -> slightly droopy tired eyes
  sleepPhase?: SleepPhase; // idle sleep & wake cycle
  wakeKey?: number; // increments when waking from sleep -> alert double-blink
  expressionOverride?: EyeExpression; // explicit morph target (e.g. eager / contented / happy in Tray)
  disableBlink?: boolean; // pause ambient blinking during tight gulp/progress beats
  paused?: boolean; // pause all ambient timers when hidden (e.g. fullscreen auto-hide)
  reaction?: CompanionReaction | null;
}

/**
 * Normalized SVG eye paths centered at (0, 0).
 * Every shape shares the exact same 4-cubic command structure:
 *   M x y C ... C ... C ... C ... Z
 * so Framer Motion smoothly morphs control points across expressions with zero snapping.
 */
const EYE_PATHS = {
  idle: "M -5.2 -8.5 C -5.2 -15.4 5.2 -15.4 5.2 -8.5 C 5.2 -2.8 5.2 2.8 5.2 8.5 C 5.2 15.4 -5.2 15.4 -5.2 8.5 C -5.2 2.8 -5.2 -2.8 -5.2 -8.5 Z",
  eager:
    "M -6.3 -9.8 C -6.3 -17.4 6.3 -17.4 6.3 -9.8 C 6.3 -3.3 6.3 3.3 6.3 9.8 C 6.3 17.4 -6.3 17.4 -6.3 9.8 C -6.3 3.3 -6.3 -3.3 -6.3 -9.8 Z",
  perk:
    "M -6.6 -10.4 C -6.6 -18.2 6.6 -18.2 6.6 -10.4 C 6.6 -3.6 6.6 3.6 6.6 10.4 C 6.6 18.2 -6.6 18.2 -6.6 10.4 C -6.6 3.6 -6.6 -3.6 -6.6 -10.4 Z",
  curiousTall:
    "M -5.4 -10.2 C -5.4 -17.4 5.4 -17.4 5.4 -10.2 C 5.4 -3.4 5.4 3.4 5.4 10.2 C 5.4 17.4 -5.4 17.4 -5.4 10.2 C -5.4 3.4 -5.4 -3.4 -5.4 -10.2 Z",
  curiousSoft:
    "M -5.0 -7.6 C -5.0 -13.8 5.0 -13.8 5.0 -7.6 C 5.0 -2.5 5.0 2.5 5.0 7.6 C 5.0 13.8 -5.0 13.8 -5.0 7.6 C -5.0 2.5 -5.0 -2.5 -5.0 -7.6 Z",
  happy:
    "M -9.2 1.2 C -4.6 -12.6 4.6 -12.6 9.2 1.2 C 9.8 3.6 7.4 5.2 5.8 3.4 C 2.4 -3.2 -2.4 -3.2 -5.8 3.4 C -7.4 5.2 -9.8 3.6 -9.2 1.2 Z",
  contented:
    "M -9.2 -1.2 C -4.6 12.6 4.6 12.6 9.2 -1.2 C 9.8 -3.6 7.4 -5.2 5.8 -3.4 C 2.4 3.2 -2.4 3.2 -5.8 -3.4 C -7.4 -5.2 -9.8 -3.6 -9.2 -1.2 Z",
  focused:
    "M -6.4 -3.2 C -4.8 -5.4 4.8 -5.4 6.4 -3.2 C 6.6 1.2 6.4 4.4 6.0 7.2 C 5.2 12.6 -5.2 12.6 -6.0 7.2 C -6.4 4.4 -6.6 1.2 -6.4 -3.2 Z",
  sleepy:
    "M -6.8 -0.8 C -4.4 -2.8 4.4 -2.8 6.8 -0.8 C 7.0 1.4 6.8 3.0 6.2 4.8 C 4.8 9.2 -4.8 9.2 -6.2 4.8 C -6.8 3.0 -7.0 1.4 -6.8 -0.8 Z",
  drowsy:
    "M -6.6 -1.4 C -4.2 -2.6 4.2 -2.6 6.6 -1.4 C 7.0 1.0 6.6 3.0 5.8 4.8 C 4.2 8.2 -4.2 8.2 -5.8 4.8 C -6.6 3.0 -7.0 1.0 -6.6 -1.4 Z",
  sleep:
    "M -8.6 -1.2 C -4.4 9.8 4.4 9.8 8.6 -1.2 C 9.2 -2.8 6.8 -3.8 5.6 -2.0 C 2.6 4.4 -2.6 4.4 -5.6 -2.0 C -6.8 -3.8 -9.2 -2.8 -8.6 -1.2 Z",
  tired:
    "M -5.8 -3.8 C -4.0 -6.4 4.0 -6.4 5.8 -3.8 C 6.2 0.2 6.0 3.8 5.5 6.8 C 4.4 11.4 -4.4 11.4 -5.5 6.8 C -6.0 3.8 -6.2 0.2 -5.8 -3.8 Z",
  bracedLeft:
    "M -5.8 -7.4 C -0.4 -4.0 3.8 -1.8 6.2 0.0 C 3.8 1.8 -0.4 4.0 -5.8 7.4 C -7.4 6.2 -2.8 1.8 -0.2 0.0 C -2.8 -1.8 -7.4 -6.2 -5.8 -7.4 Z",
  bracedRight:
    "M 5.8 -7.4 C 0.4 -4.0 -3.8 -1.8 -6.2 0.0 C -3.8 1.8 0.4 4.0 5.8 7.4 C 7.4 6.2 2.8 1.8 0.2 0.0 C 2.8 -1.8 7.4 -6.2 5.8 -7.4 Z",
  muted:
    "M -7.6 -1.6 C -4.0 -1.9 4.0 -1.9 7.6 -1.6 C 8.4 -0.8 8.4 0.8 7.6 1.6 C 4.0 1.9 -4.0 1.9 -7.6 1.6 C -8.4 0.8 -8.4 -0.8 -7.6 -1.6 Z",
  blink:
    "M -6.2 -0.6 C -4.0 -2.1 4.0 -2.1 6.2 -0.6 C 6.6 -0.2 6.6 0.2 6.2 0.6 C 4.0 2.1 -4.0 2.1 -6.2 0.6 C -6.6 0.2 -6.6 -0.2 -6.2 -0.6 Z",
} as const;

const TRACKING_SPRING = {
  stiffness: 120,
  damping: 24,
  mass: 0.8,
};

const EXPRESSION_EASE = [0.22, 1, 0.36, 1] as const;

/**
 * Pure prioritized state machine so moods blend seamlessly without ever fighting:
 *   1. Active Drag / Volume Boost / Mute / Poke / Reminder Peek
 *   2. Lock-In / Music Groove
 *   3. Charger / Low Battery
 *   4. Idle Sleep
 *   5. Resting
 */
function resolveEyeExpression(input: {
  expressionOverride?: EyeExpression;
  dragActive: boolean;
  dragProximity: number;
  volumeBoostActive: boolean;
  volumeMutedActive: boolean;
  happyActive: boolean;
  nudgeCue: boolean;
  reminderPeek: boolean;
  thinking: boolean;
  focused: boolean;
  audioActive: boolean;
  pluggedInPulse: boolean;
  lowBattery: boolean;
  sleepPhase: SleepPhase;
  hovered: boolean;
}): EyeExpression {
  if (input.expressionOverride) return input.expressionOverride;

  // Priority 1: Active Drag / Volume Boost / Mute / Poke / Charger / Reminder Peek
  if (input.dragActive) return input.dragProximity > 0.38 ? "eager" : "curious";
  if (input.volumeBoostActive) return "braced";
  if (input.volumeMutedActive) return "muted";
  if (input.happyActive) return "happy";
  if (input.pluggedInPulse) return "perk";
  if (input.nudgeCue) return "sleepy";
  if (input.reminderPeek) return "curious";

  // Priority 2: Lock-In / Thinking / Music Groove
  if (input.thinking) return "thinking";
  if (input.focused) return "focused";
  if (input.audioActive) return "vibing";

  // Priority 3: Low Battery
  if (input.lowBattery && input.sleepPhase === "awake") return "tired";

  // Priority 4: Idle Sleep
  if (input.sleepPhase === "asleep") return "sleep";
  if (input.sleepPhase === "drowsy") return "drowsy";

  // Priority 5: Resting
  if (input.hovered) return "curious";
  return "idle";
}

/**
 * Reusable organic circular bubble bounce hook.
 * Triggers soft squash-and-stretch vertical bounces on interaction events
 * and an occasional playful idle hop every ~12–20s while `enableIdleBob` is true.
 */
export function useOrbBounce(bounceKey?: number, enableIdleBob = false) {
  const controls = useAnimationControls();
  const prevKeyRef = useRef(bounceKey);

  useEffect(() => {
    if (bounceKey === undefined || bounceKey === prevKeyRef.current) return;
    prevKeyRef.current = bounceKey;
    void controls.start({
      y: [0, -6, 1.2, 0],
      scaleX: [1, 1.036, 0.986, 1],
      scaleY: [1, 0.964, 1.028, 1],
      transition: {
        duration: 0.56,
        ease: [0.22, 1, 0.36, 1],
        times: [0, 0.34, 0.68, 1],
      },
    });
  }, [bounceKey, controls]);

  useEffect(() => {
    if (!enableIdleBob) return;
    let cancelled = false;
    let timerId: number | undefined;

    const scheduleHop = () => {
      const delay = 12000 + Math.random() * 8000;
      timerId = window.setTimeout(() => {
        if (cancelled) return;
        void controls.start({
          y: [0, -4.5, 0.8, 0],
          scaleX: [1, 1.024, 0.99, 1],
          scaleY: [1, 0.976, 1.02, 1],
          transition: {
            duration: 0.64,
            ease: [0.22, 1, 0.36, 1],
            times: [0, 0.38, 0.72, 1],
          },
        });
        scheduleHop();
      }, delay);
    };

    scheduleHop();
    return () => {
      cancelled = true;
      window.clearTimeout(timerId);
    };
  }, [enableIdleBob, controls]);

  return controls;
}

/**
 * Minimalist, genuinely expressive vector eyes (eyes only, no mouth).
 * IMPORTANT: Each eye's horizontal translation lives on an OUTER static `<g>`
 * so Framer Motion's `animate={{ scaleX, scaleY, rotate }}` on the inner `<motion.g>`
 * never overwrites the SVG `transform="translate(...)"` attribute.
 */
export function CompanionEyes({
  variant,
  hovered = false,
  lookX = 0,
  lookY = 0,
  audioPeak = 0,
  audioActive = false,
  boostWarm = false,
  volumeBoostActive = false,
  volumeMutedActive = false,
  volumeRatio = 0.5,
  focused = false,
  thinking = false,
  nudgeCue = false,
  reminderPeek = false,
  dragActive = false,
  dragProximity = 0,
  pluggedInPulse = false,
  lowBattery = false,
  sleepPhase = "awake",
  wakeKey = 0,
  expressionOverride,
  disableBlink = false,
  paused = false,
  reaction = null,
}: CompanionEyesProps) {
  const [blinking, setBlinking] = useState(false);
  const [autoGlance, setAutoGlance] = useState({ x: 0, y: 0 });
  const [scanX, setScanX] = useState(0);
  const [happyActive, setHappyActive] = useState(false);
  const [winkActive, setWinkActive] = useState(false);
  const [smoothPeak, setSmoothPeak] = useState(0);

  // Exponential smoothing (EMA) for audio vibing so eyes breathe softly, never jitter.
  useEffect(() => {
    if (paused || !audioActive) {
      setSmoothPeak(0);
      return;
    }
    setSmoothPeak((prev) => prev * 0.78 + Math.min(1, audioPeak) * 0.22);
  }, [paused, audioActive, audioPeak]);

  const expression = resolveEyeExpression({
    expressionOverride,
    dragActive,
    dragProximity,
    volumeBoostActive,
    volumeMutedActive,
    happyActive,
    nudgeCue,
    reminderPeek,
    thinking,
    focused,
    audioActive,
    pluggedInPulse,
    lowBattery,
    sleepPhase,
    hovered,
  });

  // Alert double-blink whenever waking up from idle sleep.
  const prevWakeKeyRef = useRef(wakeKey);
  useEffect(() => {
    if (wakeKey === prevWakeKeyRef.current) return;
    prevWakeKeyRef.current = wakeKey;
    if (paused || wakeKey <= 0 || disableBlink) return;

    let t1: number | undefined;
    let t2: number | undefined;
    let t3: number | undefined;
    setBlinking(true);
    t1 = window.setTimeout(() => {
      setBlinking(false);
      t2 = window.setTimeout(() => {
        setBlinking(true);
        t3 = window.setTimeout(() => setBlinking(false), 140);
      }, 145);
    }, 140);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
    };
  }, [paused, wakeKey, disableBlink]);

  // Organic randomized blinking (paused during sleep, braced, muted, happy, paused, or disableBlink).
  const suppressAmbientBlink =
    paused ||
    disableBlink ||
    expression === "sleep" ||
    expression === "happy" ||
    expression === "contented" ||
    expression === "braced" ||
    expression === "muted" ||
    dragActive;

  useEffect(() => {
    if (suppressAmbientBlink) {
      setBlinking(false);
      return;
    }
    let blinkTimer: number | undefined;
    let openTimer: number | undefined;
    let cancelled = false;

    const scheduleBlink = () => {
      const delay =
        nudgeCue || expression === "drowsy"
          ? 2200 + Math.random() * 1100
          : expression === "tired"
            ? 3200 + Math.random() * 1800
            : focused
              ? 5600 + Math.random() * 2800
              : thinking
                ? 3800 + Math.random() * 2600
                : 4000 + Math.random() * 3000;

      blinkTimer = window.setTimeout(() => {
        if (cancelled) return;
        setBlinking(true);
        openTimer = window.setTimeout(() => {
          if (cancelled) return;
          setBlinking(false);
          const doubleChance = nudgeCue ? 0.5 : thinking ? 0.34 : focused ? 0.08 : 0.16;
          if (Math.random() < doubleChance) {
            blinkTimer = window.setTimeout(() => {
              if (cancelled) return;
              setBlinking(true);
              openTimer = window.setTimeout(() => {
                if (!cancelled) setBlinking(false);
                scheduleBlink();
              }, 160);
            }, 190);
          } else {
            scheduleBlink();
          }
        }, 190);
      }, delay);
    };

    scheduleBlink();
    return () => {
      cancelled = true;
      window.clearTimeout(blinkTimer);
      window.clearTimeout(openTimer);
    };
  }, [nudgeCue, focused, thinking, suppressAmbientBlink, expression]);

  // Calm, smooth side-to-side reading/scanning gaze when thinking (Antigravity running).
  useEffect(() => {
    if (paused || !thinking || dragActive || volumeBoostActive || volumeMutedActive) {
      setScanX(0);
      return;
    }
    let dir = 1;
    setScanX(0.45);
    const id = window.setInterval(() => {
      dir = -dir;
      setScanX(dir * (0.38 + Math.random() * 0.2));
    }, 1650);
    return () => window.clearInterval(id);
  }, [paused, thinking, dragActive, volumeBoostActive, volumeMutedActive]);

  // Slow, relaxed ambient gaze drift in idle / active / hero modes.
  useEffect(() => {
    if (
      paused ||
      variant === "face" ||
      variant === "monitor" ||
      variant === "mini" ||
      variant === "miniPop" ||
      focused ||
      thinking ||
      dragActive ||
      expression === "sleep" ||
      expression === "drowsy" ||
      expression === "braced" ||
      expression === "muted" ||
      expressionOverride
    ) {
      setAutoGlance({ x: 0, y: 0 });
      return;
    }

    let glanceTimer: number | undefined;
    let resetTimer: number | undefined;
    let cancelled = false;

    const scheduleGlance = () => {
      const delay =
        variant === "idle" ? 3600 + Math.random() * 3400 : 4800 + Math.random() * 3800;
      glanceTimer = window.setTimeout(() => {
        if (cancelled) return;
        const dir = Math.random() < 0.5 ? -1 : 1;
        const magnitude = variant === "idle" ? 0.52 + Math.random() * 0.28 : 0.28;
        setAutoGlance({
          x: dir * magnitude,
          y: (Math.random() - 0.5) * 0.18,
        });
        resetTimer = window.setTimeout(() => {
          if (!cancelled) setAutoGlance({ x: 0, y: 0 });
          scheduleGlance();
        }, 1600 + Math.random() * 1200);
      }, delay);
    };

    scheduleGlance();
    return () => {
      cancelled = true;
      window.clearTimeout(glanceTimer);
      window.clearTimeout(resetTimer);
    };
  }, [paused, variant, focused, thinking, dragActive, expression, expressionOverride]);

  // Smooth happy arch or soft wink reactions (independent timer refs so a
  // subsequent "glance" never cancels an active happy/wink reset timer).
  const lastReactionIdRef = useRef(0);
  const happyTimerRef = useRef<number | undefined>(undefined);
  const winkTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    return () => {
      window.clearTimeout(happyTimerRef.current);
      window.clearTimeout(winkTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (paused) {
      window.clearTimeout(happyTimerRef.current);
      window.clearTimeout(winkTimerRef.current);
      setHappyActive(false);
      setWinkActive(false);
      return;
    }
    if (!reaction || reaction.id === lastReactionIdRef.current) return;
    lastReactionIdRef.current = reaction.id;

    if (reaction.kind === "joy" || reaction.kind === "happy") {
      setHappyActive(true);
      window.clearTimeout(happyTimerRef.current);
      happyTimerRef.current = window.setTimeout(() => {
        happyTimerRef.current = undefined;
        setHappyActive(false);
      }, 1150);
    } else if (reaction.kind === "wink") {
      setWinkActive(true);
      window.clearTimeout(winkTimerRef.current);
      winkTimerRef.current = window.setTimeout(() => {
        winkTimerRef.current = undefined;
        setWinkActive(false);
      }, 520);
    }
  }, [reaction, paused]);

  // Target gaze coordinates (-1..1).
  const isTrackingVariant =
    variant === "face" || variant === "hero" || variant === "tray" || variant === "ready";
  const targetLookX =
    expression === "sleep" || expression === "braced" || expression === "muted"
      ? 0
      : dragActive
        ? lookX
        : expression === "thinking"
          ? scanX
          : isTrackingVariant
            ? reaction?.kind === "glance" && typeof reaction.glanceX === "number"
              ? reaction.glanceX
              : lookX
            : variant === "monitor"
              ? lookX
              : hovered
                ? lookX * 0.72
                : autoGlance.x;

  const targetLookY =
    expression === "sleep" || expression === "braced" || expression === "muted"
      ? expression === "sleep"
        ? 0.25
        : 0
      : dragActive
        ? lookY
        : expression === "thinking"
          ? 0.06
          : isTrackingVariant
            ? reaction?.kind === "glance" && typeof reaction.glanceY === "number"
              ? reaction.glanceY
              : lookY
            : variant === "monitor"
              ? lookY
              : hovered
                ? lookY * 0.45
                : autoGlance.y;

  // Silky damped Framer Motion springs for cursor tracking (never snaps to cursor jumps).
  const rawX = useMotionValue(targetLookX);
  const rawY = useMotionValue(targetLookY);
  const smoothX = useSpring(rawX, TRACKING_SPRING);
  const smoothY = useSpring(rawY, TRACKING_SPRING);

  useEffect(() => {
    rawX.set(Math.max(-1, Math.min(1, targetLookX)));
    rawY.set(Math.max(-1, Math.min(1, targetLookY)));
  }, [targetLookX, targetLookY, rawX, rawY]);

  // Dimensions & max gaze shift per state.
  const eyeScale =
    variant === "hero"
      ? 1.05
      : variant === "tray"
        ? 0.82
        : variant === "ready"
          ? 0.72
          : variant === "monitor"
            ? 0.56
            : variant === "face"
              ? 0.52
              : variant === "active"
                ? 0.50
                : variant === "miniPop"
                  ? 0.36
                  : variant === "mini"
                    ? 0.21
                    : 0.56;

  const svgWidth = Math.round(68 * eyeScale);
  const svgHeight = Math.round(44 * eyeScale);

  const maxShiftX =
    variant === "hero"
      ? 11
      : variant === "tray"
        ? 7.5
        : variant === "ready"
          ? 6.5
          : variant === "monitor"
            ? 5.2
            : variant === "face"
              ? 4.6
              : variant === "active"
                ? 2.8
                : variant === "miniPop"
                  ? 2.4
                  : variant === "mini"
                    ? 1.6
                    : 7.0;
  const maxShiftY =
    variant === "hero"
      ? 7.5
      : variant === "tray"
        ? 5.2
        : variant === "ready"
          ? 4.4
          : variant === "monitor"
            ? 3.0
            : variant === "face"
              ? 3.0
              : variant === "miniPop" || variant === "mini"
                ? 1.2
                : 1.8;

  const translateX = useTransform(smoothX, (v) => v * maxShiftX);
  const translateY = useTransform(smoothY, (v) => v * maxShiftY);

  // Subtle 3D perspective compression when glancing sideways.
  const clampedX = Math.max(-1, Math.min(1, targetLookX));
  const leftPerspective = clampedX > 0 ? 1 - clampedX * 0.2 : 1 + Math.abs(clampedX) * 0.06;
  const rightPerspective = clampedX < 0 ? 1 - Math.abs(clampedX) * 0.2 : 1 + clampedX * 0.06;

  // Distance-aware drag scaling: widens eagerly as a dragged file gets close to the orb.
  const dragScale = dragActive ? 1 + Math.max(0, Math.min(1, dragProximity)) * 0.22 : 1;

  // Slight volume widening inside the expanded face orb.
  const volBoost =
    variant === "face" ? Math.max(0.94, Math.min(1.16, 0.96 + volumeRatio * 0.12)) : 1;

  // Soft audio breathing (never jittery or spiky).
  const vibeBob = expression === "vibing" ? -Math.min(2.2, smoothPeak * 2.4) : 0;
  const vibeScaleY = expression === "vibing" ? 1 + Math.min(0.11, smoothPeak * 0.14) : 1;
  const happyLift =
    expression === "happy"
      ? -3.0 * eyeScale
      : expression === "contented" || expression === "sleep"
        ? 1.5 * eyeScale
        : 0;

  // Choose left/right target morph paths.
  const basePath = (side: "left" | "right"): string => {
    if (blinking && !suppressAmbientBlink) {
      return EYE_PATHS.blink;
    }
    if (side === "right" && winkActive && !expressionOverride && !dragActive) {
      return EYE_PATHS.happy;
    }
    switch (expression) {
      case "happy":
        return EYE_PATHS.happy;
      case "contented":
        return EYE_PATHS.contented;
      case "eager":
        return EYE_PATHS.eager;
      case "perk":
        return EYE_PATHS.perk;
      case "focused":
        return EYE_PATHS.focused;
      case "sleepy":
        return EYE_PATHS.sleepy;
      case "drowsy":
        return EYE_PATHS.drowsy;
      case "sleep":
        return EYE_PATHS.sleep;
      case "tired":
        return EYE_PATHS.tired;
      case "braced":
        return side === "left" ? EYE_PATHS.bracedLeft : EYE_PATHS.bracedRight;
      case "muted":
        return EYE_PATHS.muted;
      case "curious":
        if (clampedX >= 0) {
          return side === "right" ? EYE_PATHS.curiousTall : EYE_PATHS.curiousSoft;
        }
        return side === "left" ? EYE_PATHS.curiousTall : EYE_PATHS.curiousSoft;
      default:
        return EYE_PATHS.idle;
    }
  };

  const leftPath = basePath("left");
  const rightPath = basePath("right");

  // Subtle per-eye inner brow tilt for Lock-In focus and drooping outer tilt for low-battery tired.
  const leftEyeRotate = expression === "focused" ? 7 : expression === "tired" ? -6 : 0;
  const rightEyeRotate = expression === "focused" ? -7 : expression === "tired" ? 6 : 0;

  // Subtle lean toward incoming dragged file or curious glance.
  const bodyLean = dragActive
    ? clampedX * (4.5 + dragProximity * 4.5)
    : expression === "curious"
      ? clampedX * 3.5
      : 0;

  const eyeColor =
    boostWarm || expression === "braced"
      ? "#FDE68A"
      : expression === "perk"
        ? "#D1FAE5"
        : expression === "sleep"
          ? "rgba(255, 255, 255, 0.86)"
          : "#FFFFFF";
  const eyeGlow =
    boostWarm || expression === "braced"
      ? "drop-shadow(0 0 8px rgba(251, 191, 36, 0.72))"
      : expression === "perk"
        ? "drop-shadow(0 0 8px rgba(52, 211, 153, 0.65))"
        : "drop-shadow(0 0 5px rgba(255, 255, 255, 0.24))";

  // Smooth ~380ms morph for expressions, slower ~550ms droop for sleep, soft ~150ms curve for blinks.
  const pathTransition = blinking
    ? { duration: 0.15, ease: [0.4, 0, 0.2, 1] as const }
    : expression === "drowsy" || expression === "sleep"
      ? { duration: 0.62, ease: EXPRESSION_EASE }
      : expression === "braced" || expression === "muted"
        ? { duration: 0.24, ease: EXPRESSION_EASE }
        : { duration: 0.38, ease: EXPRESSION_EASE };

  // Subtle music groove animation (pauses immediately when audio stops or hidden).
  const grooveAnimate = paused
    ? {
        y: happyLift + vibeBob,
        rotate: bodyLean,
        scale: 1,
        scaleY: 1,
        opacity: 1,
      }
    : expression === "vibing"
      ? {
          y: [happyLift + vibeBob, happyLift + vibeBob - 1.9, happyLift + vibeBob],
          rotate: [-1.4, 1.4, -1.4],
          scale: 1,
          scaleY: 1,
          opacity: 1,
        }
      : expression === "sleep"
        ? {
            y: [happyLift, happyLift + 0.8, happyLift],
            scaleY: [0.94, 1.07, 0.94],
            opacity: [0.78, 0.96, 0.78],
            scale: 1,
            rotate: 0,
          }
        : expression === "perk"
          ? {
              y: [happyLift - 2.6, happyLift],
              scale: [1.08, 1.02],
              scaleY: 1,
              opacity: 1,
              rotate: 0,
            }
          : {
              y: happyLift + vibeBob,
              rotate: bodyLean,
              scale: 1,
              scaleY: 1,
              opacity: 1,
            };

  const grooveTransition = paused
    ? { duration: 0.2, ease: EXPRESSION_EASE }
    : expression === "vibing"
      ? {
          y: { duration: 1.55, repeat: Infinity, ease: "easeInOut" as const },
          rotate: { duration: 3.1, repeat: Infinity, ease: "easeInOut" as const },
        }
      : expression === "sleep"
        ? {
            duration: 3.8,
            repeat: Infinity,
            ease: "easeInOut" as const,
          }
        : expression === "perk"
          ? { type: "spring" as const, stiffness: 260, damping: 20 }
          : { duration: 0.42, ease: EXPRESSION_EASE };

  const shapeScale = expression === "happy" || expression === "contented" ? 1.06 : volBoost * 0.98;

  return (
    <motion.div
      style={{ x: translateX, y: translateY }}
      className="flex shrink-0 items-center justify-center"
    >
      <motion.svg
        width={svgWidth}
        height={svgHeight}
        viewBox="-34 -22 68 44"
        overflow="visible"
        aria-hidden="true"
        initial={false}
        animate={grooveAnimate}
        transition={grooveTransition}
        style={{ filter: eyeGlow, display: "block" }}
      >
        {/* Left Eye: static outer group holds translate so Framer Motion never overwrites it */}
        <g key="eye-left" transform="translate(-14.5, 0)">
          <motion.g
            animate={{
              scaleX: leftPerspective * shapeScale * dragScale,
              scaleY:
                vibeScaleY *
                (expression === "happy" || expression === "contented" ? 1.0 : volBoost) *
                dragScale,
              rotate: leftEyeRotate,
            }}
            transition={{ duration: 0.36, ease: EXPRESSION_EASE }}
            style={{ originX: "0px", originY: "0px" }}
          >
            <motion.path
              id="eye-left"
              initial={false}
              animate={{ d: leftPath }}
              transition={pathTransition}
              fill={eyeColor}
            />
          </motion.g>
        </g>

        {/* Right Eye: static outer group holds translate so Framer Motion never overwrites it */}
        <g key="eye-right" transform="translate(14.5, 0)">
          <motion.g
            animate={{
              scaleX: rightPerspective * shapeScale * dragScale,
              scaleY:
                vibeScaleY *
                (expression === "happy" || expression === "contented" ? 1.0 : volBoost) *
                dragScale,
              rotate: rightEyeRotate,
            }}
            transition={{ duration: 0.36, ease: EXPRESSION_EASE }}
            style={{ originX: "0px", originY: "0px" }}
          >
            <motion.path
              id="eye-right"
              initial={false}
              animate={{ d: rightPath }}
              transition={pathTransition}
              fill={eyeColor}
            />
          </motion.g>
        </g>
      </motion.svg>
    </motion.div>
  );
}

interface CompanionFaceProps {
  lookX: number;
  lookY: number;
  audioPeak: number;
  audioActive: boolean;
  accentKind: AccentKind;
  boostWarm: boolean;
  volumeRatio: number;
  focused?: boolean;
  thinking?: boolean;
  nudgeCue?: boolean;
  bounceKey?: number;
  reaction: CompanionReaction | null;
  onClick: () => void;
}

const FACE_RING_COLORS: Record<AccentKind, string> = {
  idle: "rgba(255, 255, 255, 0.36)",
  gemini: "rgba(251, 191, 36, 0.72)",
  spotify: "rgba(52, 211, 153, 0.70)",
  youtube: "rgba(248, 113, 113, 0.70)",
  audio: "rgba(56, 189, 248, 0.70)",
};

/**
 * Glossy 42×42 circular companion orb used in compact header surfaces.
 */
export function CompanionFace({
  lookX,
  lookY,
  audioPeak,
  audioActive,
  accentKind,
  boostWarm,
  volumeRatio,
  focused = false,
  thinking = false,
  nudgeCue = false,
  bounceKey,
  reaction,
  onClick,
}: CompanionFaceProps) {
  const [hovered, setHovered] = useState(false);
  const bounceControls = useOrbBounce(bounceKey, true);

  const ringColor = boostWarm
    ? "rgba(251, 191, 36, 0.85)"
    : FACE_RING_COLORS[accentKind] ?? FACE_RING_COLORS.idle;

  return (
    <div className="relative shrink-0">
      {audioActive && (
        <motion.span
          animate={{
            scale: 1 + audioPeak * 0.18,
            opacity: 0.22 + audioPeak * 0.32,
          }}
          transition={{ duration: 0.28, ease: EXPRESSION_EASE }}
          className="pointer-events-none absolute -inset-[3px] rounded-full"
          style={{
            border: `1.5px solid ${ringColor}`,
            boxShadow: `0 0 12px ${ringColor}`,
          }}
        />
      )}

      <motion.button
        type="button"
        onClick={onClick}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        whileHover={{ scale: 1.03, y: -1 }}
        whileTap={{ scale: 0.96 }}
        animate={bounceControls}
        transition={{
          scale: { type: "spring", stiffness: 220, damping: 18, mass: 0.9 },
        }}
        aria-label="Open Gemini"
        style={{
          width: 42,
          height: 42,
          background:
            "radial-gradient(circle at 32% 24%, rgba(128,112,214,0.62) 0%, rgba(44,36,88,0.88) 54%, rgba(18,15,38,0.96) 100%)",
          boxShadow: `inset 0 1.5px 1px rgba(255,255,255,0.48), inset 0 -1.5px 2px rgba(255,255,255,0.16), 0 0 0 1px ${ringColor}, 0 6px 16px rgba(0,0,0,0.45)`,
        }}
        className="relative flex cursor-pointer items-center justify-center overflow-hidden rounded-full"
      >
        <span
          className="pointer-events-none absolute inset-x-[6px] top-[2px] h-[14px] rounded-full opacity-55"
          style={{
            background:
              "linear-gradient(180deg, rgba(255,255,255,0.42) 0%, rgba(255,255,255,0) 100%)",
          }}
        />

        <CompanionEyes
          variant="face"
          hovered={hovered}
          lookX={lookX}
          lookY={lookY}
          audioPeak={audioPeak}
          audioActive={audioActive}
          boostWarm={boostWarm}
          volumeRatio={volumeRatio}
          focused={focused}
          thinking={thinking}
          nudgeCue={nudgeCue}
          reaction={reaction}
        />
      </motion.button>

      <motion.span
        initial={false}
        animate={{
          opacity: hovered ? 1 : 0,
          y: hovered ? 0 : 4,
          scale: hovered ? 1 : 0.96,
        }}
        transition={{ duration: 0.22, ease: EXPRESSION_EASE }}
        className="pointer-events-none absolute left-0 top-[47px] z-30 whitespace-nowrap rounded-full bg-[#19162d]/95 px-2.5 py-0.5 text-[10px] font-medium tracking-[-0.01em] text-white/92 shadow-[inset_0_1px_0_rgba(255,255,255,0.22),0_4px_12px_rgba(0,0,0,0.45)]"
      >
        Open Gemini
      </motion.span>
    </div>
  );
}
