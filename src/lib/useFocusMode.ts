import { useCallback, useEffect, useRef, useState } from "react";
import {
  DEMO_CLASSES,
  DEMO_EXTRACURRICULARS,
  DEMO_SAND,
} from "./demoData";
import * as ipc from "./ipc";
import type {
  ExtracurricularItem,
  FocusNudgeKind,
  FocusPersistedData,
  FocusSandData,
  FocusSettings,
  FocusTag,
  LockInClassItem,
} from "../types";

const STORAGE_KEY = "gemini-island-focus-v1";
const MIN_POUR_SECONDS = 10;

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const DEFAULT_SETTINGS: FocusSettings = {
  breakIntervalMin: 50,
  waterIntervalMin: 45,
};

export const GENERAL_FOCUS_TAG: FocusTag = {
  label: "General",
  category: "general",
  color: "#FFFFFF",
};

const EXTRA_COLORS = [
  "#38BDF8",
  "#34D399",
  "#A78BFA",
  "#FBBF24",
  "#F472B6",
  "#60A5FA",
];

const EMPTY_SAND: FocusSandData = {
  totalSeconds: 0,
  sessionCount: 0,
  byTag: {},
  sessions: [],
};

function todayKey(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function loadPersisted(): FocusPersistedData {
  const today = todayKey();
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      return {
        dateKey: today,
        todaySeconds: 0,
        waterCount: 0,
        settings: { ...DEFAULT_SETTINGS },
        extracurriculars: [],
      };
    }
    const parsed = JSON.parse(raw) as Partial<FocusPersistedData>;
    const settings: FocusSettings = {
      breakIntervalMin:
        typeof parsed.settings?.breakIntervalMin === "number"
          ? parsed.settings.breakIntervalMin
          : DEFAULT_SETTINGS.breakIntervalMin,
      waterIntervalMin:
        typeof parsed.settings?.waterIntervalMin === "number"
          ? parsed.settings.waterIntervalMin
          : DEFAULT_SETTINGS.waterIntervalMin,
    };
    const extracurriculars = Array.isArray(parsed.extracurriculars)
      ? parsed.extracurriculars.filter(
          (e): e is ExtracurricularItem =>
            typeof e?.id === "string" && typeof e?.title === "string",
        )
      : [];
    const classStartDate =
      typeof parsed.classStartDate === "string" ? parsed.classStartDate : undefined;
    if (parsed.dateKey !== today) {
      return {
        dateKey: today,
        todaySeconds: 0,
        waterCount: 0,
        settings,
        extracurriculars,
        classStartDate,
      };
    }
    return {
      dateKey: today,
      todaySeconds: Math.max(0, Math.floor(parsed.todaySeconds ?? 0)),
      waterCount: Math.max(0, Math.floor(parsed.waterCount ?? 0)),
      settings,
      extracurriculars,
      classStartDate,
    };
  } catch {
    return {
      dateKey: today,
      todaySeconds: 0,
      waterCount: 0,
      settings: { ...DEFAULT_SETTINGS },
      extracurriculars: [],
    };
  }
}

function savePersisted(data: FocusPersistedData) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
  } catch {
    // ignore storage quota errors
  }
}

export interface SandPourEvent {
  id: number;
  seconds: number;
  label: string;
  color: string;
}

export interface FocusModeController {
  lockedIn: boolean;
  paused: boolean;
  sessionSeconds: number;
  todaySeconds: number;
  waterCount: number;
  settings: FocusSettings;
  breakRemainingSecs: number | null;
  waterRemainingSecs: number | null;
  activeNudge: FocusNudgeKind | null;
  // Pre-lock-in tags
  activeTag: FocusTag;
  selectTag: (tag: FocusTag) => void;
  classes: LockInClassItem[];
  classesLoading: boolean;
  classesError: string | null;
  classStartDate: string;
  setClassStartDate: (date: string) => void;
  refreshClasses: (force?: boolean, startDateOverride?: string) => Promise<void>;
  hideClass: (id: string) => void;
  addCustomClass: (title: string) => void;
  extracurriculars: ExtracurricularItem[];
  addExtracurricular: (title: string) => void;
  removeExtracurricular: (id: string) => void;
  // Sand timer collection
  sand: FocusSandData;
  pouringEvent: SandPourEvent | null;
  resetSand: () => void;
  // Controls
  startLockIn: () => void;
  togglePause: () => void;
  endLockIn: () => { saved: boolean; seconds: number };
  logWater: () => void;
  setBreakInterval: (mins: number) => void;
  setWaterInterval: (mins: number) => void;
  dismissNudge: () => void;
}

