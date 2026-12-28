import { useEffect, useState } from "react";
import { AnimatePresence, motion, useAnimationControls } from "framer-motion";
import {
  Archive,
  ArrowLeft,
  Check,
  Clipboard,
  Crop,
  Download,
  ExternalLink,
  FolderOpen,
  Loader2,
  Mail,
  Package,
  RefreshCw,
  SlidersHorizontal,
  Smartphone,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { CompanionEyes } from "./CompanionFace";
import type {
  CalendarAgenda,
  PhoneTransferSession,
  TrayConvertBanner,
  TrayFileItem,
} from "../types";

export type TrayStage =
  | "empty"
  | "hover"
  | "gulping"
  | "processing"
  | "ready"
  | "uploading"
  | "sent"
  | "phone_qr"
  | "error";

export type TrayErrorKind =
  | "over_limit"
  | "not_connected"
  | "missing_scope"
  | "file_missing"
  | "upload_failed"
  | "no_files"
  | "read_error"
  | "phone_transfer"
  | "convert_failed"
  | "snip_failed";

export interface TrayErrorState {
  kind: TrayErrorKind;
  headline: string;
  detail?: string;
}

interface TraySlideProps {
  stage: TrayStage;
  dragFileCount: number;
  dragProximity?: number;
  stagedFiles: TrayFileItem[];
  keptFiles: TrayFileItem[];
  progressPercent: number;
  progressPopped: boolean;
  progressLabel: string;
  lastSentUrl: string | null;
  lastSentBrave: boolean;
  browserLabel?: string;
  lastSentNames: string[];
  error: TrayErrorState | null;
  agenda: CalendarAgenda;
  look: { x: number; y: number };
  phoneSession: PhoneTransferSession | null;
  phoneMode: "send" | "receive";
  phoneStatus: "ready" | "connected" | "completed" | "expired" | "closed" | "error";
  phoneStatusMessage: string;
  phoneRemainingSecs: number;
  phoneReceivedFilesCount: number;
  phoneReceivedText: { text: string; isUrl: boolean } | null;
  phoneLastReceivedKind: "files" | "text" | null;
  phoneReceivedPaths: string[];
  ffmpegAvailable: boolean;
  convertBanner: TrayConvertBanner | null;
  snipBanner: string | null;
  receiveBanner: string | null;
  onSnip: () => void;
  onConvertFiles: (files: TrayFileItem[], action: string, label: string) => void;
  onSaveToDesktop: (path: string) => void;
  onSaveFilesToDesktop: (paths: string[]) => void;
  onMailInBrave: (files?: TrayFileItem[]) => void;
  onSendToPhone: (files?: TrayFileItem[]) => void;
  onReceiveFromPhone: () => void;
  onSwitchPhoneMode: (mode: "send" | "receive") => void;
  onOpenReceivedInTray: () => void;
  onOpenReceivedLink: (url: string) => void;
  onTransferPickFile: () => void;
  onSendClipboardToPhone: () => void;
  onClosePhoneTransfer: () => void;
  onKeepStaged: () => void;
  onDismissStaged: () => void;
  onOpenDraftAgain: () => void;
  onDone: () => void;
  onReconnectGoogleForGmail: () => void;
  onCancelGoogleSignIn: () => void;
  onGoToCalendarConnect: () => void;
  onKeepOverLimit: () => void;
  onRetryLast: () => void;
  onOpenKeptFile: (path: string) => void;
  onRevealKeptFile: (path: string) => void;
  onRemoveKeptFile: (id: string) => void;
  onClearKeptFiles: () => void;
}

const SMOOTH_EASE = [0.22, 1, 0.36, 1] as const;
const SWALLOW_EASE = [0.32, 0, 0.24, 1] as const;
const SPRING_GULP = { type: "spring" as const, stiffness: 200, damping: 18 };
const SPRING_POP = { type: "spring" as const, stiffness: 240, damping: 20 };
const SPRING_BTN = { type: "spring" as const, stiffness: 280, damping: 26 };

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  return `${mb.toFixed(1)} MB`;
}

export function trayLabelForFiles(files: TrayFileItem[]): string {
  if (files.length === 0) return "file";
  if (files.length === 1) return files[0].name;
  return `${files.length} files`;
}

interface ConvertChip {
  action: string;
  label: string;
  progressLabel: string;
}

interface ConvertGroup {
  title: string;
  items: ConvertChip[];
}

const IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "webp", "bmp", "gif", "tiff", "tif", "ico"]);
const VIDEO_EXTS = new Set(["mp4", "mov", "mkv", "webm"]);
const AUDIO_EXTS = new Set(["wav", "flac", "m4a", "ogg", "aac", "mp3"]);

function fileExt(name: string): string {
  const dot = name.lastIndexOf(".");
  if (dot < 0 || dot === name.length - 1) return "";
  return name.slice(dot + 1).toLowerCase();
}

function getConvertGroups(files: TrayFileItem[], ffmpegAvailable: boolean): ConvertGroup[] {
  if (files.length === 0) return [];
  const exts = files.map((f) => fileExt(f.name));
  const groups: ConvertGroup[] = [];

  if (files.length === 1) {
    const ext = exts[0];
    if (IMAGE_EXTS.has(ext)) {
      const targets: ConvertChip[] = [
        { action: "img_to_jpg", label: "JPG", progressLabel: "Converting to JPG…" },
        { action: "img_to_png", label: "PNG", progressLabel: "Converting to PNG…" },
        { action: "img_to_webp", label: "WebP", progressLabel: "Converting to WebP…" },
        { action: "img_to_bmp", label: "BMP", progressLabel: "Converting to BMP…" },
        { action: "img_to_ico", label: "ICO", progressLabel: "Converting to ICO…" },
        { action: "img_to_pdf", label: "PDF", progressLabel: "Creating PDF…" },
      ].filter((t) => {
        if (ext === "jpeg" && t.action === "img_to_jpg") return false;
        if (ext === "jpg" && t.action === "img_to_jpg") return false;
        if (ext === "png" && t.action === "img_to_png") return false;
        if (ext === "webp" && t.action === "img_to_webp") return false;
        if (ext === "bmp" && t.action === "img_to_bmp") return false;
        if (ext === "ico" && t.action === "img_to_ico") return false;
        return true;
      });
      groups.push({ title: "Convert", items: targets });
      groups.push({
        title: "Compress",
        items: [
          { action: "compress_img_balanced", label: "Balanced 75%", progressLabel: "Compressing image…" },
          { action: "compress_img_compact", label: "Compact 55%", progressLabel: "Compressing image…" },
          { action: "compress_img_webmax", label: "Web Max 1920px", progressLabel: "Resizing & compressing…" },
        ],
      });
    } else if (ext === "pdf") {
      groups.push({
        title: "Optimize",
        items: [
          { action: "compress_pdf", label: "Compress PDF", progressLabel: "Compressing PDF…" },
        ],
      });
    } else if (ext === "csv") {
      groups.push({
        title: "Convert",
        items: [
          { action: "csv_to_json", label: "CSV → JSON", progressLabel: "Converting CSV to JSON…" },
        ],
      });
    } else if (ext === "json") {
      groups.push({
        title: "Data",
        items: [
          { action: "json_to_csv", label: "JSON → CSV", progressLabel: "Converting JSON to CSV…" },
          { action: "json_pretty", label: "Pretty", progressLabel: "Formatting JSON…" },
          { action: "json_minify", label: "Minify", progressLabel: "Minifying JSON…" },
        ],
      });
    } else if (ext === "md" || ext === "markdown") {
      groups.push({
        title: "Convert",
        items: [
          { action: "md_to_html", label: "MD → HTML", progressLabel: "Rendering HTML…" },
        ],
      });
    } else if (ext === "txt") {
      groups.push({
        title: "Convert",
        items: [
          { action: "txt_to_pdf", label: "TXT → PDF", progressLabel: "Creating PDF…" },
        ],
      });
    } else if (VIDEO_EXTS.has(ext) && ffmpegAvailable) {
      groups.push({
        title: "Video",
        items: [
          { action: "video_to_mp3", label: "→ MP3", progressLabel: "Extracting audio…" },
          { action: "video_to_gif", label: "→ GIF", progressLabel: "Creating GIF…" },
          { action: "compress_video", label: "Compress Video", progressLabel: "Compressing video…" },
        ],
      });
    } else if (AUDIO_EXTS.has(ext) && ffmpegAvailable) {
      groups.push({
        title: "Audio",
        items: [
          { action: "audio_to_mp3", label: "Audio → MP3", progressLabel: "Converting to MP3…" },
        ],
      });
    }
  } else {
    const allImages = exts.every((e) => IMAGE_EXTS.has(e));
    const allPdfs = exts.every((e) => e === "pdf");
    if (allImages) {
      groups.push({
        title: "Combine",
        items: [
          {
            action: "img_to_pdf",
            label: "Images → PDF",
            progressLabel: `Combining ${files.length} images…`,
          },
        ],
      });
    } else if (allPdfs) {
      groups.push({
        title: "Combine",
        items: [
          {
            action: "merge_pdfs",
            label: "Merge PDFs",
            progressLabel: `Merging ${files.length} PDFs…`,
          },
        ],
      });
    }
  }

  groups.push({
    title: "Archive",
    items: [
      {
        action: "zip",
        label: "Zip & Compress",
        progressLabel: files.length > 1 ? `Zipping ${files.length} files…` : "Zipping file…",
      },
    ],
  });

  return groups;
}

