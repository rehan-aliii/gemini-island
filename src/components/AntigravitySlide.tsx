import { useState } from "react";
import { motion } from "framer-motion";
import { Check, ExternalLink, FolderPlus, Play } from "lucide-react";
import { AiProviderIcon, getAiOpenLabel } from "./AiProviderIcon";
import { getWorkspaceToolIcon, getWorkspaceToolLabel } from "./WorkspaceToolMeta";
import { CompanionEyes, useOrbBounce } from "./CompanionFace";
import type {
  AntigravitySnapshot,
  AppPreferences,
  StepStatus,
  WorkspaceToolStatus,
} from "../types";

interface AntigravitySlideProps {
  snapshot: AntigravitySnapshot | null;
  toolStatus: WorkspaceToolStatus | null;
  preferences: AppPreferences;
  elapsedSecs: number;
  loading: boolean;
  bounceKey?: number;
  onSelectWorkspace: (path: string) => void;
  onPickFolder: () => void;
  onFocusAntigravity: () => void;
  onFocusOrLaunchTool: () => void;
  onLaunchAi: () => void;
  onOpenPreferences?: () => void;
}

function formatElapsed(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, "0")}`;
}

function badgeColors(badge: string): string {
  switch (badge) {
    case "RS":
      return "bg-orange-500/25 text-orange-200 border-orange-300/25";
    case "TSX":
    case "TS":
      return "bg-sky-500/25 text-sky-200 border-sky-300/25";
    case "JS":
    case "JSX":
      return "bg-amber-500/25 text-amber-200 border-amber-300/25";
    case "CSS":
      return "bg-cyan-500/25 text-cyan-200 border-cyan-300/25";
    case "PY":
      return "bg-emerald-500/25 text-emerald-200 border-emerald-300/25";
    default:
      return "bg-white/12 text-white/75 border-white/15";
  }
}

const STEP_LABELS: Array<{ key: keyof AntigravitySnapshot["pipeline"]; label: string }> = [
  { key: "read", label: "Read" },
  { key: "edit", label: "Edit" },
  { key: "run", label: "Run" },
  { key: "done", label: "Done" },
];

function StepIndicator({ status }: { status: StepStatus }) {
  if (status === "done") {
    return (
      <span className="flex h-[15px] w-[15px] shrink-0 items-center justify-center rounded-full bg-emerald-500 text-[#04140d] shadow-[0_0_8px_rgba(16,185,129,0.5)]">
        <Check className="h-[10px] w-[10px] stroke-[3.2]" />
      </span>
    );
  }
  if (status === "active") {
    return (
      <span className="relative flex h-[15px] w-[15px] shrink-0 items-center justify-center">
        <span className="h-[15px] w-[15px] animate-spin rounded-full border-[1.75px] border-white/20 border-t-white/95" />
      </span>
    );
  }
  return (
    <span className="flex h-[15px] w-[15px] shrink-0 items-center justify-center rounded-full border-[1.25px] border-white/26">
      <Check className="h-[8px] w-[8px] text-white/28" />
    </span>
  );
}

const WS_DOT_COLORS = [
  "bg-amber-400 shadow-[0_0_6px_rgba(251,191,36,0.85)]",
  "bg-sky-400 shadow-[0_0_6px_rgba(56,189,248,0.85)]",
  "bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.85)]",
  "bg-white/60",
];

export function AntigravitySlide({
  snapshot,
  toolStatus,
  preferences,
  elapsedSecs,
  loading,
  bounceKey,
  onSelectWorkspace,
  onPickFolder,
  onFocusAntigravity,
  onFocusOrLaunchTool,
  onLaunchAi,
  onOpenPreferences,
}: AntigravitySlideProps) {
  const [orbHovered, setOrbHovered] = useState(false);
  const orbControls = useOrbBounce(bounceKey, true);
  const aiOpenLabel = getAiOpenLabel(preferences);
  const isAntigravityMode = preferences.workspaceTool === "antigravity";

  // Dedicated zero-API view for Cursor, VS Code, Windsurf, Claude Code / Terminal, or Custom App.
  if (!isAntigravityMode) {
    const toolLabel = getWorkspaceToolLabel(preferences);
    const ToolIcon = getWorkspaceToolIcon(preferences.workspaceTool);
    const isRunning = Boolean(toolStatus?.isRunning);
    const isInstalled = Boolean(toolStatus?.isInstalled);
    const isUrl = Boolean(toolStatus?.isUrl);
    const projectName = toolStatus?.projectName?.trim() || null;
    const rawTitle = toolStatus?.windowTitle?.trim() || null;
    const claudeRunning = Boolean(toolStatus?.claudeCliRunning);
    const actionLabel = isUrl
      ? `Open ${toolLabel}`
      : isRunning
        ? `Focus ${toolLabel}`
        : `Launch ${toolLabel}`;

    return (
      <div className="flex h-full w-full items-center justify-between gap-4 px-6 pb-3.5 pt-1.5">
        {/* Left: Companion orb + tool name */}
        <div className="flex w-[144px] shrink-0 flex-col items-start gap-2.5">
          <motion.button
            type="button"
            onClick={onFocusOrLaunchTool}
            onMouseEnter={() => setOrbHovered(true)}
            onMouseLeave={() => setOrbHovered(false)}
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.97 }}
            animate={orbControls}
            transition={{ type: "spring", stiffness: 220, damping: 18, mass: 0.9 }}
            data-no-swipe="true"
            title={actionLabel}
            aria-label={actionLabel}
            style={{
              width: 58,
              height: 58,
              backgroundColor: "#050507",
              boxShadow: isRunning
                ? "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(52,211,153,0.34), 0 0 14px rgba(52,211,153,0.14), 0 8px 18px rgba(0,0,0,0.38)"
                : "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 6px 16px rgba(0,0,0,0.35)",
            }}
            className="flex cursor-pointer items-center justify-center rounded-full"
          >
            <CompanionEyes
              variant="monitor"
              hovered={orbHovered}
              focused={isRunning}
              boostWarm={false}
            />
          </motion.button>

          <div>
            <div className="flex items-center gap-1.5 text-[14.5px] font-semibold tracking-[-0.015em] text-white/95">
              <ToolIcon className="h-3.5 w-3.5 text-white/75" />
              <span className="truncate">{toolLabel}</span>
            </div>
            <div className="mt-1 flex items-center gap-1.5 text-[11px] font-medium text-white/58">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  isRunning
                    ? "bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.85)]"
                    : isUrl
                      ? "bg-sky-300/80"
                      : "bg-white/28"
                }`}
              />
              <span>
                {loading
                  ? "Checking…"
                  : isRunning
                    ? claudeRunning
                      ? "Claude Code active"
                      : "Running"
                    : isUrl
                      ? "Web tool ready"
                      : isInstalled
                        ? "Not running"
                        : "Not detected"}
              </span>
            </div>
          </div>
        </div>

        {/* Right: Active project / window title card + Focus / Launch CTA */}
        <div
          className="flex min-w-0 flex-1 flex-col justify-between gap-3 rounded-2xl bg-black/24 p-4 ring-1 ring-white/10"
          style={{
            boxShadow: "inset 0 1px 0 rgba(255,255,255,0.06)",
          }}
        >
          <div className="min-w-0">
            <div className="text-[10px] font-semibold uppercase tracking-[0.06em] text-white/44">
              {isUrl ? "Target URL" : "Active Workspace"}
            </div>
            <div className="mt-1 truncate text-[16px] font-semibold tracking-[-0.02em] text-white/94">
              {projectName || (isUrl ? toolLabel : isRunning ? toolLabel : "Ready to launch")}
            </div>
            <div className="mt-1 truncate font-mono text-[10.5px] text-white/48">
              {rawTitle ||
                toolStatus?.targetPath ||
                (preferences.workspaceTool === "custom"
                  ? "Configure a path or URL in Settings"
                  : `Standard Windows install lookup for ${toolLabel}`)}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2" data-no-swipe="true">
            <motion.button
              type="button"
              whileHover={{ scale: 1.02 }}
              whileTap={{ scale: 0.97 }}
              transition={{ type: "spring", stiffness: 280, damping: 26 }}
              onClick={onFocusOrLaunchTool}
              className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-4 py-1.5 text-[11.5px] font-semibold text-[#0c0d12] transition-opacity hover:opacity-92"
            >
              {isUrl ? (
                <ExternalLink className="h-3.5 w-3.5" />
              ) : (
                <Play className="h-3 w-3 fill-current" />
              )}
              <span>{actionLabel}</span>
            </motion.button>

            <motion.button
              type="button"
              whileHover={{ scale: 1.02 }}
              whileTap={{ scale: 0.97 }}
              transition={{ type: "spring", stiffness: 280, damping: 26 }}
              onClick={onLaunchAi}
              title={aiOpenLabel}
              className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.11] px-3 py-1.5 text-[11px] font-medium text-white/86 transition-colors hover:bg-white/[0.19] hover:text-white"
            >
              <AiProviderIcon
                provider={preferences.aiProvider}
                className="h-3.5 w-3.5"
              />
              <span>{aiOpenLabel}</span>
            </motion.button>

            {onOpenPreferences && (
              <button
                type="button"
                onClick={onOpenPreferences}
                className="ml-auto cursor-pointer rounded-full px-2.5 py-1 text-[10.5px] font-medium text-white/46 transition-colors hover:bg-white/[0.08] hover:text-white/84"
              >
                Change tool
              </button>
            )}
          </div>
        </div>
      </div>
    );
  }

  const isRunning = snapshot?.isRunning ?? false;
  const agInstalled =
    snapshot === null ||
    snapshot.antigravityInstalled === undefined ||
    snapshot.antigravityInstalled ||
    snapshot.antigravityWindowFound ||
    Boolean(snapshot.diff);
  const displayElapsed = isRunning ? elapsedSecs : 0;
  const workspaceName = snapshot?.workspaceName || "gemini-island";
  const workspaces = snapshot?.workspaces ?? [];
  const pipeline = snapshot?.pipeline ?? {
    read: "pending",
    edit: "pending",
    run: "pending",
    done: "pending",
  };
  const changedCount = snapshot?.changedFileCount ?? 0;
  const diff = snapshot?.diff ?? null;
  const activeCommand = snapshot?.activeCommand ?? null;

  if (!agInstalled && !loading) {
    return (
      <div className="flex h-full w-full flex-col items-center justify-center gap-3 px-8 text-center">
        <div
          style={{
            width: 52,
            height: 52,
            backgroundColor: "#050507",
            boxShadow:
              "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 8px 20px rgba(0,0,0,0.36)",
          }}
          className="flex items-center justify-center rounded-full"
        >
          <CompanionEyes variant="monitor" boostWarm={false} />
        </div>
        <div>
          <div className="text-[14px] font-semibold tracking-[-0.015em] text-white/94">
            Antigravity not detected
          </div>
          <p className="mt-1 max-w-[300px] text-[11.5px] leading-relaxed text-white/54">
            Install Antigravity to monitor live agent activity, pick any local Git folder, or hide this tab in Preferences.
          </p>
        </div>
        <div className="flex items-center gap-2" data-no-swipe="true">
          <button
            type="button"
            onClick={onPickFolder}
            className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.14] px-3.5 py-1.5 text-[11.5px] font-medium text-white hover:bg-white/[0.22]"
          >
            <FolderPlus className="h-3.5 w-3.5" />
            Pick folder
          </button>
          <button
            type="button"
            onClick={onLaunchAi}
            title={aiOpenLabel}
            className="flex cursor-pointer items-center gap-1.5 rounded-full bg-white/[0.08] px-3.5 py-1.5 text-[11.5px] font-medium text-white/80 hover:bg-white/[0.16] hover:text-white"
          >
            <AiProviderIcon provider={preferences.aiProvider} className="h-3.5 w-3.5" />
            {aiOpenLabel}
          </button>
          {onOpenPreferences && (
            <button
              type="button"
              onClick={onOpenPreferences}
              className="cursor-pointer rounded-full px-3 py-1.5 text-[11px] font-medium text-white/52 hover:bg-white/[0.08] hover:text-white/86"
            >
              Hide tab
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full w-full gap-3.5 px-4.5 pb-3.5 pt-1.5">
      {/* LEFT COLUMN (~148px): 52px pitch-black eye orb + workspace name + timer + 4-step pipeline */}
      <div className="flex w-[144px] shrink-0 flex-col justify-between py-0.5 pl-0.5">
        <div className="flex flex-col">
          <motion.button
            type="button"
            onClick={onFocusAntigravity}
            onMouseEnter={() => setOrbHovered(true)}
            onMouseLeave={() => setOrbHovered(false)}
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.97 }}
            animate={orbControls}
            transition={{ type: "spring", stiffness: 220, damping: 18, mass: 0.9 }}
            data-no-swipe="true"
            title="Focus Antigravity Window"
            aria-label="Focus Antigravity Window"
            style={{
              width: 52,
              height: 52,
              backgroundColor: "#050507",
              boxShadow: isRunning
                ? "inset 0 1px 0 rgba(255,255,255,0.16), 0 0 0 1px rgba(167,139,250,0.34), 0 0 14px rgba(96,165,250,0.16), 0 8px 18px rgba(0,0,0,0.38)"
                : "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 6px 16px rgba(0,0,0,0.35)",
            }}
            className="flex cursor-pointer items-center justify-center rounded-full"
          >
            <CompanionEyes
              variant="monitor"
              hovered={orbHovered}
              thinking={isRunning}
              lookX={isRunning ? 0.55 : 0}
              lookY={isRunning ? 0.06 : 0}
              boostWarm={false}
            />
          </motion.button>

          <div className="mt-2 truncate text-[13.5px] font-semibold leading-tight tracking-[-0.015em] text-white/96">
            {workspaceName}
          </div>
          <div className="tabular-nums mt-0.5 truncate text-[11px] font-medium text-white/58">
            {isRunning
              ? `Antigravity · ${formatElapsed(displayElapsed)}`
              : "Antigravity · Idle"}
          </div>
        </div>

        {/* 4-Step Live Pipeline Indicator: Read / Edit / Run / Done */}
        <div className="flex flex-col gap-1.5">
          {STEP_LABELS.map((step) => {
            const status = pipeline[step.key];
            return (
              <div key={step.key} className="flex items-center gap-2">
                <StepIndicator status={status} />
                <span
                  className={`text-[11.5px] font-medium leading-none tracking-[-0.01em] transition-colors ${
                    status === "active"
                      ? "text-white font-semibold"
                      : status === "done"
                        ? "text-white/90"
                        : "text-white/38"
                  }`}
                >
                  {step.label}
                </span>
              </div>
            );
          })}
        </div>
      </div>

      {/* RIGHT COLUMN: Top control strip + live diff card + command footer */}
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        {/* Top Control Strip */}
        <div className="flex items-center justify-between gap-2" data-no-swipe="true">
          <div className="flex min-w-0 items-center gap-1.5 overflow-hidden">
            {workspaces.slice(0, 2).map((ws, idx) => {
              const dotClass = WS_DOT_COLORS[idx % WS_DOT_COLORS.length];
              return (
                <motion.button
                  key={ws.path}
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  transition={{ type: "spring", stiffness: 280, damping: 26 }}
                  onClick={() => onSelectWorkspace(ws.path)}
                  title={ws.path}
                  className={`flex max-w-[136px] shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-semibold tracking-[-0.01em] transition-colors ${
                    ws.isActive
                      ? "bg-white/[0.16] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.22)]"
                      : "bg-white/[0.06] text-white/62 hover:bg-white/[0.12] hover:text-white/90"
                  }`}
                >
                  <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${dotClass}`} />
                  <span className="truncate">{ws.name}</span>
                </motion.button>
              );
            })}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {/* Compact changed-file count / live status pill */}
            <div className="tabular-nums flex items-center gap-1.5 rounded-full bg-white/[0.07] px-2.5 py-1 text-[10.5px] font-semibold text-white/82 ring-1 ring-white/10">
              <span
                className={`h-2.5 w-2.5 rounded-full border ${
                  isRunning
                    ? "border-amber-300/80 bg-amber-400/20"
                    : "border-white/32 bg-transparent"
                }`}
              />
              <span>
                {isRunning
                  ? formatElapsed(displayElapsed)
                  : `${changedCount} mod`}
              </span>
            </div>

            <motion.button
              type="button"
              whileTap={{ scale: 0.97 }}
              transition={{ type: "spring", stiffness: 280, damping: 26 }}
              onClick={onLaunchAi}
              title={aiOpenLabel}
              aria-label={aiOpenLabel}
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/62 transition-colors hover:bg-white/12 hover:text-white"
            >
              <AiProviderIcon provider={preferences.aiProvider} className="h-3.5 w-3.5" />
            </motion.button>

            <motion.button
              type="button"
              whileTap={{ scale: 0.97 }}
              transition={{ type: "spring", stiffness: 280, damping: 26 }}
              onClick={onPickFolder}
              title="Pick Workspace Folder"
              aria-label="Pick Workspace Folder"
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/62 transition-colors hover:bg-white/12 hover:text-white"
            >
              <FolderPlus className="h-3.5 w-3.5" />
            </motion.button>
          </div>
        </div>

        {/* Live File Diff Card + Command Footer */}
        <div
          className="flex min-h-0 flex-1 flex-col justify-between overflow-hidden rounded-2xl bg-black/25 ring-1 ring-white/10"
          style={{
            boxShadow: "inset 0 1px 0 rgba(255,255,255,0.06)",
          }}
        >
          {/* File header pill */}
          <div className="flex items-center justify-between px-2.5 pt-2">
            <div className="flex max-w-full items-center gap-1.5 rounded-lg bg-white/[0.08] px-2 py-0.5 ring-1 ring-white/8">
              <span
                className={`rounded px-1 py-[1px] text-[8.5px] font-bold tracking-wide border ${badgeColors(
                  diff?.languageBadge || "FILE",
                )}`}
              >
                {diff?.languageBadge || "FILE"}
              </span>
              <span className="truncate font-mono text-[10.5px] font-medium text-white/88">
                {diff?.fileName || "No recent file"}
              </span>
              <span
                className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                  diff && !diff.isPreview
                    ? "bg-amber-400"
                    : "bg-white/35"
                }`}
              />
            </div>

            {diff?.isGitDiff ? (
              <span className="text-[9px] font-medium uppercase tracking-wider text-emerald-300/75">
                git diff
              </span>
            ) : diff?.isPreview ? (
              <span className="text-[9px] font-medium uppercase tracking-wider text-white/36">
                preview
              </span>
            ) : null}
          </div>

          {/* Monospace diff lines */}
          <div className="my-1.5 flex min-h-0 flex-1 flex-col justify-center gap-[1px] overflow-hidden font-mono text-[10.5px] leading-[1.48]">
            {loading && !diff ? (
              <div className="px-3 text-[11px] text-white/45">
                Inspecting workspace…
              </div>
            ) : diff && diff.lines.length > 0 ? (
              diff.lines.slice(0, 5).map((line, i) => {
                const isDel = line.kind === "del";
                const isAdd = line.kind === "add";
                return (
                  <div
                    key={`${diff.fileName}-${line.lineNo}-${i}`}
                    className={`flex items-baseline gap-2 truncate px-2.5 py-[1px] ${
                      isDel
                        ? "border-l-2 border-rose-400 bg-rose-500/18 text-rose-200/75 line-through decoration-rose-300/55"
                        : isAdd
                          ? "border-l-2 border-emerald-400 bg-emerald-500/16 text-emerald-100"
                          : "border-l-2 border-transparent text-white/62"
                    }`}
                  >
                    <span
                      className={`tabular-nums w-5 shrink-0 text-right text-[9.5px] no-underline ${
                        isDel
                          ? "text-rose-300/90"
                          : isAdd
                            ? "text-emerald-300/90"
                            : "text-white/32"
                      }`}
                    >
                      {line.lineNo}
                    </span>
                    <span
                      className={`w-2.5 shrink-0 text-center text-[10px] ${
                        isDel
                          ? "text-rose-300"
                          : isAdd
                            ? "text-emerald-300"
                            : "text-white/24"
                      }`}
                    >
                      {isDel ? "-" : isAdd ? "+" : " "}
                    </span>
                    <span className="min-w-0 flex-1 truncate whitespace-pre">
                      {line.text || " "}
                    </span>
                  </div>
                );
              })
            ) : (
              <div className="px-3 text-[11px] text-white/42">
                Workspace is clean — waiting for edits.
              </div>
            )}
          </div>

          {/* Live Terminal Command Footer */}
          <div className="flex flex-col gap-0.5 border-t border-white/10 bg-black/18 px-3 py-1.5">
            <div className="flex items-center gap-1.5 truncate font-mono text-[10.5px]">
              <span className="shrink-0 text-white/45">$</span>
              <span
                className={`truncate ${
                  activeCommand ? "text-white/92 font-medium" : "text-white/45"
                }`}
              >
                {activeCommand || (isRunning ? "antigravity agent active" : "idle")}
              </span>
            </div>
            <div className="flex items-center gap-1.5 text-[9.5px] font-medium">
              {isRunning && activeCommand ? (
                <>
                  <span className="h-2.5 w-2.5 animate-spin rounded-full border border-white/25 border-t-amber-300" />
                  <span className="text-white/62">Running…</span>
                </>
              ) : isRunning ? (
                <>
                  <span className="h-2 w-2 rounded-full bg-amber-300/85" />
                  <span className="text-amber-100/80">Working…</span>
                </>
              ) : (
                <>
                  <Check className="h-2.5 w-2.5 text-emerald-400" />
                  <span className="text-white/50">Ready — waiting for next task</span>
                </>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
