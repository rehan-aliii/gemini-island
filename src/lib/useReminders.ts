import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as ipc from "./ipc";
import type { CalendarTask, TaskReminderPrefs } from "../types";

const CHECK_INTERVAL_MS = 15_000;
const PEEK_AUTO_DISMISS_MS = 15_000;

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function formatIntervalShort(minutes: number): string {
  const m = Math.max(1, Math.round(minutes));
  if (m >= 60 && m % 60 === 0) return `${m / 60}h`;
  if (m > 60) {
    const h = Math.floor(m / 60);
    const rem = m % 60;
    return `${h}h ${rem}m`;
  }
  return `${m}m`;
}

export interface TaskRemindersController {
  prefs: TaskReminderPrefs;
  loaded: boolean;
  eligibleTasks: CalendarTask[];
  activePeekTask: CalendarTask | null;
  activePeekIndex: number;
  isPeeking: boolean;
  isDueWaiting: boolean;
  isTaskMuted: (taskId: string) => boolean;
  setEnabled: (enabled: boolean) => void;
  setIntervalMinutes: (minutes: number) => void;
  toggleTaskMute: (taskId: string) => void;
  snooze: () => void;
  completeFromPeek: (taskId: string) => void;
  cyclePeek: () => void;
}

interface UseTaskRemindersOptions {
  tasks: CalendarTask[];
  todayDate: string;
  demoMode: boolean;
  canPeek: boolean;
  onCompleteTask: (taskId: string) => void;
}

const DEFAULT_PREFS: TaskReminderPrefs = {
  enabled: false,
  intervalMinutes: 60,
  mutedTaskIds: [],
  nextRemindAt: null,
};