function formatSavingsPill(banner: TrayConvertBanner): string {
  const before = formatBytes(banner.inputBytes);
  const after = formatBytes(banner.outputBytes);
  const pct = Math.round(banner.savedPercent);
  if (pct > 0) {
    return `${banner.summary} · ${before} → ${after} (-${pct}%)`;
  }
  if (pct < 0) {
    return `${banner.summary} · ${before} → ${after}`;
  }
  return `${banner.summary} · ${after}`;
}

/** Crisp minimalist white document icon used in Stage 1 (hover) and Stage 2 (swallow). */
function FloatingDocumentIcon({ count }: { count: number }) {
  return (
    <div className="relative flex items-center justify-center">
      {count > 1 && (
        <span
          aria-hidden="true"
          className="absolute -right-[4px] -top-[3px] h-[30px] w-[24px] rounded-[5px] bg-white/45 shadow-sm"
          style={{ transform: "rotate(7deg)" }}
        />
      )}
      <svg
        width="26"
        height="32"
        viewBox="0 0 26 32"
        fill="none"
        aria-hidden="true"
        className="relative drop-shadow-[0_6px_14px_rgba(0,0,0,0.42)]"
      >
        <path
          d="M4 1.5H16.2L24.5 9.8V28C24.5 29.38 23.38 30.5 22 30.5H4C2.62 30.5 1.5 29.38 1.5 28V4C1.5 2.62 2.62 1.5 4 1.5Z"
          fill="#FFFFFF"
        />
        <path
          d="M16.2 1.5V7.8C16.2 8.9 17.1 9.8 18.2 9.8H24.5L16.2 1.5Z"
          fill="rgba(16, 18, 22, 0.16)"
        />
        <rect x="5.5" y="14" width="13.5" height="2" rx="1" fill="rgba(16,18,22,0.18)" />
        <rect x="5.5" y="19" width="15" height="2" rx="1" fill="rgba(16,18,22,0.14)" />
        <rect x="5.5" y="24" width="9.5" height="2" rx="1" fill="rgba(16,18,22,0.12)" />
      </svg>
      {count > 1 && (
        <span className="tabular-nums absolute -bottom-1.5 -right-2 flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-emerald-400 px-1 text-[9px] font-bold leading-none text-[#04140d] shadow-[0_2px_6px_rgba(0,0,0,0.35)]">
          {count}
        </span>
      )}
    </div>
  );
}

/**
 * 88px pitch-black circular orb with an organic liquid top silhouette that
 * gently stretches upward while a file hovers over it (Stage 1), and relaxes
 * into a smooth sphere during the gulp squish (Stage 2).
 */
const BLOB_RESTING_PATH =
  "M 56 14 C 81 14 100 33 100 58 C 100 83 81 102 56 102 C 31 102 12 83 12 58 C 12 33 31 14 56 14 Z";
const BLOB_STRETCHED_PATH =
  "M 56 1 C 69 1 73 15 84 22 C 95 29 100 43 100 58 C 100 83 81 102 56 102 C 31 102 12 83 12 58 C 12 43 17 29 28 22 C 39 15 43 1 56 1 Z";

function HoverGulpOrb({
  stage,
  dragFileCount,
  dragProximity = 0,
  look,
}: {
  stage: "hover" | "gulping";
  dragFileCount: number;
  dragProximity?: number;
  look: { x: number; y: number };
}) {
  const isHover = stage === "hover";
  const gulpControls = useAnimationControls();

  useEffect(() => {
    if (stage !== "gulping") {
      gulpControls.set({ scaleX: 1, scaleY: 1, y: 0 });
      return;
    }
    let cancelled = false;
    const run = async () => {
      // Smooth swallow squish as document enters, then soft spring settle.
      await gulpControls.start({
        scaleX: 1.13,
        scaleY: 0.85,
        y: 3.5,
        transition: { duration: 0.22, ease: SWALLOW_EASE },
      });
      if (cancelled) return;
      await gulpControls.start({
        scaleX: 1,
        scaleY: 1,
        y: 0,
        transition: SPRING_GULP,
      });
    };
    void run();
    return () => {
      cancelled = true;
    };
  }, [stage, gulpControls]);

  return (
    <div className="relative flex h-[138px] w-[140px] items-end justify-center pb-1">
      {/* Floating / swallowing document icon positioned cleanly above the stretched liquid crown */}
      <motion.div
        key={isHover ? "doc-hover" : "doc-gulp"}
        initial={isHover ? { y: -2, scale: 0.94, opacity: 0 } : { y: -2, scale: 1, opacity: 1 }}
        animate={
          isHover
            ? { y: [-2, -7, -2], scale: 1, opacity: 1 }
            : { y: 72, scale: 0.25, opacity: 0 }
        }
        transition={
          isHover
            ? {
                opacity: { duration: 0.24, ease: SMOOTH_EASE },
                scale: { duration: 0.24, ease: SMOOTH_EASE },
                y: {
                  duration: 2.0,
                  repeat: Infinity,
                  ease: "easeInOut",
                },
              }
            : {
                duration: 0.44,
                ease: SWALLOW_EASE,
              }
        }
        className="pointer-events-none absolute top-0 z-0"
      >
        <FloatingDocumentIcon count={Math.max(1, dragFileCount)} />
      </motion.div>

      {/* Organic pitch-black liquid eye orb (88px core diameter inside 112x112 SVG) */}
      <motion.div
        animate={gulpControls}
        style={{ transformOrigin: "50% 62%" }}
        className="relative z-10 flex h-[88px] w-[88px] items-center justify-center"
      >
        <svg
          width="112"
          height="112"
          viewBox="0 0 112 112"
          className="pointer-events-none absolute -top-[14px] left-1/2 -translate-x-1/2 overflow-visible"
          style={{
            filter: "drop-shadow(0 12px 26px rgba(0, 0, 0, 0.44))",
          }}
          aria-hidden="true"
        >
          <motion.path
            initial={false}
            animate={{ d: isHover ? BLOB_STRETCHED_PATH : BLOB_RESTING_PATH }}
            transition={
              isHover
                ? { duration: 0.36, ease: SMOOTH_EASE }
                : { duration: 0.24, ease: SWALLOW_EASE }
            }
            fill="#050507"
            stroke="rgba(255,255,255,0.16)"
            strokeWidth="1"
          />
          {/* Subtle top specular glass whisper */}
          <motion.path
            initial={false}
            animate={{
              opacity: isHover ? 0.14 : 0.08,
              y: isHover ? -8 : 0,
            }}
            transition={{ duration: 0.28, ease: SMOOTH_EASE }}
            d="M 40 24 Q 56 17 72 24"
            fill="none"
            stroke="rgba(255,255,255,0.9)"
            strokeWidth="1.2"
            strokeLinecap="round"
          />
        </svg>

        <div className="relative z-10">
          <CompanionEyes
            variant="tray"
            dragActive={isHover}
            dragProximity={isHover ? dragProximity : 0}
            expressionOverride={isHover ? undefined : "contented"}
            disableBlink
            lookX={isHover ? look.x * (0.55 + dragProximity * 0.4) : 0}
            lookY={isHover ? Math.max(-0.6, Math.min(0.45, look.y * 0.6 - 0.18)) : 0.06}
          />
        </div>
      </motion.div>
    </div>
  );
}

/**
 * Stage 3 (processing) & upload state: rolling mini black eye-orb riding along
 * the leading edge of a 380px emerald-mint progress bar, popping to 38px with
 * contented curved eyes (◡ ◡) and a blooming green checkmark badge at 100%.
 */
