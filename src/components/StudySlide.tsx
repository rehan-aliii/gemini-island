import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
} from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowUpRight,
  Check,
  ChevronDown,
  FileText,
  FolderOpen,
  Globe,
  Headphones,
  Pencil,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import {
  AiProviderIcon,
  aiSupportsPrefill,
  getAiDisplayName,
  getAiSendLabel,
} from "./AiProviderIcon";
import * as ipc from "../lib/ipc";
import { buildDemoStudyData } from "../lib/demoData";
import type { FocusModeController } from "../lib/useFocusMode";
import type {
  AppPreferences,
  StudyData,
  StudyDeadline,
  StudyQuickLink,
} from "../types";

interface StudySlideProps {
  focus: FocusModeController;
  preferences: AppPreferences;
  onSendToAi: (prompt?: string) => Promise<{ copiedToClipboard?: boolean; usedPrefill?: boolean } | void>;
  demoMode?: boolean;
}

const DEFAULT_SPOTIFY_URI = "spotify:genre:focus-page";
const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;
const SPRING_PRESS = {
  type: "spring" as const,
  stiffness: 300,
  damping: 28,
};

const isTauriEnv = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const EMPTY_STUDY_DATA: StudyData = {
  notesByClass: {},
  linksByClass: {},
  deadlines: [],
  spotifyTarget: DEFAULT_SPOTIFY_URI,
};

interface ClassOption {
  key: string;
  label: string;
  color: string;
  category: "general" | "class" | "extracurricular";
}

function makeClassKey(category: string, label: string): string {
  if (category === "general" || !label.trim()) return "general";
  return `${category}:${label.trim().toLowerCase()}`;
}

function normalizeSpotifyInput(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return DEFAULT_SPOTIFY_URI;
  if (trimmed.startsWith("spotify:")) return trimmed;
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase();
    if (host === "open.spotify.com" || host.endsWith(".spotify.com")) {
      const segments = parsed.pathname.split("/").filter(Boolean);
      if (segments[0]?.startsWith("intl-")) segments.shift();
      if (segments.length >= 2) {
        return `spotify:${segments[0]}:${segments[1]}`;
      }
    }
    return trimmed;
  } catch {
    return DEFAULT_SPOTIFY_URI;
  }
}

function pickLinkIcon(target: string) {
  const t = target.trim().toLowerCase();
  if (t.startsWith("http://") || t.startsWith("https://")) {
    return Globe;
  }
  if (
    t.endsWith(".pdf") ||
    t.endsWith(".doc") ||
    t.endsWith(".docx") ||
    t.endsWith(".txt") ||
    t.endsWith(".md") ||
    t.endsWith(".pptx")
  ) {
    return FileText;
  }
  return FolderOpen;
}