export function useTaskReminders({
  tasks,
  todayDate,
  demoMode,
  canPeek,
  onCompleteTask,
}: UseTaskRemindersOptions): TaskRemindersController {
  const [prefs, setPrefs] = useState<TaskReminderPrefs>(DEFAULT_PREFS);
  const [loaded, setLoaded] = useState(false);
  const [dueActive, setDueActive] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);

  const prefsRef = useRef(prefs);
  prefsRef.current = prefs;
  const dueActiveRef = useRef(dueActive);
  dueActiveRef.current = dueActive;
  const autoDismissRef = useRef<number | undefined>(undefined);

  // Load persisted reminder prefs (isolated in --demo mode inside Rust)
  useEffect(() => {
    let alive = true;
    if (!isTauriEnv()) {
      setLoaded(true);
      return;
    }
    void ipc
      .loadTaskReminderPrefs()
      .then((res) => {
        if (!alive) return;
        setPrefs(res);
        prefsRef.current = res;
        setLoaded(true);
      })
      .catch(() => {
        if (alive) setLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, [demoMode]);

  const mutedSet = useMemo(
    () => new Set(prefs.mutedTaskIds),
    [prefs.mutedTaskIds],
  );

  // Zero-friction default: turning "Remind me" ON includes every uncompleted unmuted task.
  // Prioritize today's tasks first, then earliest upcoming dates.
  const eligibleTasks = useMemo(() => {
    return tasks
      .filter((t) => !t.completed && !mutedSet.has(t.id))
      .sort((a, b) => {
        const aToday = a.date === todayDate ? 0 : 1;
        const bToday = b.date === todayDate ? 0 : 1;
        if (aToday !== bToday) return aToday - bToday;
        return a.date.localeCompare(b.date);
      });
  }, [tasks, mutedSet, todayDate]);

  const eligibleCountRef = useRef(eligibleTasks.length);
  eligibleCountRef.current = eligibleTasks.length;

  // Lightweight 15s timer check — runs ONLY while "Remind me" is ON and uncompleted tasks exist.
  useEffect(() => {
    if (!prefs.enabled || eligibleTasks.length === 0) {
      if (dueActiveRef.current) setDueActive(false);
      return;
    }

    const check = () => {
      const p = prefsRef.current;
      if (!p.enabled || eligibleCountRef.current === 0) {
        setDueActive(false);
        return;
      }
      if (typeof p.nextRemindAt !== "number") return;
      const nowSec = Math.floor(Date.now() / 1000);
      if (nowSec >= p.nextRemindAt && !dueActiveRef.current) {
        setActiveIndex(0);
        setDueActive(true);
      }
    };

    check();
    const id = window.setInterval(check, CHECK_INTERVAL_MS);
    return () => window.clearInterval(id);
  }, [prefs.enabled, prefs.nextRemindAt, eligibleTasks.length]);

  const clampedIndex =
    eligibleTasks.length === 0 ? 0 : activeIndex % eligibleTasks.length;
  const activePeekTask =
    canPeek && dueActive && prefs.enabled && eligibleTasks.length > 0
      ? eligibleTasks[clampedIndex]
      : null;
  const isPeeking = activePeekTask !== null;
  const isDueWaiting = !canPeek && dueActive && prefs.enabled && eligibleTasks.length > 0;

  const snooze = useCallback(() => {
    setDueActive(false);
    dueActiveRef.current = false;
    setActiveIndex(0);
    const interval = Math.max(1, prefsRef.current.intervalMinutes);
    const nextAt = Math.floor(Date.now() / 1000) + interval * 60;
    setPrefs((prev) => ({
      ...prev,
      nextRemindAt: prev.enabled ? nextAt : null,
    }));
    if (isTauriEnv() && !demoMode) {
      void ipc
        .snoozeTaskReminders()
        .then(setPrefs)
        .catch(() => {});
    }
  }, [demoMode]);

  // Gentle 15s auto-dismiss if untouched (resets timer for another full interval).
  useEffect(() => {
    window.clearTimeout(autoDismissRef.current);
    autoDismissRef.current = undefined;
    if (!activePeekTask) return;
    autoDismissRef.current = window.setTimeout(() => {
      autoDismissRef.current = undefined;
      snooze();
    }, PEEK_AUTO_DISMISS_MS);
    return () => {
      window.clearTimeout(autoDismissRef.current);
      autoDismissRef.current = undefined;
    };
  }, [activePeekTask?.id, clampedIndex, snooze]);

  const setEnabled = useCallback((enabled: boolean) => {
    const interval = Math.max(1, prefsRef.current.intervalMinutes);
    const nextAt = enabled ? Math.floor(Date.now() / 1000) + interval * 60 : null;
    setDueActive(false);
    dueActiveRef.current = false;
    setActiveIndex(0);
    setPrefs((prev) => ({
      ...prev,
      enabled,
      nextRemindAt: nextAt,
    }));
    if (isTauriEnv() && !demoMode) {
      void ipc
        .setTaskRemindersEnabled(enabled)
        .then(setPrefs)
        .catch(() => {});
    }
  }, [demoMode]);

  const setIntervalMinutes = useCallback((minutes: number) => {
    const clamped = Math.max(1, Math.min(1440, Math.round(minutes)));
    const nextAt = prefsRef.current.enabled
      ? Math.floor(Date.now() / 1000) + clamped * 60
      : null;
    setDueActive(false);
    dueActiveRef.current = false;
    setActiveIndex(0);
    setPrefs((prev) => ({
      ...prev,
      intervalMinutes: clamped,
      nextRemindAt: nextAt,
    }));
    if (isTauriEnv() && !demoMode) {
      void ipc
        .setTaskReminderInterval(clamped)
        .then(setPrefs)
        .catch(() => {});
    }
  }, [demoMode]);

  const toggleTaskMute = useCallback((taskId: string) => {
    setPrefs((prev) => {
      const exists = prev.mutedTaskIds.includes(taskId);
      const mutedTaskIds = exists
        ? prev.mutedTaskIds.filter((id) => id !== taskId)
        : [...prev.mutedTaskIds, taskId];
      return { ...prev, mutedTaskIds };
    });
    if (isTauriEnv() && !demoMode) {
      void ipc
        .toggleTaskReminderMute(taskId)
        .then(setPrefs)
        .catch(() => {});
    }
  }, [demoMode]);

  const isTaskMuted = useCallback(
    (taskId: string) => mutedSet.has(taskId),
    [mutedSet],
  );

  const completeFromPeek = useCallback(
    (taskId: string) => {
      onCompleteTask(taskId);
      snooze();
    },
    [onCompleteTask, snooze],
  );

  const cyclePeek = useCallback(() => {
    if (eligibleTasks.length <= 1) return;
    setActiveIndex((prev) => (prev + 1) % eligibleTasks.length);
  }, [eligibleTasks.length]);

  return {
    prefs,
    loaded,
    eligibleTasks,
    activePeekTask,
    activePeekIndex: clampedIndex,
    isPeeking,
    isDueWaiting,
    isTaskMuted,
    setEnabled,
    setIntervalMinutes,
    toggleTaskMute,
    snooze,
    completeFromPeek,
    cyclePeek,
  };
}