export function useFocusMode(demoMode = false): FocusModeController {
  const [persisted, setPersisted] = useState<FocusPersistedData>(() => loadPersisted());
  const demoSeededRef = useRef(false);
  const [lockedIn, setLockedIn] = useState(false);
  const [paused, setPaused] = useState(false);
  const [sessionSeconds, setSessionSeconds] = useState(0);
  const [breakRemainingSecs, setBreakRemainingSecs] = useState<number | null>(null);
  const [waterRemainingSecs, setWaterRemainingSecs] = useState<number | null>(null);
  const [activeNudge, setActiveNudge] = useState<FocusNudgeKind | null>(null);

  const [activeTag, setActiveTag] = useState<FocusTag>(GENERAL_FOCUS_TAG);
  const [classes, setClasses] = useState<LockInClassItem[]>([]);
  const [classesLoading, setClassesLoading] = useState(false);
  const [classesError, setClassesError] = useState<string | null>(null);

  const [sand, setSand] = useState<FocusSandData>(EMPTY_SAND);
  const [pouringEvent, setPouringEvent] = useState<SandPourEvent | null>(null);
  const pourCounterRef = useRef(0);
  const pourTimerRef = useRef<number | undefined>(undefined);

  // Keep latest refs for synchronous endLockIn.
  const sessionSecondsRef = useRef(sessionSeconds);
  sessionSecondsRef.current = sessionSeconds;
  const activeTagRef = useRef(activeTag);
  activeTagRef.current = activeTag;

  useEffect(() => {
    if (demoMode) return;
    savePersisted(persisted);
  }, [persisted, demoMode]);

  useEffect(() => {
    return () => window.clearTimeout(pourTimerRef.current);
  }, []);

  // Load persisted sand data once on startup.
  useEffect(() => {
    if (!isTauriEnv() || demoMode) return;
    void ipc
      .loadFocusSand()
      .then(setSand)
      .catch(() => {});
  }, [demoMode]);

  const classStartDate = persisted.classStartDate ?? "";
  const classStartDateRef = useRef(classStartDate);
  classStartDateRef.current = classStartDate;

  const setClassStartDate = useCallback((date: string) => {
    setPersisted((prev) => ({
      ...prev,
      classStartDate: date.trim() || undefined,
    }));
  }, []);

  const refreshClasses = useCallback(
    async (force = false, startDateOverride?: string) => {
      if (!isTauriEnv() || demoMode) return;
      setClassesLoading(true);
      setClassesError(null);
      try {
        const effectiveStart = startDateOverride ?? classStartDateRef.current;
        const items = await ipc.fetchLockInClasses(
          force,
          effectiveStart || undefined,
        );
        setClasses(items);
      } catch (err) {
        setClassesError(
          typeof err === "string"
            ? err
            : "Could not load classes from Google Calendar",
        );
      } finally {
        setClassesLoading(false);
      }
    },
    [demoMode],
  );

  // Load cached classes once on startup.
  useEffect(() => {
    if (!demoMode) {
      if (demoSeededRef.current) {
        demoSeededRef.current = false;
        setPersisted(loadPersisted());
        if (isTauriEnv()) {
          void ipc.loadFocusSand().then(setSand).catch(() => {});
          void refreshClasses(false);
        }
      }
      return;
    }
    if (demoSeededRef.current) return;
    demoSeededRef.current = true;
    setClasses(DEMO_CLASSES);
    setSand(DEMO_SAND);
    setPersisted({
      dateKey: todayKey(),
      todaySeconds: 7800,
      waterCount: 4,
      settings: { ...DEFAULT_SETTINGS },
      extracurriculars: DEMO_EXTRACURRICULARS,
    });
  }, [demoMode, refreshClasses]);

  useEffect(() => {
    if (demoMode) return;
    void refreshClasses(false);
  }, [refreshClasses, demoMode]);

  const classesRef = useRef(classes);
  classesRef.current = classes;

  const hideClass = useCallback((id: string) => {
    const hiddenItem = classesRef.current.find((c) => c.id === id);
    setClasses((prev) => {
      const next = prev.map((c) => (c.id === id ? { ...c, hidden: true } : c));
      if (isTauriEnv() && !demoMode) void ipc.saveLockInClasses(next);
      return next;
    });
    if (hiddenItem) {
      setActiveTag((cur) =>
        cur.category === "class" && cur.label === hiddenItem.title
          ? GENERAL_FOCUS_TAG
          : cur,
      );
    }
  }, [demoMode]);

  const addCustomClass = useCallback((rawTitle: string) => {
    const title = rawTitle.trim();
    if (!title) return;
    setClasses((prev) => {
      const exists = prev.find((c) => c.title.toLowerCase() === title.toLowerCase());
      let next: LockInClassItem[];
      if (exists) {
        next = prev.map((c) => (c.id === exists.id ? { ...c, hidden: false } : c));
      } else {
        const color = EXTRA_COLORS[prev.length % EXTRA_COLORS.length];
        next = [
          ...prev,
          {
            id: `custom-cls-${Date.now()}`,
            title,
            color,
            hidden: false,
            isCustom: true,
          },
        ].sort((a, b) => a.title.toLowerCase().localeCompare(b.title.toLowerCase()));
      }
      if (isTauriEnv() && !demoMode) void ipc.saveLockInClasses(next);
      return next;
    });
  }, [demoMode]);

  const addExtracurricular = useCallback((rawTitle: string) => {
    const title = rawTitle.trim();
    if (!title) return;
    setPersisted((prev) => {
      const existing = prev.extracurriculars ?? [];
      if (existing.some((e) => e.title.toLowerCase() === title.toLowerCase())) {
        return prev;
      }
      const color = EXTRA_COLORS[(existing.length + 2) % EXTRA_COLORS.length];
      return {
        ...prev,
        extracurriculars: [
          ...existing,
          { id: `ec-${Date.now()}`, title, color },
        ],
      };
    });
  }, []);

  const removeExtracurricular = useCallback((id: string) => {
    setPersisted((prev) => {
      const existing = prev.extracurriculars ?? [];
      const removed = existing.find((e) => e.id === id);
      if (removed) {
        setActiveTag((cur) =>
          cur.category === "extracurricular" && cur.label === removed.title
            ? GENERAL_FOCUS_TAG
            : cur,
        );
      }
      return {
        ...prev,
        extracurriculars: existing.filter((e) => e.id !== id),
      };
    });
  }, []);

  const selectTag = useCallback((tag: FocusTag) => {
    setActiveTag((cur) =>
      cur.category === tag.category && cur.label === tag.label
        ? GENERAL_FOCUS_TAG
        : tag,
    );
  }, []);

  const resetSand = useCallback(() => {
    setSand(EMPTY_SAND);
    setPouringEvent(null);
    if (isTauriEnv() && !demoMode) {
      void ipc.resetFocusSand().then(setSand);
    }
  }, [demoMode]);

  // Single 1-second timer that runs ONLY while Locked In and not paused (0% idle bloat).
  useEffect(() => {
    if (!lockedIn || paused) return;

    const id = window.setInterval(() => {
      setSessionSeconds((s) => s + 1);
      setPersisted((prev) => {
        const today = todayKey();
        if (prev.dateKey !== today) {
          return {
            dateKey: today,
            todaySeconds: 1,
            waterCount: 0,
            settings: prev.settings,
            extracurriculars: prev.extracurriculars,
            classStartDate: prev.classStartDate,
          };
        }
        return {
          ...prev,
          todaySeconds: prev.todaySeconds + 1,
        };
      });

      setBreakRemainingSecs((prev) => {
        if (prev === null) return null;
        if (prev <= 1) {
          setActiveNudge((cur) => cur ?? "break");
          return 0;
        }
        return prev - 1;
      });

      setWaterRemainingSecs((prev) => {
        if (prev === null) return null;
        if (prev <= 1) {
          setActiveNudge((cur) => cur ?? "water");
          return 0;
        }
        return prev - 1;
      });
    }, 1000);

    return () => window.clearInterval(id);
  }, [lockedIn, paused]);

  const startLockIn = useCallback(() => {
    setLockedIn(true);
    setPaused(false);
    setSessionSeconds(0);
    setActiveNudge(null);
    setBreakRemainingSecs(
      persisted.settings.breakIntervalMin > 0
        ? persisted.settings.breakIntervalMin * 60
        : null,
    );
    setWaterRemainingSecs(
      persisted.settings.waterIntervalMin > 0
        ? persisted.settings.waterIntervalMin * 60
        : null,
    );
  }, [persisted.settings.breakIntervalMin, persisted.settings.waterIntervalMin]);

  const togglePause = useCallback(() => {
    if (!lockedIn) return;
    setPaused((p) => !p);
  }, [lockedIn]);

  const endLockIn = useCallback(() => {
    const elapsed = sessionSecondsRef.current;
    const tag = activeTagRef.current;
    setLockedIn(false);
    setPaused(false);
    setSessionSeconds(0);
    setBreakRemainingSecs(null);
    setWaterRemainingSecs(null);
    setActiveNudge(null);

    if (elapsed >= MIN_POUR_SECONDS) {
      pourCounterRef.current += 1;
      const evt: SandPourEvent = {
        id: pourCounterRef.current,
        seconds: elapsed,
        label: tag.label,
        color: tag.color || "#FDE68A",
      };
      setPouringEvent(evt);
      window.clearTimeout(pourTimerRef.current);
      pourTimerRef.current = window.setTimeout(() => {
        setPouringEvent((cur) => (cur?.id === evt.id ? null : cur));
      }, 1750);

      // Optimistic local update + durable Rust disk write.
      setSand((prev) => {
        const key = `${tag.category}:${tag.label.toLowerCase()}`;
        const existing = prev.byTag[key];
        const prevSessions = prev.sessions ?? [];
        return {
          totalSeconds: prev.totalSeconds + elapsed,
          sessionCount: (prev.sessionCount ?? prevSessions.length) + 1,
          byTag: {
            ...prev.byTag,
            [key]: {
              label: tag.label,
              category: tag.category,
              color: tag.color || "#FFFFFF",
              seconds: (existing?.seconds ?? 0) + elapsed,
            },
          },
          sessions: [
            ...prevSessions,
            {
              label: tag.label,
              category: tag.category,
              color: tag.color || "#FFFFFF",
              seconds: elapsed,
              timestamp: Math.floor(Date.now() / 1000),
            },
          ],
        };
      });

      if (isTauriEnv() && !demoMode) {
        void ipc
          .recordFocusSandSession(tag.label, tag.category, tag.color, elapsed)
          .then(setSand)
          .catch(() => {});
      }
      return { saved: true, seconds: elapsed };
    }
    return { saved: false, seconds: elapsed };
  }, [demoMode]);

  const logWater = useCallback(() => {
    setPersisted((prev) => ({
      ...prev,
      dateKey: todayKey(),
      waterCount: prev.waterCount + 1,
    }));
    if (lockedIn && persisted.settings.waterIntervalMin > 0) {
      setWaterRemainingSecs(persisted.settings.waterIntervalMin * 60);
    }
    setActiveNudge((cur) => (cur === "water" ? null : cur));
  }, [lockedIn, persisted.settings.waterIntervalMin]);

  const setBreakInterval = useCallback(
    (mins: number) => {
      setPersisted((prev) => ({
        ...prev,
        settings: { ...prev.settings, breakIntervalMin: mins },
      }));
      if (lockedIn) {
        setBreakRemainingSecs(mins > 0 ? mins * 60 : null);
      }
      if (mins === 0) {
        setActiveNudge((cur) => (cur === "break" ? null : cur));
      }
    },
    [lockedIn],
  );

  const setWaterInterval = useCallback(
    (mins: number) => {
      setPersisted((prev) => ({
        ...prev,
        settings: { ...prev.settings, waterIntervalMin: mins },
      }));
      if (lockedIn) {
        setWaterRemainingSecs(mins > 0 ? mins * 60 : null);
      }
      if (mins === 0) {
        setActiveNudge((cur) => (cur === "water" ? null : cur));
      }
    },
    [lockedIn],
  );

  const dismissNudge = useCallback(() => {
    if (activeNudge === "water") {
      setPersisted((prev) => ({
        ...prev,
        dateKey: todayKey(),
        waterCount: prev.waterCount + 1,
      }));
      setWaterRemainingSecs(
        persisted.settings.waterIntervalMin > 0
          ? persisted.settings.waterIntervalMin * 60
          : null,
      );
    } else if (activeNudge === "break") {
      setBreakRemainingSecs(
        persisted.settings.breakIntervalMin > 0
          ? persisted.settings.breakIntervalMin * 60
          : null,
      );
    }
    setActiveNudge(null);
  }, [activeNudge, persisted.settings.breakIntervalMin, persisted.settings.waterIntervalMin]);

  return {
    lockedIn,
    paused,
    sessionSeconds,
    todaySeconds: persisted.todaySeconds,
    waterCount: persisted.waterCount,
    settings: persisted.settings,
    breakRemainingSecs,
    waterRemainingSecs,
    activeNudge,
    activeTag,
    selectTag,
    classes,
    classesLoading,
    classesError,
    classStartDate,
    setClassStartDate,
    refreshClasses,
    hideClass,
    addCustomClass,
    extracurriculars: persisted.extracurriculars ?? [],
    addExtracurricular,
    removeExtracurricular,
    sand,
    pouringEvent,
    resetSand,
    startLockIn,
    togglePause,
    endLockIn,
    logWater,
    setBreakInterval,
    setWaterInterval,
    dismissNudge,
  };
}