function localTodayDateStr(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function formatDeadlineCountdown(dueDate: string): {
  label: string;
  isUrgent: boolean;
  isPast: boolean;
} {
  const [y, m, d] = dueDate.split("-").map(Number);
  if (!y || !m || !d) {
    return { label: dueDate, isUrgent: false, isPast: false };
  }
  const now = new Date();
  const todayMidnight = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const targetMidnight = new Date(y, m - 1, d).getTime();
  const diffDays = Math.round((targetMidnight - todayMidnight) / 86_400_000);

  if (diffDays < 0) {
    return { label: `${Math.abs(diffDays)}d ago`, isUrgent: true, isPast: true };
  }
  if (diffDays === 0) {
    return { label: "Today", isUrgent: true, isPast: false };
  }
  if (diffDays === 1) {
    return { label: "Tomorrow", isUrgent: true, isPast: false };
  }
  return { label: `${diffDays}d`, isUrgent: diffDays <= 3, isPast: false };
}

function shortSpotifyLabel(uri: string): string {
  const t = uri.trim();
  if (!t || t === DEFAULT_SPOTIFY_URI) return "Focus genre";
  if (t.startsWith("spotify:playlist:")) return "Custom playlist";
  if (t.startsWith("spotify:album:")) return "Custom album";
  if (t.startsWith("spotify:genre:")) {
    const slug = t.replace("spotify:genre:", "").replace(/-page$/, "").replace(/-/g, " ");
    return slug ? slug.charAt(0).toUpperCase() + slug.slice(1) : "Focus genre";
  }
  return "Custom target";
}

export function StudySlide({
  focus,
  preferences,
  onSendToAi,
  demoMode = false,
}: StudySlideProps) {
  const aiName = getAiDisplayName(preferences);
  const aiSendLabel = getAiSendLabel(preferences);
  const [data, setData] = useState<StudyData>(EMPTY_STUDY_DATA);
  const [loaded, setLoaded] = useState(false);

  // Build auto-synced class selector options from Lock-In state
  const classOptions = useMemo<ClassOption[]>(() => {
    const list: ClassOption[] = [
      { key: "general", label: "General", color: "#FFFFFF", category: "general" },
    ];
    for (const cls of focus.classes) {
      if (cls.hidden) continue;
      list.push({
        key: makeClassKey("class", cls.title),
        label: cls.title,
        color: cls.color || "#38BDF8",
        category: "class",
      });
    }
    for (const ec of focus.extracurriculars) {
      list.push({
        key: makeClassKey("extracurricular", ec.title),
        label: ec.title,
        color: ec.color || "#A78BFA",
        category: "extracurricular",
      });
    }
    return list;
  }, [focus.classes, focus.extracurriculars]);

  const lockInKey = makeClassKey(focus.activeTag.category, focus.activeTag.label);
  const [selectedKey, setSelectedKey] = useState<string>(lockInKey);

  // Stay synced when Lock-In's active class changes
  useEffect(() => {
    setSelectedKey(lockInKey);
  }, [lockInKey]);

  const activeClass = useMemo<ClassOption>(() => {
    return (
      classOptions.find((c) => c.key === selectedKey) ??
      classOptions[0]
    );
  }, [classOptions, selectedKey]);

  // Scratchpad state scoped to active class
  const [noteDraft, setNoteDraft] = useState("");
  const [aiToast, setAiToast] = useState<string | null>(null);
  const toastTimerRef = useRef<number | undefined>(undefined);
  const saveTimerRef = useRef<number | undefined>(undefined);
  const dataRef = useRef<StudyData>(data);
  dataRef.current = data;
  const loadedRef = useRef(loaded);
  loadedRef.current = loaded;

  // Popover UI state
  const [classMenuOpen, setClassMenuOpen] = useState(false);
  const [linksEditorOpen, setLinksEditorOpen] = useState(false);
  const [editingLinkId, setEditingLinkId] = useState<string | null>(null);
  const [linkLabelDraft, setLinkLabelDraft] = useState("");
  const [linkTargetDraft, setLinkTargetDraft] = useState("");

  // Deadlines state
  const [deadlineFilterCurrent, setDeadlineFilterCurrent] = useState(false);
  const [deadlineFormOpen, setDeadlineFormOpen] = useState(false);
  const [deadlineTitleDraft, setDeadlineTitleDraft] = useState("");
  const [deadlineDateDraft, setDeadlineDateDraft] = useState(localTodayDateStr);
  const [deadlineTagDraft, setDeadlineTagDraft] = useState<string>("");

  // Spotify editor state
  const [spotifyEditing, setSpotifyEditing] = useState(false);
  const [spotifyDraft, setSpotifyDraft] = useState("");

  // Load persisted study_data.json once on mount (isolated demo data in Demo Mode)
  useEffect(() => {
    let alive = true;
    if (demoMode) {
      const demo = buildDemoStudyData();
      setData(demo);
      dataRef.current = demo;
      setSelectedKey("class:thermodynamics ii");
      setLoaded(true);
      return;
    }
    if (!isTauriEnv()) {
      setLoaded(true);
      return;
    }
    void ipc
      .loadStudyData()
      .then((res) => {
        if (!alive) return;
        const normalized: StudyData = {
          notesByClass: res.notesByClass ?? {},
          linksByClass: res.linksByClass ?? {},
          deadlines: Array.isArray(res.deadlines) ? res.deadlines : [],
          spotifyTarget: res.spotifyTarget?.trim() || DEFAULT_SPOTIFY_URI,
        };
        setData(normalized);
        dataRef.current = normalized;
        setLoaded(true);
      })
      .catch(() => {
        if (alive) setLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, [demoMode]);

  // Keep textarea synced with the active class's saved note
  useEffect(() => {
    setNoteDraft(data.notesByClass[activeClass.key] ?? "");
  }, [activeClass.key, loaded]); // eslint-disable-line react-hooks/exhaustive-deps

  const persistNow = useCallback((next: StudyData) => {
    dataRef.current = next;
    setData(next);
    if (isTauriEnv() && !demoMode) {
      void ipc.saveStudyData(next).catch(() => {});
    }
  }, [demoMode]);

  const demoModeRef = useRef(demoMode);
  demoModeRef.current = demoMode;

  const schedulePersist = useCallback((next: StudyData) => {
    dataRef.current = next;
    setData(next);
    window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = window.setTimeout(() => {
      saveTimerRef.current = undefined;
      if (isTauriEnv() && loadedRef.current && !demoModeRef.current) {
        void ipc.saveStudyData(dataRef.current).catch(() => {});
      }
    }, 400);
  }, []);

  // Flush any pending debounced note save on unmount so collapsing never loses edits
  useEffect(() => {
    return () => {
      window.clearTimeout(toastTimerRef.current);
      if (saveTimerRef.current !== undefined) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = undefined;
        if (isTauriEnv() && loadedRef.current && !demoModeRef.current) {
          void ipc.saveStudyData(dataRef.current).catch(() => {});
        }
      }
    };
  }, []);

  const handleNoteChange = (value: string) => {
    setNoteDraft(value);
    const next: StudyData = {
      ...dataRef.current,
      notesByClass: {
        ...dataRef.current.notesByClass,
        [activeClass.key]: value,
      },
    };
    schedulePersist(next);
  };

  const handleClearNote = () => {
    setNoteDraft("");
    const next: StudyData = {
      ...dataRef.current,
      notesByClass: {
        ...dataRef.current.notesByClass,
        [activeClass.key]: "",
      },
    };
    window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = undefined;
    persistNow(next);
  };

  const handleSendToAi = async () => {
    const trimmed = noteDraft.trim();
    const payload =
      trimmed.length === 0
        ? ""
        : activeClass.category !== "general"
          ? `[${activeClass.label}] ${trimmed}`
          : trimmed;

    const willPrefill = aiSupportsPrefill(preferences, payload.length);

    if (payload && (!willPrefill || preferences.aiProvider === "gemini" || preferences.aiProvider === "chatgpt" || preferences.aiProvider === "claude")) {
      // Clipboard fallback for non-Tauri dev previews; in Tauri the backend copies natively too.
      if (!isTauriEnv() && typeof navigator !== "undefined" && navigator.clipboard) {
        try {
          await navigator.clipboard.writeText(payload);
        } catch {
          // ignore
        }
      }
    }

    const res = await onSendToAi(payload || undefined);

    if (payload) {
      const copied = res?.copiedToClipboard ?? !willPrefill;
      const prefilled = res?.usedPrefill ?? willPrefill;
      if (copied && !prefilled) {
        setAiToast("Copied — press Ctrl+V");
      } else if (prefilled && copied) {
        setAiToast(`Sent to ${aiName} · copied`);
      } else if (prefilled) {
        setAiToast(`Opened in ${aiName}`);
      } else {
        setAiToast("Copied — press Ctrl+V");
      }
      window.clearTimeout(toastTimerRef.current);
      toastTimerRef.current = window.setTimeout(() => {
        setAiToast(null);
      }, 2800);
    }
  };

  // Per-class quick links
  const activeLinks = data.linksByClass[activeClass.key] ?? [];
  const visibleLinks = activeLinks.slice(0, 4);

  const handleOpenLink = (target: string) => {
    if (!target.trim()) return;
    if (isTauriEnv()) {
      void ipc.openExternalTarget(target).catch(() => {});
    } else if (/^https?:\/\//i.test(target)) {
      window.open(target, "_blank", "noopener,noreferrer");
    }
  };

  const handleSubmitLink = (e: FormEvent) => {
    e.preventDefault();
    const label = linkLabelDraft.trim();
    const target = linkTargetDraft.trim();
    if (!label || !target) return;

    const current = dataRef.current.linksByClass[activeClass.key] ?? [];
    let updated: StudyQuickLink[];
    if (editingLinkId) {
      updated = current.map((l) =>
        l.id === editingLinkId ? { ...l, label, target } : l,
      );
    } else {
      updated = [
        ...current,
        { id: `lnk-${Date.now()}`, label, target },
      ].slice(0, 4);
    }

    persistNow({
      ...dataRef.current,
      linksByClass: {
        ...dataRef.current.linksByClass,
        [activeClass.key]: updated,
      },
    });
    setEditingLinkId(null);
    setLinkLabelDraft("");
    setLinkTargetDraft("");
  };

  const handleDeleteLink = (id: string) => {
    const current = dataRef.current.linksByClass[activeClass.key] ?? [];
    persistNow({
      ...dataRef.current,
      linksByClass: {
        ...dataRef.current.linksByClass,
        [activeClass.key]: current.filter((l) => l.id !== id),
      },
    });
    if (editingLinkId === id) {
      setEditingLinkId(null);
      setLinkLabelDraft("");
      setLinkTargetDraft("");
    }
  };

  // Deadlines
  const sortedDeadlines = useMemo(() => {
    const list = [...data.deadlines].sort((a, b) =>
      a.dueDate.localeCompare(b.dueDate),
    );
    if (!deadlineFilterCurrent || activeClass.category === "general") {
      return list;
    }
    return list.filter(
      (d) =>
        !d.classTag ||
        d.classTag.toLowerCase() === activeClass.label.toLowerCase(),
    );
  }, [data.deadlines, deadlineFilterCurrent, activeClass]);

  const handleSubmitDeadline = (e: FormEvent) => {
    e.preventDefault();
    const title = deadlineTitleDraft.trim();
    const dueDate = deadlineDateDraft.trim();
    if (!title || !dueDate) return;

    const item: StudyDeadline = {
      id: `dl-${Date.now()}`,
      title,
      dueDate,
      classTag: deadlineTagDraft.trim() || null,
    };

    persistNow({
      ...dataRef.current,
      deadlines: [...dataRef.current.deadlines, item],
    });
    setDeadlineTitleDraft("");
    setDeadlineDateDraft(localTodayDateStr());
    setDeadlineTagDraft("");
    setDeadlineFormOpen(false);
  };

  const handleDeleteDeadline = (id: string) => {
    persistNow({
      ...dataRef.current,
      deadlines: dataRef.current.deadlines.filter((d) => d.id !== id),
    });
  };

  // Spotify launcher
  const handleLaunchSpotify = () => {
    const target = data.spotifyTarget || DEFAULT_SPOTIFY_URI;
    if (isTauriEnv()) {
      void ipc.openSpotifyStudy(target).catch(() => {});
    } else {
      window.open("https://open.spotify.com/genre/focus-page", "_blank", "noopener,noreferrer");
    }
  };

  const handleSaveSpotifyTarget = (e: FormEvent) => {
    e.preventDefault();
    const normalized = normalizeSpotifyInput(spotifyDraft);
    persistNow({
      ...dataRef.current,
      spotifyTarget: normalized,
    });
    setSpotifyEditing(false);
  };

  return (
    <div
      className="relative flex h-full w-full flex-col px-4 pb-3 pt-0.5 text-white drop-shadow-[0_1px_2px_rgba(0,0,0,0.28)]"
      data-no-swipe="true"
    >
      {/* Click-away layer for header popovers */}
      {(classMenuOpen || linksEditorOpen) && (
        <div
          onClick={() => {
            setClassMenuOpen(false);
            setLinksEditorOpen(false);
          }}
          className="absolute inset-0 z-20"
        />
      )}

      {/* ================= TOP ROW: CLASS SELECTOR & PER-CLASS QUICK LINKS ================= */}
      <div className="relative z-30 mb-2 flex h-[28px] shrink-0 items-center justify-between gap-2">
        {/* Left: Auto-synced clickable class pill */}
        <div className="relative shrink-0">
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            transition={SPRING_PRESS}
            onClick={() => {
              setLinksEditorOpen(false);
              setClassMenuOpen((v) => !v);
            }}
            className="flex h-[26px] max-w-[168px] cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.09] px-2.5 text-[11px] font-medium text-white/94 transition-colors hover:bg-white/[0.15]"
          >
            <span
              className="h-1.5 w-1.5 shrink-0 rounded-full"
              style={{ backgroundColor: activeClass.color }}
            />
            <span className="truncate">{activeClass.label}</span>
            <ChevronDown
              className={`h-3 w-3 shrink-0 text-white/55 transition-transform duration-200 ${
                classMenuOpen ? "rotate-180" : ""
              }`}
            />
          </motion.button>

          <AnimatePresence>
            {classMenuOpen && (
              <motion.div
                key="study-class-menu"
                initial={{ opacity: 0, y: -3, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: -3, scale: 0.98 }}
                transition={{ duration: 0.18, ease: SMOOTH_EASE }}
                className="island-scroll absolute left-0 top-[31px] z-40 max-h-[168px] w-[184px] overflow-y-auto rounded-2xl bg-[#14161a]/92 p-1 shadow-[0_12px_28px_rgba(0,0,0,0.45)] ring-1 ring-white/14 backdrop-blur-xl"
              >
                {classOptions.map((opt) => {
                  const selected = opt.key === activeClass.key;
                  return (
                    <button
                      key={opt.key}
                      type="button"
                      onClick={() => {
                        setSelectedKey(opt.key);
                        setClassMenuOpen(false);
                        setEditingLinkId(null);
                      }}
                      className={`flex w-full cursor-pointer items-center gap-2 rounded-xl px-2.5 py-1.5 text-left text-[11px] font-medium transition-colors ${
                        selected
                          ? "bg-white/[0.16] text-white"
                          : "text-white/78 hover:bg-white/[0.09] hover:text-white"
                      }`}
                    >
                      <span
                        className="h-1.5 w-1.5 shrink-0 rounded-full"
                        style={{ backgroundColor: opt.color }}
                      />
                      <span className="min-w-0 flex-1 truncate">{opt.label}</span>
                      {selected && <Check className="h-3 w-3 shrink-0 text-white/80" />}
                    </button>
                  );
                })}
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        {/* Right: Per-class quick link chips (up to 4) + subtle + editor */}
        <div className="relative flex min-w-0 items-center justify-end gap-1">
          {visibleLinks.map((lnk) => {
            const Icon = pickLinkIcon(lnk.target);
            return (
              <motion.button
                key={lnk.id}
                type="button"
                whileTap={{ scale: 0.96 }}
                transition={SPRING_PRESS}
                onClick={() => handleOpenLink(lnk.target)}
                title={lnk.target}
                className="flex h-[24px] max-w-[78px] cursor-pointer items-center gap-1 rounded-full bg-white/[0.07] px-2 text-[10px] font-medium text-white/84 transition-colors hover:bg-white/[0.15] hover:text-white"
              >
                <Icon className="h-2.5 w-2.5 shrink-0 text-white/62" />
                <span className="truncate">{lnk.label}</span>
              </motion.button>
            );
          })}

          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            transition={SPRING_PRESS}
            onClick={() => {
              setClassMenuOpen(false);
              setEditingLinkId(null);
              setLinkLabelDraft("");
              setLinkTargetDraft("");
              setLinksEditorOpen((v) => !v);
            }}
            title="Manage quick links for this class"
            aria-label="Manage quick links"
            className={`flex h-[24px] w-[24px] shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors ${
              linksEditorOpen
                ? "bg-white/[0.2] text-white"
                : "bg-white/[0.06] text-white/58 hover:bg-white/[0.14] hover:text-white"
            }`}
          >
            <Plus className="h-3 w-3" />
          </motion.button>

          <AnimatePresence>
            {linksEditorOpen && (
              <motion.div
                key="study-links-editor"
                initial={{ opacity: 0, y: -3, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: -3, scale: 0.98 }}
                transition={{ duration: 0.18, ease: SMOOTH_EASE }}
                className="absolute right-0 top-[31px] z-40 w-[238px] rounded-2xl bg-[#14161a]/94 p-2.5 shadow-[0_14px_34px_rgba(0,0,0,0.5)] ring-1 ring-white/14 backdrop-blur-xl"
              >
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="truncate text-[10.5px] font-semibold text-white/90">
                    Links · {activeClass.label}
                  </span>
                  <button
                    type="button"
                    onClick={() => setLinksEditorOpen(false)}
                    className="cursor-pointer rounded-full p-0.5 text-white/48 hover:bg-white/[0.1] hover:text-white"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>

                {activeLinks.length > 0 && (
                  <div className="mb-2 flex flex-col gap-1">
                    {activeLinks.map((lnk) => (
                      <div
                        key={lnk.id}
                        className="flex items-center justify-between gap-1.5 rounded-lg bg-white/[0.06] px-2 py-1"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[10px] font-medium text-white/90">
                            {lnk.label}
                          </div>
                          <div className="truncate text-[9px] text-white/42">
                            {lnk.target}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => {
                            setEditingLinkId(lnk.id);
                            setLinkLabelDraft(lnk.label);
                            setLinkTargetDraft(lnk.target);
                          }}
                          title="Edit link"
                          className="cursor-pointer rounded p-1 text-white/50 hover:bg-white/[0.12] hover:text-white"
                        >
                          <Pencil className="h-2.5 w-2.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDeleteLink(lnk.id)}
                          title="Remove link"
                          className="cursor-pointer rounded p-1 text-white/50 hover:bg-rose-500/20 hover:text-rose-200"
                        >
                          <Trash2 className="h-2.5 w-2.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                {activeLinks.length < 4 || editingLinkId ? (
                  <form onSubmit={handleSubmitLink} className="flex flex-col gap-1.5">
                    <input
                      type="text"
                      value={linkLabelDraft}
                      onChange={(e) => setLinkLabelDraft(e.target.value)}
                      placeholder="Label (e.g. Canvas, PDF)"
                      className="h-[24px] w-full rounded-lg bg-white/[0.08] px-2 text-[10px] text-white placeholder:text-white/38 outline-none focus:bg-white/[0.12]"
                    />
                    <input
                      type="text"
                      value={linkTargetDraft}
                      onChange={(e) => setLinkTargetDraft(e.target.value)}
                      placeholder="https://… or C:\path\file.pdf"
                      className="h-[24px] w-full rounded-lg bg-white/[0.08] px-2 text-[10px] text-white placeholder:text-white/38 outline-none focus:bg-white/[0.12]"
                    />
                    <div className="flex items-center justify-end gap-1 pt-0.5">
                      {editingLinkId && (
                        <button
                          type="button"
                          onClick={() => {
                            setEditingLinkId(null);
                            setLinkLabelDraft("");
                            setLinkTargetDraft("");
                          }}
                          className="cursor-pointer rounded-full px-2 py-0.5 text-[9.5px] text-white/58 hover:bg-white/[0.08]"
                        >
                          Cancel
                        </button>
                      )}
                      <button
                        type="submit"
                        disabled={!linkLabelDraft.trim() || !linkTargetDraft.trim()}
                        className="cursor-pointer rounded-full bg-white/[0.18] px-2.5 py-0.5 text-[9.5px] font-semibold text-white transition-colors hover:bg-white/[0.26] disabled:cursor-default disabled:opacity-40"
                      >
                        {editingLinkId ? "Save" : "Add link"}
                      </button>
                    </div>
                  </form>
                ) : (
                  <div className="text-center text-[9.5px] text-white/44">
                    Max 4 quick links per class
                  </div>
                )}
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>

      {/* ================= MAIN TWO-COLUMN GLASS LAYOUT ================= */}
      <div className="flex min-h-0 flex-1 gap-2.5">
        {/* LEFT COLUMN (~56%): "ASK LATER" SCRATCHPAD + SEND TO GEMINI */}
        <div className="flex w-[56%] min-w-0 flex-col rounded-2xl bg-white/[0.06] px-3 py-2.5">
          <textarea
            value={noteDraft}
            onChange={(e) => handleNoteChange(e.target.value)}
            placeholder="Jot stuck steps, formulas to check, or office-hour questions..."
            spellCheck={false}
            data-scrollable="true"
            className="island-scroll min-h-0 w-full flex-1 resize-none bg-transparent text-[11.5px] leading-[1.45] text-white/92 placeholder:text-white/36 outline-none"
          />

          <div className="mt-1.5 flex h-[24px] shrink-0 items-center justify-between gap-2">
            <div className="flex min-w-0 items-center">
              <AnimatePresence mode="wait" initial={false}>
                {aiToast ? (
                  <motion.span
                    key="copied-toast"
                    initial={{ opacity: 0, y: 3 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: -3 }}
                    transition={{ duration: 0.2, ease: SMOOTH_EASE }}
                    className="flex items-center gap-1 truncate text-[10px] font-medium text-emerald-200/90"
                  >
                    <Check className="h-2.5 w-2.5 shrink-0" />
                    {aiToast}
                  </motion.span>
                ) : noteDraft.length > 0 ? (
                  <motion.button
                    key="clear-btn"
                    type="button"
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.16 }}
                    onClick={handleClearNote}
                    className="cursor-pointer rounded-full px-1.5 py-0.5 text-[10px] font-medium text-white/46 transition-colors hover:bg-white/[0.09] hover:text-white/82"
                  >
                    Clear
                  </motion.button>
                ) : (
                  <span key="empty-spacer" />
                )}
              </AnimatePresence>
            </div>

            <motion.button
              type="button"
              whileHover={{ scale: 1.02 }}
              whileTap={{ scale: 0.97 }}
              transition={SPRING_PRESS}
              onClick={() => void handleSendToAi()}
              title={aiSendLabel}
              className="flex h-[24px] shrink-0 cursor-pointer items-center gap-1 rounded-full bg-white/[0.15] px-2.5 text-[10.5px] font-semibold text-white transition-colors hover:bg-white/[0.24]"
            >
              <AiProviderIcon
                provider={preferences.aiProvider}
                className="h-3 w-3 text-white/90"
              />
              <span className="max-w-[118px] truncate">{aiSendLabel}</span>
            </motion.button>
          </div>
        </div>

        {/* RIGHT COLUMN (~44%): DEADLINES (TOP ~68%) + SPOTIFY STUDY LAUNCHER (BOTTOM ~32%) */}
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2">
          {/* A. Deadlines (Intentionally Empty by Default) */}
          <div className="relative flex min-h-0 flex-[68] flex-col rounded-2xl bg-white/[0.06] px-2.5 py-2">
            <div className="mb-1 flex shrink-0 items-center justify-between gap-1">
              <span className="text-[10.5px] font-semibold tracking-[-0.01em] text-white/84">
                Deadlines
              </span>
              <div className="flex items-center gap-1">
                {data.deadlines.length > 0 && activeClass.category !== "general" && (
                  <button
                    type="button"
                    onClick={() => setDeadlineFilterCurrent((v) => !v)}
                    className="cursor-pointer rounded-full bg-white/[0.07] px-1.5 py-[1px] text-[8.5px] font-medium text-white/62 transition-colors hover:bg-white/[0.14] hover:text-white"
                  >
                    {deadlineFilterCurrent ? "Class" : "All"}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    setDeadlineTagDraft(
                      activeClass.category !== "general" ? activeClass.label : "",
                    );
                    setDeadlineFormOpen((v) => !v);
                  }}
                  title="Add deadline"
                  aria-label="Add deadline"
                  className="flex h-[18px] w-[18px] cursor-pointer items-center justify-center rounded-full bg-white/[0.06] text-white/56 transition-colors hover:bg-white/[0.15] hover:text-white"
                >
                  {deadlineFormOpen ? (
                    <X className="h-2.5 w-2.5" />
                  ) : (
                    <Plus className="h-2.5 w-2.5" />
                  )}
                </button>
              </div>
            </div>

            <AnimatePresence mode="wait" initial={false}>
              {deadlineFormOpen ? (
                <motion.form
                  key="deadline-form"
                  initial={{ opacity: 0, y: 3 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -3 }}
                  transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                  onSubmit={handleSubmitDeadline}
                  className="flex min-h-0 flex-1 flex-col justify-between gap-1 pt-0.5"
                >
                  <input
                    type="text"
                    autoFocus
                    value={deadlineTitleDraft}
                    onChange={(e) => setDeadlineTitleDraft(e.target.value)}
                    placeholder="Exam 1, Lab 2, HW 3…"
                    className="h-[22px] w-full rounded-lg bg-white/[0.09] px-2 text-[10px] text-white placeholder:text-white/38 outline-none focus:bg-white/[0.13]"
                  />
                  <div className="flex items-center gap-1">
                    <input
                      type="date"
                      value={deadlineDateDraft}
                      onChange={(e) => setDeadlineDateDraft(e.target.value)}
                      className="h-[22px] min-w-0 flex-1 rounded-lg bg-white/[0.09] px-1.5 text-[9.5px] text-white/90 outline-none [color-scheme:dark]"
                    />
                    <button
                      type="submit"
                      disabled={!deadlineTitleDraft.trim() || !deadlineDateDraft}
                      className="h-[22px] shrink-0 cursor-pointer rounded-lg bg-white/[0.18] px-2.5 text-[9.5px] font-semibold text-white transition-colors hover:bg-white/[0.26] disabled:opacity-40"
                    >
                      Add
                    </button>
                  </div>
                </motion.form>
              ) : sortedDeadlines.length === 0 ? (
                <motion.div
                  key="deadlines-empty"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.18 }}
                  className="flex flex-1 flex-col items-center justify-center text-center"
                >
                  <span className="text-[11px] font-medium text-white/50">
                    No deadlines yet
                  </span>
                  <span className="mt-0.5 text-[9.5px] text-white/32">
                    Ready for spring syllabi
                  </span>
                </motion.div>
              ) : (
                <motion.div
                  key="deadlines-list"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  data-scrollable="true"
                  className="island-scroll flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto pr-0.5"
                >
                  {sortedDeadlines.map((dl) => {
                    const cd = formatDeadlineCountdown(dl.dueDate);
                    return (
                      <div
                        key={dl.id}
                        className="group flex shrink-0 items-center justify-between gap-1.5 rounded-xl bg-white/[0.05] px-2 py-1 transition-colors hover:bg-white/[0.1]"
                      >
                        <div className="min-w-0 flex-1 truncate text-[10px] font-medium text-white/88">
                          <span>{dl.title}</span>
                          <span className="text-white/40"> · </span>
                          <span
                            className={`tabular-nums ${
                              cd.isPast
                                ? "text-rose-200/90"
                                : cd.isUrgent
                                  ? "text-amber-200/92"
                                  : "text-white/62"
                            }`}
                          >
                            {cd.label}
                          </span>
                        </div>
                        <button
                          type="button"
                          onClick={() => handleDeleteDeadline(dl.id)}
                          aria-label={`Delete ${dl.title}`}
                          className="hidden h-3.5 w-3.5 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/46 hover:bg-white/[0.12] hover:text-white group-hover:flex"
                        >
                          <X className="h-2.5 w-2.5" />
                        </button>
                      </div>
                    );
                  })}
                </motion.div>
              )}
            </AnimatePresence>
          </div>

          {/* B. Spotify Study Genre Launcher (Bottom ~32%) */}
          <div className="flex min-h-0 flex-[32]">
            <AnimatePresence mode="wait" initial={false}>
              {spotifyEditing ? (
                <motion.form
                  key="spotify-edit"
                  initial={{ opacity: 0, scale: 0.98 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.98 }}
                  transition={{ duration: 0.16, ease: SMOOTH_EASE }}
                  onSubmit={handleSaveSpotifyTarget}
                  className="flex h-full w-full items-center gap-1.5 rounded-2xl bg-white/[0.08] px-2.5"
                >
                  <input
                    type="text"
                    autoFocus
                    value={spotifyDraft}
                    onChange={(e) => setSpotifyDraft(e.target.value)}
                    placeholder="Spotify URL or spotify: URI"
                    className="h-[24px] min-w-0 flex-1 bg-transparent text-[10px] text-white placeholder:text-white/38 outline-none"
                  />
                  <button
                    type="submit"
                    title="Save Spotify target"
                    className="flex h-[20px] w-[20px] shrink-0 cursor-pointer items-center justify-center rounded-full bg-white/[0.18] text-white hover:bg-white/[0.28]"
                  >
                    <Check className="h-2.5 w-2.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setSpotifyEditing(false)}
                    title="Cancel"
                    className="flex h-[20px] w-[20px] shrink-0 cursor-pointer items-center justify-center rounded-full text-white/50 hover:bg-white/[0.1] hover:text-white"
                  >
                    <X className="h-2.5 w-2.5" />
                  </button>
                </motion.form>
              ) : (
                <motion.button
                  key="spotify-btn"
                  type="button"
                  whileHover={{ scale: 1.015 }}
                  whileTap={{ scale: 0.975 }}
                  transition={SPRING_PRESS}
                  onClick={handleLaunchSpotify}
                  title={`Open ${data.spotifyTarget} in Spotify`}
                  className="group flex h-full w-full cursor-pointer items-center justify-between gap-2 rounded-2xl bg-white/[0.06] px-3 text-left transition-colors hover:bg-white/[0.13]"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <Headphones className="h-3.5 w-3.5 shrink-0 text-white/86" />
                    <div className="min-w-0">
                      <div className="truncate text-[11px] font-semibold leading-tight text-white/94">
                        Study on Spotify
                      </div>
                      <div className="truncate text-[9px] leading-tight text-white/44">
                        {shortSpotifyLabel(data.spotifyTarget)}
                      </div>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-0.5">
                    <span
                      role="button"
                      tabIndex={0}
                      onClick={(e) => {
                        e.stopPropagation();
                        setSpotifyDraft(data.spotifyTarget);
                        setSpotifyEditing(true);
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          e.stopPropagation();
                          setSpotifyDraft(data.spotifyTarget);
                          setSpotifyEditing(true);
                        }
                      }}
                      title="Change Spotify genre or playlist"
                      aria-label="Edit Spotify target"
                      className="flex h-5 w-5 items-center justify-center rounded-full text-white/0 transition-colors hover:bg-white/[0.16] hover:text-white group-hover:text-white/56"
                    >
                      <Pencil className="h-2.5 w-2.5" />
                    </span>
                    <ArrowUpRight className="h-3.5 w-3.5 text-white/48 transition-transform duration-200 group-hover:translate-x-[1px] group-hover:-translate-y-[1px] group-hover:text-white/90" />
                  </div>
                </motion.button>
              )}
            </AnimatePresence>
          </div>
        </div>
      </div>
    </div>
  );
}
