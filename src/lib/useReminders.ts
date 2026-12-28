import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as ipc from "./ipc";
import type { ReminderTask } from "../types";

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

export function formatNextReminderRelative(nextRemindAt: number | null, nowSec: number): string {
  if (nextRemindAt === null) return "Paused";
  const diff = nextRemindAt - nowSec;
  if (diff <= 10) return "Due now";
  if (diff < 60) return `in ${Math.ceil(diff)}s`;
  const mins = Math.ceil(diff / 60);
  if (mins < 60) return `in ${mins}m`;
  const hrs = Math.floor(mins / 60);
  const rem = mins % 60;
  return rem === 0 ? `in ${hrs}h` : `in ${hrs}h ${rem}m`;
}

export interface RemindersController {
  tasks: ReminderTask[];
  loaded: boolean;
  armedCount: number;
  dueCount: number;
  dueQueue: ReminderTask[];
  activePeek: ReminderTask | null;
  activePeekIndex: number;
  isPeeking: boolean;
  nowSec: number;
  addTask: (title: string, remindEnabled?: boolean, intervalMinutes?: number) => void;
  toggleComplete: (id: string) => void;
  completeFromPeek: (id: string) => void;
  toggleBell: (id: string) => void;
  setIntervalMinutes: (id: string, minutes: number) => void;
  snoozeTask: (id: string) => void;
  deleteTask: (id: string) => void;
  cyclePeek: () => void;
}

interface UseRemindersOptions {
  demoMode: boolean;
  canPeek: boolean;
}

