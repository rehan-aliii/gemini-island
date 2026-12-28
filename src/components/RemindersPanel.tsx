import { useState, type FormEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowLeft,
  Bell,
  BellOff,
  Check,
  ChevronDown,
  Plus,
  Trash2,
} from "lucide-react";
import {
  formatIntervalShort,
  formatNextReminderRelative,
  type RemindersController,
} from "../lib/useReminders";
import type { ReminderTask } from "../types";

interface RemindersPanelProps {
  reminders: RemindersController;
  onClose: () => void;
  onTaskCompleted?: () => void;
}

const PRESET_INTERVALS = [15, 30, 60, 120, 180] as const;
const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;
const SPRING_BTN = { type: "spring" as const, stiffness: 280, damping: 26 };

export function RemindersPanel({
  reminders,
  onClose,
  onTaskCompleted,
}: RemindersPanelProps) {
  const [draftTitle, setDraftTitle] = useState("");
  const [armOnAdd, setArmOnAdd] = useState(true);
  const [defaultInterval, setDefaultInterval] = useState(60);
  const [openMenuTaskId, setOpenMenuTaskId] = useState<string | null>(null);
  const [customMinutesDraft, setCustomMinutesDraft] = useState("");

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    const clean = draftTitle.trim();
    if (!clean) return;
    reminders.addTask(clean, armOnAdd, defaultInterval);
    setDraftTitle("");
  };

  const handleCustomSubmit = (task: ReminderTask) => {
    const parsed = Number.parseInt(customMinutesDraft, 10);
    if (!Number.isFinite(parsed) || parsed < 1) return;
    reminders.setIntervalMinutes(task.id, Math.min(1440, parsed));
    setCustomMinutesDraft("");
    setOpenMenuTaskId(null);
  };

  // Show uncompleted first, then completed
  const sortedTasks = [...reminders.tasks].sort((a, b) => {
    if (a.completed !== b.completed) return a.completed ? 1 : -1;
    if (a.remindEnabled !== b.remindEnabled) return a.remindEnabled ? -1 : 1;
    return b.createdAt - a.createdAt;
  });

  return (
    <div
      className="relative flex h-full w-full flex-col px-5 pb-3 pt-0.5 text-white"
      data-no-swipe="true"
    >
      {/* Click-away layer for interval popovers */}
      {openMenuTaskId !== null && (
        <div
          className="absolute inset-0 z-20"
          onClick={() => {
            setOpenMenuTaskId(null);
            setCustomMinutesDraft("");
          }}
        />
      )}

      {/* Header row */}
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <motion.button
            type="button"
            whileTap={{ scale: 0.94 }}
            transition={SPRING_BTN}
            onClick={onClose}
            aria-label="Back to Home"
            title="Back to Home"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full bg-white/[0.08] text-white/75 transition-colors hover:bg-white/[0.16] hover:text-white"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
          </motion.button>
          <span className="text-[13.5px] font-semibold tracking-[-0.015em] text-white/95">
            Reminders
          </span>
          {reminders.armedCount > 0 && (
            <span className="tabular-nums inline-flex items-center gap-1 rounded-full border border-amber-300/20 bg-amber-300/[0.10] px-2 py-0.5 text-[10px] font-semibold text-amber-200">
              <Bell className="h-2.5 w-2.5" />
              {reminders.armedCount} active
            </span>
          )}
        </div>

        <span className="text-[10.5px] font-medium text-white/46">
          Toggle bell to nudge pill
        </span>
      </div>

      {/* Single-line add task bar */}
      <form onSubmit={handleSubmit} className="mb-2.5 flex items-center gap-1.5">
        <div className="flex min-w-0 flex-1 items-center gap-2 rounded-full border border-white/[0.12] bg-white/[0.06] px-3 py-1.5 focus-within:border-white/[0.24] focus-within:bg-white/[0.09]">
          <input
            type="text"
            value={draftTitle}
            onChange={(e) => setDraftTitle(e.target.value)}
            placeholder="Add a task… (Enter to save)"
            className="min-w-0 flex-1 bg-transparent text-[12px] text-white/95 placeholder:text-white/40 outline-none"
          />
          <button
            type="button"
            onClick={() => setArmOnAdd((v) => !v)}
            title={armOnAdd ? "Reminder bell ON for new task" : "Reminder bell OFF for new task"}
            className={`flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors ${
              armOnAdd
                ? "bg-amber-300/20 text-amber-200"
                : "text-white/40 hover:text-white/75"
            }`}
          >
            {armOnAdd ? <Bell className="h-3 w-3" /> : <BellOff className="h-3 w-3" />}
          </button>
          {armOnAdd && (
            <button
              type="button"
              onClick={() => {
                const idx = PRESET_INTERVALS.indexOf(
                  defaultInterval as (typeof PRESET_INTERVALS)[number],
                );
                const next = PRESET_INTERVALS[(idx + 1) % PRESET_INTERVALS.length];
                setDefaultInterval(next);
              }}
              title="Click to cycle default reminder interval"
              className="tabular-nums shrink-0 cursor-pointer rounded-full bg-white/[0.08] px-1.5 py-0.5 text-[10px] font-medium text-white/72 transition-colors hover:bg-white/[0.16] hover:text-white"
            >
              {formatIntervalShort(defaultInterval)}
            </button>
          )}
        </div>
        <motion.button
          type="submit"
          whileTap={{ scale: 0.94 }}
          transition={SPRING_BTN}
          disabled={!draftTitle.trim()}
          aria-label="Add reminder task"
          className="flex h-[32px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-full bg-white text-[#0c0d10] shadow-[0_4px_12px_rgba(0,0,0,0.22)] transition-opacity hover:bg-white/92 disabled:cursor-default disabled:opacity-35"
        >
          <Plus className="h-4 w-4 stroke-[2.3]" />
        </motion.button>
      </form>

      {/* Scrollable task list */}
      <div
        data-scrollable="true"
        className="island-scroll flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto pr-0.5"
      >
        {sortedTasks.length === 0 ? (
          <div
            style={{ border: "1px dashed rgba(255,255,255,0.14)" }}
            className="flex h-full flex-col items-center justify-center rounded-2xl bg-white/[0.02] px-4 text-center"
          >
            <Bell className="h-5 w-5 text-white/35" />
            <div className="mt-2 text-[12.5px] font-medium text-white/72">
              No reminders yet
            </div>
            <div className="mt-0.5 text-[10.5px] text-white/44">
              Add tasks above and arm the bell for periodic pill peeks
            </div>
          </div>
        ) : (
          sortedTasks.map((task) => {
            const isMenuOpen = openMenuTaskId === task.id;
            const isDue =
              !task.completed &&
              task.remindEnabled &&
              reminders.dueQueue.some((d) => d.id === task.id);

            return (
              <div
                key={task.id}
                className={`group relative flex items-center justify-between gap-2 rounded-xl border px-2.5 py-1.5 transition-colors ${
                  isDue
                    ? "border-amber-300/28 bg-amber-300/[0.08]"
                    : "border-white/[0.08] bg-white/[0.045] hover:bg-white/[0.08]"
                }`}
              >
                {/* Check button + title */}
                <button
                  type="button"
                  onClick={() => {
                    const willComplete = !task.completed;
                    reminders.toggleComplete(task.id);
                    if (willComplete) onTaskCompleted?.();
                  }}
                  className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
                >
                  <span
                    className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full border transition-colors ${
                      task.completed
                        ? "border-emerald-400 bg-emerald-400 text-[#04140d]"
                        : "border-white/30 bg-transparent text-transparent group-hover:border-white/55"
                    }`}
                  >
                    <Check className="h-2.5 w-2.5 stroke-[3.2]" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div
                      className={`truncate text-[12px] font-medium ${
                        task.completed
                          ? "text-white/38 line-through"
                          : "text-white/92"
                      }`}
                    >
                      {task.title}
                    </div>
                    {!task.completed && task.remindEnabled && (
                      <div className="tabular-nums text-[9.5px] text-white/46">
                        {isDue
                          ? "Due now"
                          : formatNextReminderRelative(
                              task.nextRemindAt,
                              reminders.nowSec,
                            )}
                      </div>
                    )}
                  </div>
                </button>

                {/* Right controls: Interval badge + Bell toggle + Delete */}
                <div className="relative flex shrink-0 items-center gap-1">
                  {!task.completed && (
                    <div className="relative">
                      <button
                        type="button"
                        onClick={() => {
                          setCustomMinutesDraft("");
                          setOpenMenuTaskId(isMenuOpen ? null : task.id);
                        }}
                        className={`tabular-nums inline-flex cursor-pointer items-center gap-0.5 rounded-full px-2 py-0.5 text-[10px] font-medium transition-colors ${
                          task.remindEnabled
                            ? "bg-white/[0.09] text-white/80 hover:bg-white/[0.16] hover:text-white"
                            : "bg-white/[0.04] text-white/42 hover:bg-white/[0.10] hover:text-white/75"
                        }`}
                      >
                        Every {formatIntervalShort(task.intervalMinutes)}
                        <ChevronDown className="h-2.5 w-2.5 opacity-70" />
                      </button>

                      <AnimatePresence>
                        {isMenuOpen && (
                          <motion.div
                            key={`rem-interval-${task.id}`}
                            initial={{ opacity: 0, y: -2, scale: 0.96 }}
                            animate={{ opacity: 1, y: 0, scale: 1 }}
                            exit={{ opacity: 0, y: -2, scale: 0.96 }}
                            transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                            className="absolute right-0 top-[24px] z-40 w-[144px] rounded-xl bg-[#14161a]/95 p-1.5 shadow-[0_12px_28px_rgba(0,0,0,0.52)] ring-1 ring-white/14 backdrop-blur-xl"
                          >
                            <div className="grid grid-cols-3 gap-1">
                              {PRESET_INTERVALS.map((mins) => {
                                const selected = task.intervalMinutes === mins;
                                return (
                                  <button
                                    key={mins}
                                    type="button"
                                    onClick={() => {
                                      reminders.setIntervalMinutes(task.id, mins);
                                      setOpenMenuTaskId(null);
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
                                value={customMinutesDraft}
                                onChange={(e) => setCustomMinutesDraft(e.target.value)}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    e.preventDefault();
                                    handleCustomSubmit(task);
                                  }
                                }}
                                placeholder="Min"
                                className="tabular-nums h-[22px] w-full rounded-lg bg-white/[0.08] px-2 text-[10px] text-white placeholder:text-white/38 outline-none focus:bg-white/[0.14]"
                              />
                              <button
                                type="button"
                                onClick={() => handleCustomSubmit(task)}
                                className="h-[22px] shrink-0 cursor-pointer rounded-lg bg-white/[0.16] px-2 text-[9.5px] font-semibold text-white hover:bg-white/[0.24]"
                              >
                                Set
                              </button>
                            </div>
                          </motion.div>
                        )}
                      </AnimatePresence>
                    </div>
                  )}

                  {!task.completed && (
                    <button
                      type="button"
                      onClick={() => reminders.toggleBell(task.id)}
                      title={
                        task.remindEnabled
                          ? "Disable periodic reminder"
                          : "Enable periodic reminder"
                      }
                      aria-label={
                        task.remindEnabled
                          ? `Disable reminder for ${task.title}`
                          : `Enable reminder for ${task.title}`
                      }
                      className={`flex h-6 w-6 cursor-pointer items-center justify-center rounded-full transition-colors ${
                        task.remindEnabled
                          ? "bg-amber-300/20 text-amber-200 hover:bg-amber-300/30"
                          : "text-white/38 hover:bg-white/[0.10] hover:text-white/80"
                      }`}
                    >
                      {task.remindEnabled ? (
                        <Bell className="h-3 w-3" />
                      ) : (
                        <BellOff className="h-3 w-3" />
                      )}
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={() => reminders.deleteTask(task.id)}
                    title="Delete task"
                    aria-label={`Delete ${task.title}`}
                    className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/34 transition-colors hover:bg-rose-500/20 hover:text-rose-200"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
