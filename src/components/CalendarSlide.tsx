import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import {
  Bell,
  BellOff,
  Calendar as CalendarIcon,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  Loader2,
  LogOut,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Video,
} from "lucide-react";
import { AnimatePresence, motion } from "framer-motion";
import {
  formatIntervalShort,
  type TaskRemindersController,
} from "../lib/useReminders";
import type { CalendarAgenda } from "../types";

const REMINDER_PRESETS = [15, 30, 60, 120, 180] as const;

interface CalendarSlideProps {
  agenda: CalendarAgenda;
  loading: boolean;
  reminders: TaskRemindersController;
  onSignIn: (clientId: string, clientSecret: string) => void;
  onCancelSignIn: () => void;
  onDisconnect: () => void;
  onSelectWeek: (weekStart: string) => void;
  onRefresh: () => void;
  onAddTask: (title: string, date: string) => void;
  onToggleTask: (id: string) => void;
  onDeleteTask: (id: string) => void;
  onOpenExternal: (url: string) => void;
  onTaskCompleted?: () => void;
}

const WEEKDAY_SHORT = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const SPRING_PRESS = {
  type: "spring" as const,
  stiffness: 280,
  damping: 26,
};

const SPRING_PILL = {
  type: "spring" as const,
  stiffness: 300,
  damping: 32,
};

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;

function parseDateKey(key: string): Date {
  const [y, m, d] = key.split("-").map(Number);
  if (!y || !m || !d) return new Date();
  return new Date(y, m - 1, d);
}