function RollingProgressView({
  label,
  percent,
  popped,
}: {
  label: string;
  percent: number;
  popped: boolean;
}) {
  const clamped = Math.max(0, Math.min(100, percent));
  const orbSize = popped ? 38 : 22;

  return (
    <div className="flex h-full w-full flex-col items-center justify-center px-8 pb-3">
      <div className="w-full max-w-[380px]">
        <div className="mb-3.5 flex items-baseline justify-between gap-3">
          <span className="min-w-0 truncate text-[12.5px] font-medium tracking-[-0.01em] text-white/70">
            {label}
          </span>
          <span className="tabular-nums shrink-0 text-[12.5px] font-semibold text-white/92">
            {Math.round(clamped)}%
          </span>
        </div>

        {/* Sleek horizontal track with rolling mini-orb riding the leading edge */}
        <div className="relative flex h-[40px] w-full items-center">
          <div className="relative h-[6px] w-full overflow-hidden rounded-full bg-white/[0.12]">
            <div
              className="h-full rounded-full"
              style={{
                width: `${clamped}%`,
                background:
                  "linear-gradient(90deg, rgba(52,211,153,0.68) 0%, rgba(110,231,183,0.96) 100%)",
                boxShadow: "0 0 12px rgba(52, 211, 153, 0.36)",
                transition: "width 60ms linear",
              }}
            />
          </div>

          {/* Gliding mini black eye-orb */}
          <div
            className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2"
            style={{
              left: `${clamped}%`,
              transition: "left 60ms linear",
            }}
          >
            <motion.div
              initial={false}
              animate={{
                width: orbSize,
                height: orbSize,
              }}
              transition={SPRING_POP}
              style={{
                backgroundColor: "#050507",
                boxShadow: popped
                  ? "inset 0 1px 0 rgba(255,255,255,0.22), 0 0 0 1px rgba(110,231,183,0.45), 0 0 18px rgba(52,211,153,0.28), 0 8px 18px rgba(0,0,0,0.42)"
                  : "inset 0 1px 0 rgba(255,255,255,0.20), 0 0 0 1px rgba(255,255,255,0.22), 0 4px 12px rgba(0,0,0,0.42)",
              }}
              className="relative flex items-center justify-center rounded-full"
            >
              <CompanionEyes
                variant={popped ? "miniPop" : "mini"}
                expressionOverride={popped ? "contented" : "idle"}
                disableBlink
                lookX={popped ? 0 : 0.55}
                lookY={0}
              />

              {/* Green checkmark badge blooming neatly at the top edge at 100% */}
              <AnimatePresence>
                {popped && (
                  <motion.span
                    key="tray-done-badge"
                    initial={{ scale: 0, opacity: 0, y: 4 }}
                    animate={{ scale: 1, opacity: 1, y: 0 }}
                    exit={{ scale: 0, opacity: 0 }}
                    transition={SPRING_POP}
                    className="absolute -right-[5px] -top-[6px] flex h-[17px] w-[17px] items-center justify-center rounded-full bg-emerald-400 text-[#04140d] shadow-[0_0_10px_rgba(52,211,153,0.65),0_2px_6px_rgba(0,0,0,0.35)]"
                  >
                    <Check className="h-[10px] w-[10px] stroke-[3.4]" />
                  </motion.span>
                )}
              </AnimatePresence>
            </motion.div>
          </div>
        </div>
      </div>
    </div>
  );
}

/** 76px pitch-black ready orb that smoothly wakes up from contented blink into lively blinking eyes. */
function ReadyOrb({
  look,
  expression,
  shake = false,
}: {
  look: { x: number; y: number };
  expression: "wake" | "happy" | "shake";
  shake?: boolean;
}) {
  const [waking, setWaking] = useState(expression === "wake");
  const orbControls = useAnimationControls();

  useEffect(() => {
    if (expression !== "wake") {
      setWaking(false);
      return;
    }
    setWaking(true);
    const id = window.setTimeout(() => setWaking(false), 260);
    return () => window.clearTimeout(id);
  }, [expression]);

  useEffect(() => {
    if (!shake) {
      orbControls.set({ x: 0 });
      return;
    }
    void orbControls.start({
      x: [0, -8, 8, -5.5, 5.5, -2.5, 0],
      transition: { duration: 0.62, ease: "easeInOut" },
    });
  }, [shake, orbControls]);

  const override =
    expression === "happy" ? "happy" : waking ? "contented" : undefined;

  return (
    <motion.div
      animate={orbControls}
      style={{
        width: 76,
        height: 76,
        backgroundColor: "#050507",
        boxShadow:
          expression === "happy"
            ? "inset 0 1px 0 rgba(255,255,255,0.18), 0 0 0 1px rgba(110,231,183,0.36), 0 0 18px rgba(52,211,153,0.18), 0 12px 26px rgba(0,0,0,0.40)"
            : "inset 0 1px 0 rgba(255,255,255,0.15), 0 0 0 1px rgba(255,255,255,0.16), 0 12px 26px rgba(0,0,0,0.38)",
      }}
      className="relative flex shrink-0 items-center justify-center rounded-full"
    >
      <CompanionEyes
        variant="ready"
        expressionOverride={override}
        disableBlink={Boolean(override)}
        lookX={expression === "happy" ? 0 : look.x * 0.72}
        lookY={expression === "happy" ? 0 : look.y * 0.55}
      />
    </motion.div>
  );
}