export function useReminders({
  demoMode,
  canPeek,
}: UseRemindersOptions): RemindersController {
  const [tasks, setTasks] = useState<ReminderTask[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [dueIds, setDueIds] = useState<string[]>([]);
  const [activeIndex, setActiveIndex] = useState(0);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  const tasksRef = useRef<ReminderTask[]>(tasks);
  tasksRef.current = tasks;
  const dueIdsRef = useRef<string[]>(dueIds);
  dueIdsRef.current = dueIds;
  const autoDismissRef = useRef<number | undefined>(undefined);
  const peekShownAtRef = useRef<number>(0);

  // Load persisted reminders (isolated cleanly in --demo mode inside Rust)
  useEffect(() => {
    let alive = true;
    if (!isTauriEnv()) {
      setLoaded(true);
      return;
    }
    void ipc
      .loadReminders()
      .then((list) => {
        if (!alive) return;
        setTasks(list);
        tasksRef.current = list;
        setLoaded(true);
      })
      .catch(() => {
        if (alive) setLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, [demoMode]);

  const checkDueReminders = useCallback(() => {
    const now = Math.floor(Date.now() / 1000);
    setNowSec(now);
    const list = tasksRef.current;
    if (list.length === 0) return;

    const currentDue = dueIdsRef.current;
    const validDue = currentDue.filter((id) => {
      const t = list.find((item) => item.id === id);
      return Boolean(t && !t.completed && t.remindEnabled);
    });

    let changed = validDue.length !== currentDue.length;
    const nextDue = [...validDue];

    for (const task of list) {
      if (
        !task.completed &&
        task.remindEnabled &&
        typeof task.nextRemindAt === "number" &&
        task.nextRemindAt <= now &&
        !nextDue.includes(task.id)
      ) {
        nextDue.push(task.id);
        changed = true;
      }
    }

    if (changed) {
      setDueIds(nextDue);
      dueIdsRef.current = nextDue;
    }
  }, []);

  // Low-overhead 15s timer check (zero heavy polling)
  useEffect(() => {
    const id = window.setInterval(checkDueReminders, CHECK_INTERVAL_MS);
    return () => window.clearInterval(id);
  }, [checkDueReminders]);

  const dueQueue = useMemo(() => {
    const map = new Map(tasks.map((t) => [t.id, t]));
    return dueIds
      .map((id) => map.get(id))
      .filter((t): t is ReminderTask => Boolean(t && !t.completed && t.remindEnabled));
  }, [tasks, dueIds]);

  const clampedIndex =
    dueQueue.length === 0 ? 0 : Math.min(activeIndex, dueQueue.length - 1);
  const activePeek = canPeek && dueQueue.length > 0 ? dueQueue[clampedIndex] : null;
  const isPeeking = activePeek !== null;

  const snoozeTask = useCallback((id: string) => {
    const now = Math.floor(Date.now() / 1000);
    setDueIds((prev) => {
      const next = prev.filter((d) => d !== id);
      dueIdsRef.current = next;
      return next;
    });
    setActiveIndex(0);
    setTasks((prev) =>
      prev.map((t) =>
        t.id === id
          ? {
              ...t,
              nextRemindAt:
                t.remindEnabled && !t.completed
                  ? now + Math.max(1, t.intervalMinutes) * 60
                  : null,
            }
          : t,
      ),
    );
    if (isTauriEnv()) {
      void ipc
        .snoozeReminder(id)
        .then(setTasks)
        .catch(() => {});
    }
  }, []);

  // Auto-dismiss after ~15s if untouched so the pill never nags forever.
  useEffect(() => {
    window.clearTimeout(autoDismissRef.current);
    autoDismissRef.current = undefined;
    if (!activePeek) return;
    peekShownAtRef.current = Date.now();
    const taskId = activePeek.id;
    autoDismissRef.current = window.setTimeout(() => {
      autoDismissRef.current = undefined;
      snoozeTask(taskId);
    }, PEEK_AUTO_DISMISS_MS);
    return () => {
      window.clearTimeout(autoDismissRef.current);
      autoDismissRef.current = undefined;
    };
  }, [activePeek?.id, clampedIndex, snoozeTask]);

  const addTask = useCallback(
    (title: string, remindEnabled = false, intervalMinutes = 60) => {
      const clean = title.trim();
      if (!clean) return;
      const interval = Math.max(1, Math.min(1440, Math.round(intervalMinutes)));
      if (isTauriEnv()) {
        void ipc
          .addReminder(clean, remindEnabled, interval)
          .then((list) => {
            setTasks(list);
            tasksRef.current = list;
          })
          .catch(() => {});
      } else {
        const now = Math.floor(Date.now() / 1000);
        const optimistic: ReminderTask = {
          id: `rem-${Date.now()}`,
          title: clean,
          completed: false,
          remindEnabled,
          intervalMinutes: interval,
          nextRemindAt: remindEnabled ? now + interval * 60 : null,
          createdAt: now,
        };
        setTasks((prev) => [optimistic, ...prev]);
      }
    },
    [],
  );

  const toggleComplete = useCallback((id: string) => {
    const existing = tasksRef.current.find((t) => t.id === id);
    const willComplete = existing ? !existing.completed : true;
    if (willComplete) {
      setDueIds((prev) => {
        const next = prev.filter((d) => d !== id);
        dueIdsRef.current = next;
        return next;
      });
    }
    setTasks((prev) =>
      prev.map((t) =>
        t.id === id
          ? {
              ...t,
              completed: !t.completed,
              nextRemindAt: !t.completed
                ? null
                : t.remindEnabled
                  ? Math.floor(Date.now() / 1000) + Math.max(1, t.intervalMinutes) * 60
                  : null,
            }
          : t,
      ),
    );
    if (isTauriEnv()) {
      void ipc
        .toggleReminderComplete(id)
        .then(setTasks)
        .catch(() => {});
    }
  }, []);

  const completeFromPeek = useCallback(
    (id: string) => {
      const existing = tasksRef.current.find((t) => t.id === id);
      if (existing && !existing.completed) {
        toggleComplete(id);
      } else {
        setDueIds((prev) => prev.filter((d) => d !== id));
      }
      setActiveIndex(0);
    },
    [toggleComplete],
  );

  const toggleBell = useCallback((id: string) => {
    const existing = tasksRef.current.find((t) => t.id === id);
    if (existing?.remindEnabled) {
      setDueIds((prev) => prev.filter((d) => d !== id));
    }
    setTasks((prev) =>
      prev.map((t) =>
        t.id === id
          ? {
              ...t,
              remindEnabled: !t.remindEnabled,
              nextRemindAt:
                !t.remindEnabled && !t.completed
                  ? Math.floor(Date.now() / 1000) + Math.max(1, t.intervalMinutes) * 60
                  : null,
            }
          : t,
      ),
    );
    if (isTauriEnv()) {
      void ipc
        .toggleReminderBell(id)
        .then(setTasks)
        .catch(() => {});
    }
  }, []);

  const setIntervalMinutes = useCallback((id: string, minutes: number) => {
    const clamped = Math.max(1, Math.min(1440, Math.round(minutes)));
    setDueIds((prev) => prev.filter((d) => d !== id));
    setTasks((prev) =>
      prev.map((t) =>
        t.id === id
          ? {
              ...t,
              intervalMinutes: clamped,
              nextRemindAt:
                t.remindEnabled && !t.completed
                  ? Math.floor(Date.now() / 1000) + clamped * 60
                  : null,
            }
          : t,
      ),
    );
    if (isTauriEnv()) {
      void ipc
        .setReminderInterval(id, clamped)
        .then(setTasks)
        .catch(() => {});
    }
  }, []);

  const deleteTask = useCallback((id: string) => {
    setDueIds((prev) => prev.filter((d) => d !== id));
    setTasks((prev) => prev.filter((t) => t.id !== id));
    if (isTauriEnv()) {
      void ipc
        .deleteReminder(id)
        .then(setTasks)
        .catch(() => {});
    }
  }, []);

  const cyclePeek = useCallback(() => {
    setActiveIndex((prev) => (dueQueue.length <= 1 ? 0 : (prev + 1) % dueQueue.length));
  }, [dueQueue.length]);

  const armedCount = useMemo(
    () => tasks.filter((t) => !t.completed && t.remindEnabled).length,
    [tasks],
  );

  return {
    tasks,
    loaded,
    armedCount,
    dueCount: dueQueue.length,
    dueQueue,
    activePeek,
    activePeekIndex: clampedIndex,
    isPeeking,
    nowSec,
    addTask,
    toggleComplete,
    completeFromPeek,
    toggleBell,
    setIntervalMinutes,
    snoozeTask,
    deleteTask,
    cyclePeek,
  };
}