function toDateKey(dt: Date): string {
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function addDaysKey(key: string, delta: number): string {
  const dt = parseDateKey(key);
  dt.setDate(dt.getDate() + delta);
  return toDateKey(dt);
}

function weekStartSunday(key: string): string {
  const dt = parseDateKey(key);
  dt.setDate(dt.getDate() - dt.getDay());
  return toDateKey(dt);
}

function formatWeekRange(weekStart: string): string {
  const start = parseDateKey(weekStart);
  const end = parseDateKey(addDaysKey(weekStart, 6));
  const startMonth = start.toLocaleDateString("en-US", { month: "short" });
  const endMonth = end.toLocaleDateString("en-US", { month: "short" });
  if (start.getMonth() === end.getMonth()) {
    return `${startMonth} ${start.getDate()} – ${end.getDate()}`;
  }
  return `${startMonth} ${start.getDate()} – ${endMonth} ${end.getDate()}`;
}

function formatSelectedDayShort(key: string, todayKey: string): string {
  if (key === todayKey) return "Today";
  const dt = parseDateKey(key);
  return dt.toLocaleDateString("en-US", {
    weekday: "short",
    day: "numeric",
  });
}

function meetingChipLabel(url: string): string {
  if (url.includes("zoom.us")) return "Zoom";
  if (url.includes("teams.microsoft.com")) return "Teams";
  return "Join";
}

export function CalendarSlide({
  agenda,
  loading,
  reminders,
  onSignIn,
  onCancelSignIn,
  onDisconnect,
  onSelectWeek,
  onRefresh,
  onAddTask,
  onToggleTask,
  onDeleteTask,
  onOpenExternal,
  onTaskCompleted,
}: CalendarSlideProps) {
  const [clientId, setClientId] = useState(agenda.savedClientId ?? "");
  const [clientSecret, setClientSecret] = useState(agenda.savedClientSecret ?? "");
  const [selectedDate, setSelectedDate] = useState(agenda.todayDate);
  const [draft, setDraft] = useState("");
  const [intervalMenuOpen, setIntervalMenuOpen] = useState(false);
  const [customMinDraft, setCustomMinDraft] = useState("");
  const prefilledClientIdRef = useRef(Boolean(agenda.savedClientId));
  const prefilledClientSecretRef = useRef(Boolean(agenda.savedClientSecret));

  useEffect(() => {
    if (!prefilledClientIdRef.current && agenda.savedClientId) {
      prefilledClientIdRef.current = true;
      setClientId(agenda.savedClientId);
    }
  }, [agenda.savedClientId]);

  useEffect(() => {
    if (!prefilledClientSecretRef.current && agenda.savedClientSecret) {
      prefilledClientSecretRef.current = true;
      setClientSecret(agenda.savedClientSecret);
    }
  }, [agenda.savedClientSecret]);

  const currentWeekStart = useMemo(
    () => weekStartSunday(agenda.todayDate),
    [agenda.todayDate],
  );
  const isViewingCurrentWeek = agenda.weekStart === currentWeekStart;

  const weekDays = useMemo(() => {
    return Array.from({ length: 7 }, (_, i) => {
      const key = addDaysKey(agenda.weekStart, i);
      const dt = parseDateKey(key);
      return {
        key,
        weekday: WEEKDAY_SHORT[dt.getDay()],
        dayNum: dt.getDate(),
      };
    });
  }, [agenda.weekStart]);

  useEffect(() => {
    const inWeek = weekDays.some((d) => d.key === selectedDate);
    if (!inWeek) {
      setSelectedDate(
        isViewingCurrentWeek ? agenda.todayDate : agenda.weekStart,
      );
    }
  }, [agenda.weekStart, agenda.todayDate, isViewingCurrentWeek, selectedDate, weekDays]);

  const indicatorsByDate = useMemo(() => {
    const map = new Map<string, { hasEvents: boolean; hasOpenTasks: boolean }>();
    for (const evt of agenda.events) {
      const cur = map.get(evt.date) ?? { hasEvents: false, hasOpenTasks: false };
      cur.hasEvents = true;
      map.set(evt.date, cur);
    }
    for (const task of agenda.tasks) {
      if (!task.completed) {
        const cur = map.get(task.date) ?? { hasEvents: false, hasOpenTasks: false };
        cur.hasOpenTasks = true;
        map.set(task.date, cur);
      }
    }
    return map;
  }, [agenda.events, agenda.tasks]);

  const dayEvents = useMemo(
    () => agenda.events.filter((e) => e.date === selectedDate),
    [agenda.events, selectedDate],
  );

  // Open tasks automatically sorted above completed tasks.
  const sortedDayTasks = useMemo(() => {
    const list = agenda.tasks.filter((t) => t.date === selectedDate);
    return [...list].sort((a, b) => Number(a.completed) - Number(b.completed));
  }, [agenda.tasks, selectedDate]);

  const openTaskCount = useMemo(
    () => sortedDayTasks.filter((t) => !t.completed).length,
    [sortedDayTasks],
  );

  const handleSignOut = () => {
    setClientId("");
    setClientSecret("");
    onDisconnect();
  };

  const handleAuthSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (!clientId.trim() || !clientSecret.trim()) return;
    onSignIn(clientId.trim(), clientSecret.trim());
  };

  const handleAddSubmit = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = draft.trim();
    if (!trimmed) return;
    onAddTask(trimmed, selectedDate);
    setDraft("");
  };

  const shiftWeek = (deltaWeeks: -1 | 1) => {
    const nextStart = addDaysKey(agenda.weekStart, deltaWeeks * 7);
    onSelectWeek(nextStart);
    setSelectedDate(
      nextStart === currentWeekStart ? agenda.todayDate : nextStart,
    );
  };

  const jumpToday = () => {
    setSelectedDate(agenda.todayDate);
    if (!isViewingCurrentWeek) {
      onSelectWeek(currentWeekStart);
    } else {
      onRefresh();
    }
  };

  /* ================= DISCONNECTED: COMPACT OAUTH CONNECT CARD ================= */
  if (!agenda.connected) {
    return (
      <div
        className="flex h-full items-center gap-5 px-6 pb-5 pt-2"
        data-no-swipe="true"
      >
        <div className="flex w-[190px] shrink-0 flex-col justify-between gap-3 rounded-2xl bg-white/[0.06] p-4">
          <div className="flex flex-col gap-2">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-white/12 text-white/92">
              <CalendarIcon className="h-4.5 w-4.5" />
            </div>
            <h3 className="text-[14px] font-semibold leading-tight tracking-[-0.02em] text-white/96 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
              Connect Google Calendar
            </h3>
            <p className="text-[11px] leading-snug text-white/58">
              Paste your Desktop OAuth credentials once to sync events &amp; tasks.
            </p>
          </div>
          <span className="flex items-center gap-1.5 text-[10px] text-white/48">
            <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-emerald-400/85" />
            Encrypted with DPAPI
          </span>
        </div>

        <form onSubmit={handleAuthSubmit} className="flex min-w-0 flex-1 flex-col gap-2.5">
          <div className="flex flex-col gap-1">
            <label
              htmlFor="gcal-client-id"
              className="px-1 text-[10px] font-semibold tracking-[0.06em] text-white/52 uppercase"
            >
              Client ID
            </label>
            <input
              id="gcal-client-id"
              type="text"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              disabled={agenda.authInProgress}
              placeholder="123456-abc.apps.googleusercontent.com"
              className="h-9 rounded-xl bg-white/[0.07] px-3 text-[12px] text-white/95 placeholder:text-white/32 outline-none transition-colors focus:bg-white/[0.11] disabled:opacity-50"
            />
          </div>

          <div className="flex flex-col gap-1">
            <label
              htmlFor="gcal-client-secret"
              className="px-1 text-[10px] font-semibold tracking-[0.06em] text-white/52 uppercase"
            >
              Client Secret
            </label>
            <input
              id="gcal-client-secret"
              type="password"
              value={clientSecret}
              onChange={(e) => setClientSecret(e.target.value)}
              disabled={agenda.authInProgress}
              placeholder="GOCSPX-..."
              className="h-9 rounded-xl bg-white/[0.07] px-3 text-[12px] text-white/95 placeholder:text-white/32 outline-none transition-colors focus:bg-white/[0.11] disabled:opacity-50"
            />
          </div>

          {agenda.authError && (
            <div className="rounded-xl bg-rose-500/18 px-3 py-1.5 text-[10.5px] leading-snug text-rose-100">
              {agenda.authError}
            </div>
          )}

          <div className="mt-1 flex items-center gap-2">
            {agenda.authInProgress ? (
              <>
                <div className="flex h-9 flex-1 items-center justify-center gap-2 rounded-xl bg-white/14 text-[12px] font-medium text-white">
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  <span>Waiting for browser…</span>
                </div>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={SPRING_PRESS}
                  onClick={onCancelSignIn}
                  className="h-9 cursor-pointer rounded-xl bg-white/[0.08] px-3.5 text-[11.5px] font-medium text-white/78 hover:bg-white/[0.14]"
                >
                  Cancel
                </motion.button>
              </>
            ) : (
              <motion.button
                type="submit"
                whileHover={{ scale: 1.015 }}
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                disabled={!clientId.trim() || !clientSecret.trim()}
                className="flex h-9 flex-1 cursor-pointer items-center justify-center gap-2 rounded-xl bg-white text-[12.5px] font-semibold text-[#0c0d12] shadow-md shadow-black/25 transition-opacity hover:opacity-92 disabled:cursor-default disabled:opacity-35"
              >
                <span>Sign in with Google</span>
                <ExternalLink className="h-3.5 w-3.5" />
              </motion.button>
            )}
          </div>
        </form>
      </div>
    );
  }

  /* ================= CONNECTED: SPACIOUS 560×345 WEEKLY 2-COLUMN LAYOUT ================= */
  const dayLabel = formatSelectedDayShort(selectedDate, agenda.todayDate);

  return (
    <div className="flex h-full w-full flex-col px-4.5 pb-3.5 pt-0.5">
      {/* Ultra-compact top week bar (~44px height max) */}
      <div
        className="flex h-[44px] shrink-0 items-center justify-between gap-2.5 pb-1"
        data-no-swipe="true"
      >
        {/* Left: Week nav + date range + conditional Today chip + tiny refresh/disconnect */}
        <div className="flex shrink-0 items-center gap-1">
          <motion.button
            type="button"
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.97 }}
            transition={SPRING_PRESS}
            onClick={() => shiftWeek(-1)}
            aria-label="Previous week"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full bg-white/[0.07] text-white/78 transition-colors hover:bg-white/[0.14] hover:text-white"
          >
            <ChevronLeft className="h-3.5 w-3.5" />
          </motion.button>

          <span className="tabular-nums min-w-[84px] text-center text-[12.5px] font-semibold tracking-[-0.015em] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
            {formatWeekRange(agenda.weekStart)}
          </span>

          <motion.button
            type="button"
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.97 }}
            transition={SPRING_PRESS}
            onClick={() => shiftWeek(1)}
            aria-label="Next week"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full bg-white/[0.07] text-white/78 transition-colors hover:bg-white/[0.14] hover:text-white"
          >
            <ChevronRight className="h-3.5 w-3.5" />
          </motion.button>

          <AnimatePresence>
            {!isViewingCurrentWeek && (
              <motion.button
                key="today-chip"
                type="button"
                initial={{ opacity: 0, scale: 0.92 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.92 }}
                transition={{ duration: 0.2, ease: SMOOTH_EASE }}
                whileTap={{ scale: 0.97 }}
                onClick={jumpToday}
                className="ml-0.5 cursor-pointer rounded-full bg-white/[0.14] px-2 py-0.5 text-[10px] font-semibold text-white/95 transition-colors hover:bg-white/[0.22]"
              >
                Today
              </motion.button>
            )}
          </AnimatePresence>

          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={SPRING_PRESS}
            onClick={onRefresh}
            title="Refresh Calendar"
            aria-label="Refresh Calendar"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/52 transition-colors hover:bg-white/[0.11] hover:text-white"
          >
            <RefreshCw className={`h-3 w-3 ${loading ? "animate-spin text-sky-200" : ""}`} />
          </motion.button>
        </div>

        {/* Right: Sleek 7-day interactive pill strip with crisp dots */}
        <div className="grid min-w-0 flex-1 grid-cols-7 gap-1">
          {weekDays.map((day) => {
            const isSelected = day.key === selectedDate;
            const isToday = day.key === agenda.todayDate;
            const ind = indicatorsByDate.get(day.key);

            return (
              <motion.button
                key={day.key}
                type="button"
                whileHover={{ scale: 1.025 }}
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                onClick={() => setSelectedDate(day.key)}
                className={`relative flex h-[38px] cursor-pointer flex-col items-center justify-center gap-[1px] rounded-[11px] transition-colors ${
                  isSelected
                    ? "text-white"
                    : isToday
                      ? "bg-white/[0.06] text-white/95 hover:bg-white/[0.11]"
                      : "text-white/62 hover:bg-white/[0.08] hover:text-white/92"
                }`}
              >
                {isSelected && (
                  <motion.span
                    layoutId="selectedDayPill"
                    transition={SPRING_PILL}
                    className="absolute inset-0 rounded-[11px] bg-white/[0.19] shadow-[inset_0_1px_0_rgba(255,255,255,0.28)]"
                  />
                )}
                <span
                  className={`relative text-[8.5px] font-semibold leading-none tracking-[0.02em] ${
                    isSelected
                      ? "text-white/92"
                      : isToday
                        ? "text-sky-200"
                        : "text-white/48"
                  }`}
                >
                  {day.weekday}
                </span>
                <span className="tabular-nums relative text-[12px] font-semibold leading-tight drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                  {day.dayNum}
                </span>
                <div className="relative flex h-[4px] items-center gap-[3px]">
                  {ind?.hasEvents && (
                    <span className="h-[3.5px] w-[3.5px] rounded-full bg-white/90" />
                  )}
                  {ind?.hasOpenTasks && (
                    <span className="h-[3.5px] w-[3.5px] rounded-full bg-emerald-300" />
                  )}
                </div>
              </motion.button>
            );
          })}
        </div>
      </div>

      {/* Subtle hairline separator */}
      <div className="mb-2 h-[1px] w-full shrink-0 bg-white/10" />

      {agenda.syncError && (
        <div className="mb-2 shrink-0 rounded-xl bg-rose-500/18 px-3 py-1 text-[11px] text-rose-100">
          {agenda.syncError}
        </div>
      )}

      {/* Spacious 2-Column Content Split (~80% height) */}
      <div className="flex min-h-0 flex-1 gap-4">
        {/* LEFT COLUMN (~52%): EVENTS */}
        <div className="flex min-h-0 w-[52%] flex-col">
          <div className="mb-1.5 flex shrink-0 items-center justify-between px-1">
            <span className="text-[11px] font-semibold tracking-[0.03em] text-white/78 uppercase drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
              Events <span className="tabular-nums font-medium text-white/46">· {dayEvents.length}</span>
            </span>
            <span className="text-[10.5px] font-medium text-white/48">
              {dayLabel}
            </span>
          </div>

          <div
            data-scrollable="true"
            className="island-scroll island-fade-mask flex min-h-0 flex-1 flex-col overflow-y-auto py-1.5 pr-1"
          >
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={`events-${selectedDate}`}
                initial={{ opacity: 0, y: 4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                transition={{ duration: 0.24, ease: SMOOTH_EASE }}
                className="flex flex-1 flex-col gap-1.5"
              >
                {dayEvents.length === 0 ? (
                  <div className="flex flex-1 flex-col items-center justify-center gap-0.5 py-6 text-center">
                    <span className="text-[12.5px] font-medium text-white/52">
                      No events scheduled
                    </span>
                    <span className="text-[11px] text-white/34">
                      {dayLabel} is wide open
                    </span>
                  </div>
                ) : (
                  dayEvents.map((evt) => (
                    <div
                      key={evt.id}
                      className="flex items-start gap-2.5 rounded-2xl bg-white/[0.07] px-3 py-2 transition-colors duration-200 hover:bg-white/[0.11]"
                    >
                      <span
                        className="mt-0.5 w-[3px] shrink-0 self-stretch rounded-full"
                        style={{ backgroundColor: evt.color || "rgba(255,255,255,0.75)" }}
                      />
                      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                        <div className="flex items-center justify-between gap-2">
                          {evt.isAllDay ? (
                            <span className="rounded-full bg-white/[0.12] px-2 py-[1px] text-[10px] font-semibold text-white/84">
                              All day
                            </span>
                          ) : (
                            <span className="tabular-nums text-[10.5px] font-medium text-white/58 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
                              {evt.startTime} – {evt.endTime}
                            </span>
                          )}
                          {evt.meetingUrl && (
                            <motion.button
                              type="button"
                              whileHover={{ scale: 1.025 }}
                              whileTap={{ scale: 0.97 }}
                              transition={SPRING_PRESS}
                              onClick={() => onOpenExternal(evt.meetingUrl!)}
                              className="flex shrink-0 cursor-pointer items-center gap-1 rounded-full bg-white/[0.15] px-2 py-0.5 text-[10px] font-semibold text-white transition-colors hover:bg-white/[0.24]"
                            >
                              <Video className="h-2.5 w-2.5" />
                              <span>{meetingChipLabel(evt.meetingUrl)}</span>
                            </motion.button>
                          )}
                        </div>
                        <span className="line-clamp-2 text-[12.5px] font-medium leading-snug text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.32)]">
                          {evt.title}
                        </span>
                      </div>
                    </div>
                  ))
                )}
              </motion.div>
            </AnimatePresence>
          </div>
        </div>

        {/* Hairline center divider */}
        <div className="my-1 w-[1px] shrink-0 bg-white/10" />

        {/* RIGHT COLUMN (~48%): TASKS */}
        <div className="relative flex min-h-0 w-[48%] flex-col">
          {intervalMenuOpen && (
            <div
              className="fixed inset-0 z-20"
              onClick={() => {
                setIntervalMenuOpen(false);
                setCustomMinDraft("");
              }}
            />
          )}

          <div className="mb-1.5 flex shrink-0 items-center justify-between px-1">
            <span className="text-[11px] font-semibold tracking-[0.03em] text-white/78 uppercase drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
              Tasks <span className="tabular-nums font-medium text-white/46">· {openTaskCount} open</span>
            </span>
            <motion.button
              type="button"
              whileHover={{ scale: 1.025 }}
              whileTap={{ scale: 0.96 }}
              transition={SPRING_PRESS}
              onClick={handleSignOut}
              title="Sign out to switch account or OAuth Client ID"
              aria-label="Sign out of Google Calendar"
              className="flex cursor-pointer items-center gap-1 rounded-full bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-white/58 transition-colors hover:bg-rose-500/20 hover:text-rose-200"
            >
              <LogOut className="h-2.5 w-2.5" />
              <span>Sign out</span>
            </motion.button>
          </div>

          {/* One clean "Remind me" pill toggle + inline interval picker when ON */}
          <div
            className="relative z-30 mb-1.5 flex shrink-0 items-center gap-1.5"
            data-no-swipe="true"
          >
            <motion.button
              type="button"
              whileTap={{ scale: 0.96 }}
              transition={SPRING_PRESS}
              onClick={() => {
                const next = !reminders.prefs.enabled;
                if (!next) setIntervalMenuOpen(false);
                reminders.setEnabled(next);
              }}
              aria-pressed={reminders.prefs.enabled}
              className={`inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-full border px-2.5 text-[10.5px] font-semibold transition-colors ${
                reminders.prefs.enabled
                  ? "border-amber-300/32 bg-amber-300/[0.18] text-amber-100 shadow-[0_0_10px_rgba(251,191,36,0.12)]"
                  : "border-white/[0.12] bg-white/[0.06] text-white/68 hover:bg-white/[0.12] hover:text-white/92"
              }`}
            >
              <Bell className={`h-2.5 w-2.5 ${reminders.prefs.enabled ? "text-amber-200" : "opacity-70"}`} />
              Remind me
            </motion.button>

            <AnimatePresence initial={false}>
              {reminders.prefs.enabled && (
                <motion.div
                  key="tasks-interval-picker"
                  initial={{ opacity: 0, x: -4, scale: 0.96 }}
                  animate={{ opacity: 1, x: 0, scale: 1 }}
                  exit={{ opacity: 0, x: -4, scale: 0.96 }}
                  transition={{ duration: 0.2, ease: SMOOTH_EASE }}
                  className="relative"
                >
                  <button
                    type="button"
                    onClick={() => {
                      setCustomMinDraft("");
                      setIntervalMenuOpen((v) => !v);
                    }}
                    className="tabular-nums inline-flex h-[24px] cursor-pointer items-center gap-0.5 rounded-full border border-white/[0.12] bg-white/[0.08] px-2.5 text-[10.5px] font-medium text-white/88 transition-colors hover:bg-white/[0.15] hover:text-white"
                  >
                    Every {formatIntervalShort(reminders.prefs.intervalMinutes)}
                    <ChevronDown className="h-2.5 w-2.5 opacity-70" />
                  </button>

                  <AnimatePresence>
                    {intervalMenuOpen && (
                      <motion.div
                        key="tasks-interval-popover"
                        initial={{ opacity: 0, y: -3, scale: 0.96 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, y: -3, scale: 0.96 }}
                        transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                        className="absolute left-0 top-[29px] z-40 w-[152px] rounded-xl bg-[#14161a]/95 p-1.5 shadow-[0_12px_28px_rgba(0,0,0,0.52)] ring-1 ring-white/14 backdrop-blur-xl"
                      >
                        <div className="grid grid-cols-3 gap-1">
                          {REMINDER_PRESETS.map((mins) => {
                            const selected = reminders.prefs.intervalMinutes === mins;
                            return (
                              <button
                                key={mins}
                                type="button"
                                onClick={() => {
                                  reminders.setIntervalMinutes(mins);
                                  setIntervalMenuOpen(false);
                                }}
                                className={`tabular-nums cursor-pointer rounded-lg py-1 text-[10px] font-semibold transition-colors ${
                                  selected
                                    ? "bg-white text-[#0c0d10]"
                                    : "bg-white/[0.06] text-white/80 hover:bg-white/[0.14] hover:text-white"
                                }`}
                              >
                                {formatIntervalShort(mins)}
                              </button>
                            );
                          })}
                        </div>
                        <div className="mt-1.5 flex items-center gap-1">
                          <input
                            type="number"
                            min={1}
                            max={1440}
                            value={customMinDraft}
                            onChange={(e) => setCustomMinDraft(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") {
                                e.preventDefault();
                                const parsed = Number.parseInt(customMinDraft, 10);
                                if (Number.isFinite(parsed) && parsed >= 1) {
                                  reminders.setIntervalMinutes(parsed);
                                  setCustomMinDraft("");
                                  setIntervalMenuOpen(false);
                                }
                              }
                            }}
                            placeholder="Min"
                            className="tabular-nums h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[10px] text-white placeholder:text-white/38 outline-none focus:bg-white/[0.14]"
                          />
                          <button
                            type="button"
                            onClick={() => {
                              const parsed = Number.parseInt(customMinDraft, 10);
                              if (Number.isFinite(parsed) && parsed >= 1) {
                                reminders.setIntervalMinutes(parsed);
                                setCustomMinDraft("");
                                setIntervalMenuOpen(false);
                              }
                            }}
                            className="h-[22px] shrink-0 cursor-pointer rounded-lg bg-white/[0.16] px-2 text-[9.5px] font-semibold text-white hover:bg-white/[0.24]"
                          >
                            Set
                          </button>
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </motion.div>
              )}
            </AnimatePresence>
          </div>

          {/* Pinned quick-add input always accessible without scrolling */}
          <form
            onSubmit={handleAddSubmit}
            data-no-swipe="true"
            className="mb-1.5 flex shrink-0 items-center gap-1.5 rounded-xl bg-white/[0.08] px-2.5 py-1.5 transition-colors focus-within:bg-white/[0.12]"
          >
            <Plus className="h-3.5 w-3.5 shrink-0 text-white/52" />
            <input
              type="text"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder={`Add task for ${dayLabel}...`}
              aria-label={`Add task for ${dayLabel}`}
              className="h-5 min-w-0 flex-1 bg-transparent text-[12px] text-white/95 placeholder:text-white/40 outline-none"
            />
            {draft.trim() && (
              <motion.button
                type="submit"
                initial={{ opacity: 0, scale: 0.92 }}
                animate={{ opacity: 1, scale: 1 }}
                whileTap={{ scale: 0.97 }}
                transition={SPRING_PRESS}
                className="cursor-pointer rounded-lg bg-white/[0.18] px-2 py-0.5 text-[10.5px] font-semibold text-white transition-colors hover:bg-white/[0.26]"
              >
                Add
              </motion.button>
            )}
          </form>

          {/* Readable scrollable task list (open sorted above completed) */}
          <div
            data-scrollable="true"
            className="island-scroll island-fade-mask flex min-h-0 flex-1 flex-col overflow-y-auto py-1.5 pr-1"
          >
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={`tasks-${selectedDate}`}
                initial={{ opacity: 0, y: 4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                transition={{ duration: 0.24, ease: SMOOTH_EASE }}
                className="flex flex-1 flex-col gap-1.5"
              >
                {sortedDayTasks.length === 0 ? (
                  <div className="flex flex-1 flex-col items-center justify-center gap-0.5 py-6 text-center">
                    <span className="text-[12.5px] font-medium text-white/52">
                      All clear
                    </span>
                    <span className="text-[11px] text-white/34">
                      Add a task above for {dayLabel}
                    </span>
                  </div>
                ) : (
                  sortedDayTasks.map((task) => (
                    <motion.div
                      key={task.id}
                      layout
                      transition={{ duration: 0.28, ease: SMOOTH_EASE }}
                      className="group flex items-start gap-2.5 rounded-2xl bg-white/[0.07] px-2.5 py-2 transition-colors duration-200 hover:bg-white/[0.11]"
                    >
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.9 }}
                        transition={SPRING_PRESS}
                        onClick={() => {
                          if (!task.completed) onTaskCompleted?.();
                          onToggleTask(task.id);
                        }}
                        aria-label={task.completed ? "Mark incomplete" : "Mark complete"}
                        className={`mt-0.5 flex h-[18px] w-[18px] shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors duration-200 ${
                          task.completed
                            ? "bg-emerald-400/90 text-[#071a12]"
                            : "bg-white/[0.12] ring-1 ring-white/24 hover:bg-white/[0.2]"
                        }`}
                      >
                        <AnimatePresence initial={false}>
                          {task.completed && (
                            <motion.span
                              key="chk"
                              initial={{ opacity: 0, scale: 0.6 }}
                              animate={{ opacity: 1, scale: 1 }}
                              exit={{ opacity: 0, scale: 0.6 }}
                              transition={{ duration: 0.18, ease: SMOOTH_EASE }}
                              className="flex items-center justify-center"
                            >
                              <Check className="h-2.5 w-2.5 stroke-[3.2]" />
                            </motion.span>
                          )}
                        </AnimatePresence>
                      </motion.button>

                      <span
                        onClick={() => {
                          if (!task.completed) onTaskCompleted?.();
                          onToggleTask(task.id);
                        }}
                        className={`line-clamp-2 flex-1 cursor-pointer text-[12.5px] font-medium leading-snug transition-colors duration-200 drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)] ${
                          task.completed
                            ? "text-white/40 line-through"
                            : "text-white/94"
                        }`}
                      >
                        {task.title}
                      </span>

                      {!task.completed && reminders.prefs.enabled && (() => {
                        const muted = reminders.isTaskMuted(task.id);
                        return (
                          <motion.button
                            type="button"
                            whileTap={{ scale: 0.9 }}
                            transition={SPRING_PRESS}
                            onClick={() => reminders.toggleTaskMute(task.id)}
                            title={muted ? "Unmute task reminder" : "Mute task reminder"}
                            aria-label={muted ? `Unmute reminder for ${task.title}` : `Mute reminder for ${task.title}`}
                            className={`mt-0.5 flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors ${
                              muted
                                ? "text-white/36 hover:bg-white/[0.10] hover:text-amber-200"
                                : "text-white/0 hover:bg-white/[0.10] hover:text-amber-200 group-hover:text-amber-200/72"
                            }`}
                          >
                            {muted ? (
                              <BellOff className="h-3 w-3" />
                            ) : (
                              <Bell className="h-3 w-3" />
                            )}
                          </motion.button>
                        );
                      })()}

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.9 }}
                        transition={SPRING_PRESS}
                        onClick={() => onDeleteTask(task.id)}
                        aria-label="Delete task"
                        className="mt-0.5 flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/0 transition-colors hover:bg-rose-500/20 hover:text-rose-200 group-hover:text-white/45"
                      >
                        <Trash2 className="h-3 w-3" />
                      </motion.button>
                    </motion.div>
                  ))
                )}
              </motion.div>
            </AnimatePresence>
          </div>
        </div>
      </div>
    </div>
  );
}