function formatCountdown(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, "0")}`;
}

export function TraySlide({
  stage,
  dragFileCount,
  dragProximity = 0,
  stagedFiles,
  keptFiles,
  progressPercent,
  progressPopped,
  progressLabel,
  lastSentUrl,
  lastSentBrave,
  browserLabel,
  lastSentNames,
  error,
  agenda,
  look,
  phoneSession,
  phoneMode,
  phoneStatus,
  phoneStatusMessage,
  phoneRemainingSecs,
  phoneReceivedFilesCount,
  phoneReceivedText,
  phoneLastReceivedKind,
  phoneReceivedPaths,
  ffmpegAvailable,
  convertBanner,
  snipBanner,
  receiveBanner,
  onSnip,
  onConvertFiles,
  onSaveToDesktop,
  onSaveFilesToDesktop,
  onMailInBrave,
  onSendToPhone,
  onReceiveFromPhone,
  onSwitchPhoneMode,
  onOpenReceivedInTray,
  onOpenReceivedLink,
  onTransferPickFile,
  onSendClipboardToPhone,
  onClosePhoneTransfer,
  onKeepStaged,
  onDismissStaged,
  onOpenDraftAgain,
  onDone,
  onReconnectGoogleForGmail,
  onCancelGoogleSignIn,
  onGoToCalendarConnect,
  onKeepOverLimit,
  onRetryLast,
  onOpenKeptFile,
  onRevealKeptFile,
  onRemoveKeptFile,
  onClearKeptFiles,
}: TraySlideProps) {
  const [toolsOpen, setToolsOpen] = useState(false);

  // Close inline convert drawer whenever we leave ready state or swap to empty.
  useEffect(() => {
    if (stage !== "ready") {
      setToolsOpen(false);
    }
  }, [stage]);

  const stagedLabel = trayLabelForFiles(stagedFiles);
  const totalBytes = stagedFiles.reduce((sum, f) => sum + f.sizeBytes, 0);
  const isPlural = stagedFiles.length > 1;
  const convertGroups = getConvertGroups(stagedFiles, ffmpegAvailable);
  const sentCount = lastSentNames.length;
  const sentLabel =
    sentCount === 1
      ? lastSentNames[0]
      : sentCount > 1
        ? `${sentCount} files`
        : stagedLabel;

  return (
    <div className="relative h-full w-full px-4 pb-3 pt-1">
      <AnimatePresence mode="wait" initial={false}>
        {/* ================= STAGE 1 & 2: DRAG HOVER + SWALLOW GULP ================= */}
        {(stage === "hover" || stage === "gulping") && (
          <motion.div
            key="tray-hover-gulp"
            initial={{ opacity: 0, scale: 0.985 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.22, ease: SMOOTH_EASE }}
            style={{
              border:
                stage === "hover"
                  ? "1px dashed rgba(255,255,255,0.22)"
                  : "1px dashed rgba(255,255,255,0.12)",
            }}
            className="flex h-full w-full flex-col items-center justify-center rounded-2xl bg-white/[0.025] transition-colors duration-300"
          >
            <HoverGulpOrb
              stage={stage}
              dragFileCount={dragFileCount}
              dragProximity={dragProximity}
              look={look}
            />

            <motion.div
              animate={{
                opacity: stage === "hover" ? 1 : 0.45,
                y: stage === "hover" ? 0 : 2,
              }}
              transition={{ duration: 0.24, ease: SMOOTH_EASE }}
              className="mt-1.5 text-[15px] font-semibold tracking-[-0.02em] text-white/95"
            >
              {stage === "hover" ? "Let go, I'll take it" : "Got it"}
            </motion.div>

            <motion.div
              animate={{
                opacity: stage === "hover" ? 1 : 0,
                y: stage === "hover" ? 0 : 4,
              }}
              transition={{ duration: 0.2, ease: SMOOTH_EASE }}
              className="mt-2 flex items-center gap-2"
            >
              <span className="inline-flex items-center gap-1 rounded-full border border-white/[0.10] bg-white/[0.06] px-2.5 py-0.5 text-[10.5px] font-medium text-white/64">
                <Mail className="h-2.5 w-2.5 text-white/60" />
                Mail
              </span>
              <span className="inline-flex items-center gap-1 rounded-full border border-white/[0.10] bg-white/[0.06] px-2.5 py-0.5 text-[10.5px] font-medium text-white/64">
                <Package className="h-2.5 w-2.5 text-white/60" />
                Keep
              </span>
            </motion.div>
          </motion.div>
        )}

        {/* ================= STAGE 3: ROLLING MINI-ORB PROGRESS (+ UPLOAD) ================= */}
        {(stage === "processing" || stage === "uploading") && (
          <motion.div
            key={stage === "processing" ? "tray-processing" : "tray-uploading"}
            initial={{ opacity: 0, scale: 0.98 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.985 }}
            transition={{ duration: 0.24, ease: SMOOTH_EASE }}
            className="h-full w-full"
          >
            <RollingProgressView
              label={progressLabel}
              percent={progressPercent}
              popped={progressPopped}
            />
          </motion.div>
        )}

        {/* ================= STAGE 4: READY & ACTION VIEW ================= */}
        {stage === "ready" && (
          <motion.div
            key={toolsOpen ? "tray-ready-convert" : "tray-ready"}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.24, ease: SMOOTH_EASE }}
            className="flex h-full w-full flex-col justify-center"
          >
            {toolsOpen ? (
              /* Spacious dedicated Convert / Compress subview */
              <div className="flex h-full w-full flex-col px-2 pb-1 pt-0.5">
                {/* Clean top header with Back button + loaded file metadata */}
                <div className="flex items-center justify-between gap-2.5 border-b border-white/[0.09] pb-2.5">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.03 }}
                      whileTap={{ scale: 0.96 }}
                      transition={SPRING_BTN}
                      onClick={() => setToolsOpen(false)}
                      data-no-swipe="true"
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-white/[0.14] bg-white/[0.08] px-2.5 py-1 text-[11px] font-semibold text-white/90 transition-colors hover:bg-white/[0.16] hover:text-white"
                    >
                      <ArrowLeft className="h-3 w-3" />
                      Back
                    </motion.button>
                    <div className="flex min-w-0 items-baseline gap-2">
                      <span
                        title={stagedFiles.map((f) => f.name).join(", ")}
                        className="truncate text-[13.5px] font-semibold tracking-[-0.015em] text-white/95"
                      >
                        {stagedLabel}
                      </span>
                      {totalBytes > 0 && (
                        <span className="tabular-nums shrink-0 text-[11px] font-medium text-white/46">
                          {formatBytes(totalBytes)}
                        </span>
                      )}
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={onDismissStaged}
                    data-no-swipe="true"
                    aria-label="Dismiss"
                    title="Dismiss"
                    className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/46 transition-colors hover:bg-white/[0.10] hover:text-white/88"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>

                {/* Grouped conversion / compression / archive options with generous breathing room */}
                <div className="island-scroll flex min-h-0 flex-1 flex-col justify-center gap-2 overflow-y-auto py-1.5 pr-1">
                  {convertGroups.map((group) => (
                    <div key={group.title} className="flex items-center gap-3">
                      <span className="w-[68px] shrink-0 text-[10px] font-semibold uppercase tracking-[0.06em] text-white/48">
                        {group.title}
                      </span>
                      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
                        {group.items.map((item) => (
                          <motion.button
                            key={item.action}
                            type="button"
                            whileHover={{ scale: 1.03, y: -0.5 }}
                            whileTap={{ scale: 0.96 }}
                            transition={SPRING_BTN}
                            onClick={() =>
                              onConvertFiles(stagedFiles, item.action, item.progressLabel)
                            }
                            data-no-swipe="true"
                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.16] bg-white/[0.09] px-3 py-1.5 text-[11.5px] font-medium text-white/94 shadow-[0_2px_8px_rgba(0,0,0,0.16)] transition-colors hover:border-white/[0.32] hover:bg-white/[0.20] hover:text-white"
                          >
                            {item.action === "zip" && (
                              <Archive className="h-3 w-3 opacity-80" />
                            )}
                            {item.label}
                          </motion.button>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Footer bar: quick Mail / Send to Phone / Desktop / Folder */}
                <div className="flex items-center justify-between gap-2 border-t border-white/[0.08] pt-2">
                  {convertBanner ? (
                    <span className="inline-flex min-w-0 items-center gap-1 text-[10.5px] font-medium text-emerald-200/92">
                      <Check className="h-3 w-3 shrink-0 stroke-[2.8]" />
                      <span className="truncate tabular-nums">
                        {formatSavingsPill(convertBanner)}
                      </span>
                    </span>
                  ) : (
                    <span className="text-[10.5px] font-medium text-white/44">
                      100% offline · Original file is never modified
                    </span>
                  )}

                  <div className="flex shrink-0 items-center gap-1.5">
                    {convertBanner && (
                      <>
                        <button
                          type="button"
                          onClick={() => onSaveToDesktop(convertBanner.outputPath)}
                          data-no-swipe="true"
                          className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.14] bg-white/[0.08] px-2.5 py-1 text-[10.5px] font-medium text-white/86 transition-colors hover:bg-white/[0.16] hover:text-white"
                        >
                          <Download className="h-2.5 w-2.5" />
                          {convertBanner.savedToDesktop ? "Saved ✓" : "Desktop"}
                        </button>
                        <button
                          type="button"
                          onClick={() => onRevealKeptFile(convertBanner.outputPath)}
                          data-no-swipe="true"
                          title="Show in Folder"
                          className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.06] px-2 py-1 text-[10.5px] font-medium text-white/78 transition-colors hover:bg-white/[0.14] hover:text-white"
                        >
                          <FolderOpen className="h-2.5 w-2.5" />
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      onClick={() => onSendToPhone(stagedFiles)}
                      data-no-swipe="true"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.16] bg-white/[0.09] px-2.5 py-1 text-[10.5px] font-medium text-white/88 transition-colors hover:bg-white/[0.18] hover:text-white"
                    >
                      <Smartphone className="h-2.5 w-2.5" />
                      Phone
                    </button>
                    <button
                      type="button"
                      onClick={() => onMailInBrave(stagedFiles)}
                      data-no-swipe="true"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white px-2.5 py-1 text-[10.5px] font-semibold text-[#0c0d10] transition-colors hover:bg-white/92"
                    >
                      <Mail className="h-2.5 w-2.5" />
                      Mail
                    </button>
                  </div>
                </div>
              </div>
            ) : (
              /* Calm primary Ready view with orb + Mail / Send to Phone / Keep + Convert / Snip */
              <div className="flex h-full w-full items-center justify-center gap-6 px-5 pb-1.5">
                <ReadyOrb
                  look={look}
                  expression={convertBanner || snipBanner || receiveBanner ? "happy" : "wake"}
                />

                <div className="flex min-w-0 max-w-[382px] flex-1 flex-col">
                  <div
                    title={stagedFiles.map((f) => f.name).join(", ")}
                    className="truncate text-[17px] font-semibold leading-tight tracking-[-0.025em] text-white/96"
                  >
                    {stagedLabel} {isPlural ? "are" : "is"} ready.
                  </div>

                  {convertBanner ? (
                    <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                      <span className="inline-flex max-w-full items-center gap-1 rounded-full border border-emerald-400/24 bg-emerald-400/[0.10] px-2 py-0.5 text-[10.5px] font-medium text-emerald-100/95">
                        <Check className="h-2.5 w-2.5 shrink-0 stroke-[3]" />
                        <span className="truncate tabular-nums">
                          {formatSavingsPill(convertBanner)}
                        </span>
                      </span>
                      <button
                        type="button"
                        onClick={() => onSaveToDesktop(convertBanner.outputPath)}
                        data-no-swipe="true"
                        className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.14] bg-white/[0.08] px-2 py-0.5 text-[10px] font-medium text-white/85 transition-colors hover:bg-white/[0.16] hover:text-white"
                      >
                        <Download className="h-2.5 w-2.5" />
                        {convertBanner.savedToDesktop ? "Saved ✓" : "Desktop"}
                      </button>
                      <button
                        type="button"
                        onClick={() => onRevealKeptFile(convertBanner.outputPath)}
                        data-no-swipe="true"
                        title="Show in Folder"
                        className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-white/75 transition-colors hover:bg-white/[0.14] hover:text-white"
                      >
                        <FolderOpen className="h-2.5 w-2.5" />
                        Folder
                      </button>
                    </div>
                  ) : snipBanner ? (
                    <div className="mt-1 flex items-center gap-1.5 text-[11.5px] font-medium text-emerald-200/88">
                      <Check className="h-3 w-3 shrink-0 stroke-[2.8]" />
                      <span className="truncate tabular-nums">{snipBanner}</span>
                    </div>
                  ) : receiveBanner ? (
                    <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                      <span className="inline-flex max-w-full items-center gap-1 rounded-full border border-emerald-400/24 bg-emerald-400/[0.10] px-2 py-0.5 text-[10.5px] font-medium text-emerald-100/95">
                        <Check className="h-2.5 w-2.5 shrink-0 stroke-[3]" />
                        <span className="truncate tabular-nums">{receiveBanner}</span>
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          onSaveFilesToDesktop(
                            phoneReceivedPaths.length > 0
                              ? phoneReceivedPaths
                              : stagedFiles.map((f) => f.path),
                          )
                        }
                        data-no-swipe="true"
                        className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.14] bg-white/[0.08] px-2 py-0.5 text-[10px] font-medium text-white/85 transition-colors hover:bg-white/[0.16] hover:text-white"
                      >
                        <Download className="h-2.5 w-2.5" />
                        Desktop
                      </button>
                      {stagedFiles[0] && (
                        <button
                          type="button"
                          onClick={() => onRevealKeptFile(stagedFiles[0].path)}
                          data-no-swipe="true"
                          title="Show in Folder"
                          className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-white/75 transition-colors hover:bg-white/[0.14] hover:text-white"
                        >
                          <FolderOpen className="h-2.5 w-2.5" />
                          Folder
                        </button>
                      )}
                    </div>
                  ) : (
                    <div className="mt-1 flex items-center gap-1.5 text-[12px] font-medium text-white/56">
                      <span>What do you want to do with {isPlural ? "them" : "it"}?</span>
                      {totalBytes > 0 && (
                        <span className="tabular-nums text-white/38">
                          · {formatBytes(totalBytes)}
                        </span>
                      )}
                    </div>
                  )}

                  <div className="mt-3.5 flex items-center gap-1.5">
                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.025, y: -1 }}
                      whileTap={{ scale: 0.97 }}
                      transition={SPRING_BTN}
                      onClick={() => onMailInBrave(stagedFiles)}
                      title={browserLabel ? `Mail in ${browserLabel}` : "Mail in Gmail"}
                      data-no-swipe="true"
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-white px-3.5 py-1.5 text-[12px] font-semibold tracking-[-0.015em] text-[#0c0d10] shadow-[0_6px_20px_rgba(0,0,0,0.28)] transition-colors hover:bg-white/92"
                    >
                      <Mail className="h-3.5 w-3.5 stroke-[2.2]" />
                      Mail
                    </motion.button>

                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.025, y: -1 }}
                      whileTap={{ scale: 0.97 }}
                      transition={SPRING_BTN}
                      onClick={() => onSendToPhone(stagedFiles)}
                      data-no-swipe="true"
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.18] bg-white/[0.11] px-3 py-1.5 text-[12px] font-semibold tracking-[-0.01em] text-white/95 shadow-[0_4px_14px_rgba(0,0,0,0.18)] transition-colors hover:bg-white/[0.18] hover:text-white"
                    >
                      <Smartphone className="h-3.5 w-3.5 stroke-[2.1]" />
                      Send to Phone
                    </motion.button>

                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.025, y: -1 }}
                      whileTap={{ scale: 0.97 }}
                      transition={SPRING_BTN}
                      onClick={onKeepStaged}
                      data-no-swipe="true"
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.06] px-2.5 py-1.5 text-[11.5px] font-medium tracking-[-0.01em] text-white/82 transition-colors hover:bg-white/[0.14] hover:text-white"
                    >
                      Keep
                    </motion.button>

                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.06 }}
                      whileTap={{ scale: 0.92 }}
                      transition={SPRING_BTN}
                      onClick={onDismissStaged}
                      data-no-swipe="true"
                      aria-label="Dismiss"
                      title="Dismiss"
                      className="flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/46 transition-colors hover:bg-white/[0.10] hover:text-white/88"
                    >
                      <X className="h-3.5 w-3.5" />
                    </motion.button>
                  </div>

                  {/* Secondary offline power tools row */}
                  <div className="mt-2.5 flex items-center gap-2">
                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.025 }}
                      whileTap={{ scale: 0.96 }}
                      transition={SPRING_BTN}
                      onClick={() => setToolsOpen(true)}
                      data-no-swipe="true"
                      className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.14] bg-white/[0.07] px-2.5 py-1 text-[11px] font-medium text-white/84 transition-colors hover:border-emerald-300/35 hover:bg-emerald-400/[0.14] hover:text-emerald-100"
                    >
                      <SlidersHorizontal className="h-3 w-3" />
                      Convert / Compress
                    </motion.button>
                    <motion.button
                      type="button"
                      whileHover={{ scale: 1.025 }}
                      whileTap={{ scale: 0.96 }}
                      transition={SPRING_BTN}
                      onClick={onSnip}
                      data-no-swipe="true"
                      title="Take a new screenshot snip"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.10] bg-white/[0.04] px-2.5 py-1 text-[11px] font-medium text-white/64 transition-colors hover:bg-white/[0.12] hover:text-white"
                    >
                      <Crop className="h-3 w-3" />
                      Snip
                    </motion.button>
                  </div>
                </div>
              </div>
            )}
          </motion.div>
        )}

        {/* ================= CONFIRMATION: READY IN BRAVE ================= */}
        {stage === "sent" && (
          <motion.div
            key="tray-sent"
            initial={{ opacity: 0, y: 5 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.28, ease: SMOOTH_EASE }}
            className="flex h-full w-full items-center justify-center gap-6 px-6 pb-2"
          >
            <ReadyOrb look={look} expression="happy" />

            <div className="flex min-w-0 max-w-[340px] flex-1 flex-col">
              <div className="text-[17.5px] font-semibold leading-tight tracking-[-0.025em] text-white/96">
                {browserLabel ? `Ready in ${browserLabel}` : lastSentBrave ? "Ready in Brave" : "Draft ready"}
              </div>

              <div className="mt-2 inline-flex max-w-full items-center gap-1.5 self-start rounded-full border border-emerald-400/22 bg-emerald-400/[0.08] px-2.5 py-1 text-[11.5px] font-medium text-white/86">
                <span className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-emerald-400 text-[#04140d]">
                  <Check className="h-2.5 w-2.5 stroke-[3.3]" />
                </span>
                <span className="truncate">{sentLabel} attached to blank draft</span>
              </div>

              <div className="mt-4 flex items-center gap-2">
                {lastSentUrl && (
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.025, y: -1 }}
                    whileTap={{ scale: 0.97 }}
                    transition={SPRING_BTN}
                    onClick={onOpenDraftAgain}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.16] bg-white/[0.09] px-3.5 py-1.5 text-[12px] font-medium text-white/90 transition-colors hover:bg-white/[0.16] hover:text-white"
                  >
                    <ExternalLink className="h-3 w-3" />
                    Open again
                  </motion.button>
                )}

                <motion.button
                  type="button"
                  whileHover={{ scale: 1.025, y: -1 }}
                  whileTap={{ scale: 0.97 }}
                  transition={SPRING_BTN}
                  onClick={onDone}
                  data-no-swipe="true"
                  className="inline-flex cursor-pointer items-center rounded-full bg-white px-4 py-1.5 text-[12px] font-semibold text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.24)] transition-colors hover:bg-white/92"
                >
                  Done
                </motion.button>
              </div>
            </div>
          </motion.div>
        )}

        {/* ================= ERROR: OVER 25 MB / AUTH SCOPE / READ ERROR ================= */}
        {stage === "error" && error && (
          <motion.div
            key={`tray-error-${error.kind}`}
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.25, ease: SMOOTH_EASE }}
            className="flex h-full w-full items-center justify-center gap-6 px-6 pb-2"
          >
            <ReadyOrb look={look} expression="shake" shake />

            <div className="flex min-w-0 max-w-[344px] flex-1 flex-col">
              <div className="text-[16.5px] font-semibold leading-tight tracking-[-0.02em] text-white/96">
                {error.headline}
              </div>
              {error.detail && (
                <div className="mt-1 text-[12px] font-medium text-white/58">
                  {error.detail}
                </div>
              )}

              <div className="mt-4 flex flex-wrap items-center gap-2">
                {error.kind === "missing_scope" && (
                  <>
                    {agenda.authInProgress ? (
                      <>
                        <span className="inline-flex items-center gap-1.5 rounded-full border border-white/[0.14] bg-white/[0.08] px-3.5 py-1.5 text-[12px] font-medium text-white/85">
                          <Loader2 className="h-3 w-3 animate-spin" />
                          Waiting in browser…
                        </span>
                        <button
                          type="button"
                          onClick={onCancelGoogleSignIn}
                          data-no-swipe="true"
                          className="cursor-pointer rounded-full px-2.5 py-1.5 text-[11.5px] font-medium text-white/60 transition-colors hover:bg-white/[0.08] hover:text-white"
                        >
                          Cancel
                        </button>
                      </>
                    ) : agenda.savedClientId && agenda.hasSavedClientSecret ? (
                      <motion.button
                        type="button"
                        whileHover={{ scale: 1.025, y: -1 }}
                        whileTap={{ scale: 0.97 }}
                        transition={SPRING_BTN}
                        onClick={onReconnectGoogleForGmail}
                        data-no-swipe="true"
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-4 py-1.5 text-[12px] font-semibold text-[#0c0d10] shadow-[0_6px_18px_rgba(0,0,0,0.28)] transition-colors hover:bg-white/92"
                      >
                        <RefreshCw className="h-3 w-3" />
                        Reconnect Google for Gmail
                      </motion.button>
                    ) : (
                      <motion.button
                        type="button"
                        whileHover={{ scale: 1.025, y: -1 }}
                        whileTap={{ scale: 0.97 }}
                        transition={SPRING_BTN}
                        onClick={onGoToCalendarConnect}
                        data-no-swipe="true"
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-4 py-1.5 text-[12px] font-semibold text-[#0c0d10] transition-colors hover:bg-white/92"
                      >
                        Reconnect Google for Gmail
                      </motion.button>
                    )}
                  </>
                )}

                {error.kind === "not_connected" && (
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.025, y: -1 }}
                    whileTap={{ scale: 0.97 }}
                    transition={SPRING_BTN}
                    onClick={onGoToCalendarConnect}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-4 py-1.5 text-[12px] font-semibold text-[#0c0d10] transition-colors hover:bg-white/92"
                  >
                    Connect Google
                  </motion.button>
                )}

                {error.kind === "over_limit" && stagedFiles.length > 0 && (
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.025, y: -1 }}
                    whileTap={{ scale: 0.97 }}
                    transition={SPRING_BTN}
                    onClick={onKeepOverLimit}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center rounded-full border border-white/[0.16] bg-white/[0.09] px-3.5 py-1.5 text-[12px] font-medium text-white/90 transition-colors hover:bg-white/[0.16]"
                  >
                    Keep locally
                  </motion.button>
                )}

                {error.kind === "upload_failed" && stagedFiles.length > 0 && (
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.025, y: -1 }}
                    whileTap={{ scale: 0.97 }}
                    transition={SPRING_BTN}
                    onClick={onRetryLast}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-3.5 py-1.5 text-[12px] font-semibold text-[#0c0d10] transition-colors hover:bg-white/92"
                  >
                    Try again
                  </motion.button>
                )}

                <button
                  type="button"
                  onClick={onDismissStaged}
                  data-no-swipe="true"
                  className="cursor-pointer rounded-full border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[12px] font-medium text-white/74 transition-colors hover:bg-white/[0.12] hover:text-white"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </motion.div>
        )}

        {/* ================= INSTANT PHONE TRANSFER (TWO-WAY LOCAL QR) ================= */}
        {stage === "phone_qr" && (
          <motion.div
            key={`tray-phone-${phoneMode}-${phoneSession?.sessionId ?? "picker"}`}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.24, ease: SMOOTH_EASE }}
            className="flex h-full w-full flex-col px-4 pb-1.5 pt-0.5"
          >
            {/* Clean two-way segmented toggle */}
            <div className="mb-2 flex items-center justify-between gap-2">
              <div
                className="inline-flex items-center rounded-full border border-white/[0.12] bg-black/28 p-0.5"
                data-no-swipe="true"
              >
                <button
                  type="button"
                  onClick={() => onSwitchPhoneMode("send")}
                  data-no-swipe="true"
                  className={`inline-flex cursor-pointer items-center gap-1 rounded-full px-3 py-1 text-[10.5px] font-semibold transition-colors ${
                    phoneMode === "send"
                      ? "bg-white text-[#0c0d10] shadow-sm"
                      : "text-white/62 hover:text-white/90"
                  }`}
                >
                  <Upload className="h-2.5 w-2.5" />
                  Send to Phone
                </button>
                <button
                  type="button"
                  onClick={() => onSwitchPhoneMode("receive")}
                  data-no-swipe="true"
                  className={`inline-flex cursor-pointer items-center gap-1 rounded-full px-3 py-1 text-[10.5px] font-semibold transition-colors ${
                    phoneMode === "receive"
                      ? "bg-white text-[#0c0d10] shadow-sm"
                      : "text-white/62 hover:text-white/90"
                  }`}
                >
                  <Download className="h-2.5 w-2.5" />
                  Receive from Phone
                </button>
              </div>

              <button
                type="button"
                onClick={onClosePhoneTransfer}
                data-no-swipe="true"
                aria-label="Close Phone Transfer"
                title="Close"
                className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/48 transition-colors hover:bg-white/[0.10] hover:text-white/90"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Body: Send picker (no active send session) vs QR card */}
            {phoneMode === "send" && !phoneSession ? (
              <div className="flex flex-1 flex-col items-center justify-center gap-2.5">
                <div className="text-[14px] font-semibold tracking-[-0.015em] text-white/92">
                  Choose what to send to your phone
                </div>
                <div className="flex items-center gap-2">
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onTransferPickFile}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-4 py-1.5 text-[11.5px] font-semibold text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.22)] hover:bg-white/92"
                  >
                    <Upload className="h-3 w-3" />
                    Pick File(s)
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onSendClipboardToPhone}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.16] bg-white/[0.09] px-4 py-1.5 text-[11.5px] font-semibold text-white/90 hover:bg-white/[0.16]"
                  >
                    <Clipboard className="h-3 w-3" />
                    Send Clipboard
                  </motion.button>
                </div>
              </div>
            ) : phoneSession ? (
              <div className="flex flex-1 items-center justify-center gap-5 px-1">
                {/* High-contrast solid white rounded QR pad or happy orb on send completion */}
                {phoneMode === "send" && phoneStatus === "completed" ? (
                  <ReadyOrb look={look} expression="happy" />
                ) : (
                  <div
                    className="relative shrink-0 overflow-hidden rounded-xl bg-white p-2 shadow-[0_10px_28px_rgba(0,0,0,0.34)] ring-1 ring-black/10"
                    data-no-swipe="true"
                  >
                    <img
                      src={`data:image/svg+xml;utf8,${encodeURIComponent(phoneSession.qrSvg)}`}
                      alt={
                        phoneMode === "receive"
                          ? "Scan to send files or text to PC"
                          : "Scan to transfer to phone"
                      }
                      draggable={false}
                      className={`block h-[118px] w-[118px] select-none transition-opacity duration-300 ${
                        phoneStatus === "expired" ? "opacity-25 grayscale" : "opacity-100"
                      }`}
                    />
                    {phoneStatus === "expired" && (
                      <div className="absolute inset-0 flex items-center justify-center bg-white/55">
                        <span className="rounded-full bg-[#0c0d10] px-2.5 py-1 text-[10px] font-semibold text-white shadow">
                          Expired
                        </span>
                      </div>
                    )}
                  </div>
                )}

                <div className="flex min-w-0 max-w-[300px] flex-1 flex-col">
                  <div className="flex items-center gap-1.5">
                    <span className="inline-flex items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.08] px-2 py-0.5 text-[9.5px] font-semibold uppercase tracking-[0.04em] text-white/70">
                      <Smartphone className="h-2.5 w-2.5" />
                      Local Wi-Fi
                    </span>
                    {phoneSession.demo && (
                      <span className="rounded-full bg-sky-400/20 px-1.5 py-0.5 text-[9.5px] font-semibold text-sky-200">
                        Demo
                      </span>
                    )}
                  </div>

                  {phoneMode === "receive" ? (
                    <>
                      <div className="mt-1.5 truncate text-[16px] font-semibold leading-tight tracking-[-0.02em] text-white/96">
                        {phoneStatus === "expired"
                          ? "Receive expired"
                          : phoneStatus === "completed" && phoneStatusMessage
                            ? phoneStatusMessage
                            : phoneReceivedFilesCount > 0
                              ? `Received ${phoneReceivedFilesCount} file${phoneReceivedFilesCount === 1 ? "" : "s"} ✓`
                              : phoneStatus === "connected"
                                ? "Receiving..."
                                : "Waiting for phone..."}
                      </div>

                      <div className="mt-1 flex items-center gap-1.5 text-[11px] font-medium text-white/58">
                        {phoneStatus === "connected" ? (
                          <>
                            <Loader2 className="h-3 w-3 shrink-0 animate-spin text-emerald-300" />
                            <span className="truncate text-emerald-200/90">
                              {phoneStatusMessage || "Receiving..."}
                            </span>
                          </>
                        ) : phoneStatus === "completed" ? (
                          <span className="inline-flex items-center gap-1 text-emerald-200/90">
                            <Check className="h-3 w-3 shrink-0 stroke-[2.8]" />
                            <span className="truncate">
                              {phoneLastReceivedKind === "text" && phoneReceivedText
                                ? phoneReceivedText.isUrl
                                  ? "Link copied to clipboard"
                                  : "Text copied to clipboard"
                                : "Scan or stay open to send more"}
                            </span>
                          </span>
                        ) : (
                          <span className="truncate">
                            {phoneStatus === "expired"
                              ? "Server shut down automatically"
                              : "Scan to send photos, files, or links"}
                          </span>
                        )}
                      </div>

                      {phoneReceivedText && phoneStatus !== "expired" && (
                        <div className="mt-1.5 truncate rounded-lg border border-white/[0.08] bg-black/22 px-2 py-1 font-mono text-[10px] text-white/64">
                          {phoneReceivedText.text}
                        </div>
                      )}

                      {phoneStatus !== "expired" && (
                        <div className="mt-2">
                          <div className="h-[3px] w-full overflow-hidden rounded-full bg-white/[0.12]">
                            <div
                              className="h-full rounded-full bg-emerald-300/85 transition-[width] duration-700 ease-linear"
                              style={{
                                width: `${Math.max(
                                  0,
                                  Math.min(
                                    100,
                                    (phoneRemainingSecs / Math.max(1, phoneSession.expiresInSecs)) * 100,
                                  ),
                                )}%`,
                              }}
                            />
                          </div>
                          <div className="mt-1 text-[10px] font-medium text-white/48 tabular-nums">
                            Same Wi-Fi required · Closes in {formatCountdown(phoneRemainingSecs)}
                          </div>
                        </div>
                      )}

                      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                        {phoneReceivedText?.isUrl && phoneStatus !== "expired" && (
                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.025, y: -1 }}
                            whileTap={{ scale: 0.97 }}
                            transition={SPRING_BTN}
                            onClick={() => onOpenReceivedLink(phoneReceivedText.text)}
                            data-no-swipe="true"
                            className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white px-3 py-1 text-[11px] font-semibold text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.24)] hover:bg-white/92"
                          >
                            <ExternalLink className="h-2.5 w-2.5" />
                            Open Link
                          </motion.button>
                        )}
                        {phoneReceivedFilesCount > 0 && phoneStatus !== "expired" && (
                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.025, y: -1 }}
                            whileTap={{ scale: 0.97 }}
                            transition={SPRING_BTN}
                            onClick={onOpenReceivedInTray}
                            data-no-swipe="true"
                            className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white px-3 py-1 text-[11px] font-semibold text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.24)] hover:bg-white/92"
                          >
                            <Check className="h-2.5 w-2.5 stroke-[2.8]" />
                            Open in Tray
                          </motion.button>
                        )}
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.025, y: -1 }}
                          whileTap={{ scale: 0.97 }}
                          transition={SPRING_BTN}
                          onClick={onClosePhoneTransfer}
                          data-no-swipe="true"
                          className="inline-flex cursor-pointer items-center rounded-full border border-white/[0.16] bg-white/[0.10] px-3.5 py-1 text-[11px] font-semibold text-white/92 transition-colors hover:bg-white/[0.18]"
                        >
                          Close
                        </motion.button>
                      </div>
                    </>
                  ) : (
                    <>
                      <div
                        title={phoneSession.title}
                        className="mt-1.5 truncate text-[16px] font-semibold leading-tight tracking-[-0.02em] text-white/96"
                      >
                        {phoneStatus === "completed"
                          ? "Sent to phone ✓"
                          : phoneStatus === "expired"
                            ? "Transfer expired"
                            : phoneSession.title}
                      </div>

                      {phoneStatus === "completed" ? (
                        <div className="mt-2 inline-flex max-w-full items-center gap-1.5 self-start rounded-full border border-emerald-400/22 bg-emerald-400/[0.09] px-2.5 py-1 text-[11.5px] font-medium text-white/88">
                          <span className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-emerald-400 text-[#04140d]">
                            <Check className="h-2.5 w-2.5 stroke-[3.3]" />
                          </span>
                          <span className="truncate">
                            {phoneStatusMessage || `${phoneSession.title} received`}
                          </span>
                        </div>
                      ) : (
                        <>
                          <div className="mt-1 flex items-center gap-1.5 text-[11px] font-medium text-white/58">
                            {phoneStatus === "connected" ? (
                              <>
                                <Loader2 className="h-3 w-3 shrink-0 animate-spin text-emerald-300" />
                                <span className="truncate text-emerald-200/90">
                                  {phoneStatusMessage || "Phone connected · sending…"}
                                </span>
                              </>
                            ) : (
                              <span className="truncate">
                                {phoneStatus === "expired"
                                  ? "Server shut down automatically"
                                  : phoneSession.subtitle}
                              </span>
                            )}
                          </div>

                          {phoneSession.previewText && phoneStatus !== "expired" && (
                            <div className="mt-1.5 truncate rounded-lg border border-white/[0.08] bg-black/22 px-2 py-1 font-mono text-[10px] text-white/58">
                              {phoneSession.previewText}
                            </div>
                          )}

                          {phoneStatus !== "expired" && (
                            <div className="mt-2">
                              <div className="h-[3px] w-full overflow-hidden rounded-full bg-white/[0.12]">
                                <div
                                  className="h-full rounded-full bg-emerald-300/85 transition-[width] duration-700 ease-linear"
                                  style={{
                                    width: `${Math.max(
                                      0,
                                      Math.min(
                                        100,
                                        (phoneRemainingSecs / Math.max(1, phoneSession.expiresInSecs)) * 100,
                                      ),
                                    )}%`,
                                  }}
                                />
                              </div>
                              <div className="mt-1 text-[10px] font-medium text-white/48 tabular-nums">
                                Same Wi-Fi required · Expires in {formatCountdown(phoneRemainingSecs)}
                              </div>
                            </div>
                          )}
                        </>
                      )}

                      <div className="mt-2.5 flex items-center gap-2">
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.025, y: -1 }}
                          whileTap={{ scale: 0.97 }}
                          transition={SPRING_BTN}
                          onClick={onClosePhoneTransfer}
                          data-no-swipe="true"
                          className={`inline-flex cursor-pointer items-center rounded-full px-4 py-1 text-[11.5px] font-semibold transition-colors ${
                            phoneStatus === "completed"
                              ? "bg-white text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.24)] hover:bg-white/92"
                              : "border border-white/[0.16] bg-white/[0.10] text-white/92 hover:bg-white/[0.18]"
                          }`}
                        >
                          {phoneStatus === "completed" ? "Done" : "Close"}
                        </motion.button>
                      </div>
                    </>
                  )}
                </div>
              </div>
            ) : null}
          </motion.div>
        )}

        {/* ================= EMPTY / KEPT FILES SHELF ================= */}
        {stage === "empty" && (
          <motion.div
            key="tray-empty"
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.24, ease: SMOOTH_EASE }}
            className="flex h-full w-full flex-col"
          >
            {keptFiles.length === 0 ? (
              <div
                style={{ border: "1px dashed rgba(255,255,255,0.16)" }}
                className="flex h-full w-full flex-col items-center justify-center rounded-2xl bg-white/[0.02]"
              >
                <div
                  style={{
                    width: 52,
                    height: 52,
                    backgroundColor: "#050507",
                    boxShadow:
                      "inset 0 1px 0 rgba(255,255,255,0.14), 0 0 0 1px rgba(255,255,255,0.14), 0 10px 22px rgba(0,0,0,0.34)",
                  }}
                  className="flex items-center justify-center rounded-full"
                >
                  <CompanionEyes
                    variant="monitor"
                    lookX={look.x * 0.6}
                    lookY={look.y * 0.5}
                  />
                </div>
                <div className="mt-2.5 text-[14px] font-semibold tracking-[-0.015em] text-white/90">
                  Drop a file here
                </div>
                <div className="mt-0.5 text-[11px] font-medium text-white/50">
                  Mail, keep, or beam straight to your phone over Wi-Fi
                </div>

                <div className="mt-3 flex flex-wrap items-center justify-center gap-1.5">
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03, y: -0.5 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onSnip}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-white px-3 py-1.5 text-[11px] font-semibold text-[#0c0d10] shadow-[0_4px_14px_rgba(0,0,0,0.22)] transition-colors hover:bg-white/92"
                  >
                    <Crop className="h-3 w-3 stroke-[2.2]" />
                    Snip
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03, y: -0.5 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onTransferPickFile}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.16] bg-white/[0.09] px-3 py-1.5 text-[11px] font-semibold text-white/90 transition-colors hover:bg-white/[0.16] hover:text-white"
                  >
                    <Upload className="h-3 w-3" />
                    Send to Phone
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03, y: -0.5 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onReceiveFromPhone}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.16] bg-white/[0.09] px-3 py-1.5 text-[11px] font-semibold text-white/90 transition-colors hover:bg-white/[0.16] hover:text-white"
                  >
                    <Download className="h-3 w-3" />
                    Receive
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.03, y: -0.5 }}
                    whileTap={{ scale: 0.96 }}
                    transition={SPRING_BTN}
                    onClick={onSendClipboardToPhone}
                    data-no-swipe="true"
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/[0.14] bg-white/[0.07] px-3 py-1.5 text-[11px] font-medium text-white/82 transition-colors hover:bg-white/[0.14] hover:text-white"
                  >
                    <Clipboard className="h-3 w-3" />
                    Clipboard
                  </motion.button>
                </div>
              </div>
            ) : (
              <div className="flex h-full w-full flex-col px-1 pt-0.5">
                <div className="mb-2 flex items-center justify-between px-1">
                  <div className="flex items-center gap-2">
                    <span className="text-[12.5px] font-semibold tracking-[-0.015em] text-white/90">
                      Kept files
                    </span>
                    <span className="tabular-nums rounded-full bg-white/[0.08] px-1.5 py-0.5 text-[10px] font-medium text-white/62">
                      {keptFiles.length}
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={onSnip}
                      data-no-swipe="true"
                      title="Capture region screenshot to Tray + clipboard"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white/92 px-2 py-1 text-[10px] font-semibold text-[#0c0d10] transition-colors hover:bg-white"
                    >
                      <Crop className="h-2.5 w-2.5" />
                      Snip
                    </button>
                    <button
                      type="button"
                      onClick={onTransferPickFile}
                      data-no-swipe="true"
                      title="Pick file(s) to send to phone"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.07] px-2 py-1 text-[10px] font-medium text-white/80 transition-colors hover:bg-white/[0.14] hover:text-white"
                    >
                      <Upload className="h-2.5 w-2.5" />
                      Send
                    </button>
                    <button
                      type="button"
                      onClick={onReceiveFromPhone}
                      data-no-swipe="true"
                      title="Receive files or links from phone over Wi-Fi"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.07] px-2 py-1 text-[10px] font-medium text-white/80 transition-colors hover:bg-white/[0.14] hover:text-white"
                    >
                      <Download className="h-2.5 w-2.5" />
                      Receive
                    </button>
                    <button
                      type="button"
                      onClick={onSendClipboardToPhone}
                      data-no-swipe="true"
                      title="Send clipboard text or link to phone"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/[0.12] bg-white/[0.07] px-2 py-1 text-[10px] font-medium text-white/80 transition-colors hover:bg-white/[0.14] hover:text-white"
                    >
                      <Clipboard className="h-2.5 w-2.5" />
                      Clipboard
                    </button>
                    {keptFiles.filter((f) => f.exists).length > 1 && (
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.96 }}
                        transition={SPRING_BTN}
                        onClick={() => onMailInBrave(keptFiles.filter((f) => f.exists))}
                        data-no-swipe="true"
                        className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white px-2.5 py-1 text-[10px] font-semibold text-[#0c0d10] transition-colors hover:bg-white/92"
                      >
                        <Mail className="h-2.5 w-2.5" />
                        Mail all
                      </motion.button>
                    )}
                    <button
                      type="button"
                      onClick={onClearKeptFiles}
                      data-no-swipe="true"
                      className="inline-flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-1 text-[10px] font-medium text-white/50 transition-colors hover:bg-white/[0.08] hover:text-white/85"
                    >
                      <Trash2 className="h-2.5 w-2.5" />
                    </button>
                  </div>
                </div>

                <div
                  data-scrollable="true"
                  className="island-scroll flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto pr-1"
                >
                  {keptFiles.map((file) => (
                    <div
                      key={file.id}
                      className="group flex items-center justify-between gap-2.5 rounded-xl border border-white/[0.08] bg-white/[0.045] px-3 py-2 transition-colors hover:bg-white/[0.08]"
                    >
                      <button
                        type="button"
                        onClick={() => file.exists && onOpenKeptFile(file.path)}
                        data-no-swipe="true"
                        title={file.exists ? `Open ${file.path}` : "File moved or deleted"}
                        className="flex min-w-0 flex-1 cursor-pointer flex-col text-left"
                      >
                        <span
                          className={`truncate text-[12px] font-medium ${
                            file.exists ? "text-white/92" : "text-white/40 line-through"
                          }`}
                        >
                          {file.name}
                        </span>
                        <span className="tabular-nums text-[10px] text-white/46">
                          {file.exists ? formatBytes(file.sizeBytes) : "Missing from disk"}
                        </span>
                      </button>

                      <div className="flex shrink-0 items-center gap-1">
                        {file.exists && (
                          <>
                            <button
                              type="button"
                              onClick={() => onSendToPhone([file])}
                              data-no-swipe="true"
                              title="Send to Phone (Local QR)"
                              aria-label={`Send ${file.name} to phone`}
                              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full border border-white/[0.14] bg-white/[0.08] text-white/85 transition-colors hover:bg-white/[0.18] hover:text-white"
                            >
                              <Smartphone className="h-3 w-3" />
                            </button>
                            <button
                              type="button"
                              onClick={() => onMailInBrave([file])}
                              data-no-swipe="true"
                              title="Mail in Brave"
                              aria-label={`Mail ${file.name} in Brave`}
                              className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-white/[0.92] px-2.5 py-1 text-[10.5px] font-semibold text-[#0c0d10] transition-colors hover:bg-white"
                            >
                              <Mail className="h-2.5 w-2.5" />
                              Mail
                            </button>
                            <button
                              type="button"
                              onClick={() => onRevealKeptFile(file.path)}
                              data-no-swipe="true"
                              title="Show in Explorer"
                              aria-label={`Show ${file.name} in Explorer`}
                              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/52 transition-colors hover:bg-white/[0.12] hover:text-white"
                            >
                              <FolderOpen className="h-3 w-3" />
                            </button>
                          </>
                        )}
                        <button
                          type="button"
                          onClick={() => onRemoveKeptFile(file.id)}
                          data-no-swipe="true"
                          title="Remove from Tray"
                          aria-label={`Remove ${file.name}`}
                          className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-white/42 transition-colors hover:bg-rose-500/20 hover:text-rose-200"
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>

                <div
                  style={{ borderTop: "1px dashed rgba(255,255,255,0.12)" }}
                  className="mt-2 pt-1.5 text-center text-[10.5px] font-medium text-white/42"
                >
                  Drop more files anytime to mail, keep, or send to phone
                </div>
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
