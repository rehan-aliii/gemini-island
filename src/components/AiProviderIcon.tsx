import { Bot, Sparkles } from "lucide-react";
import type { AiProviderId, AppPreferences } from "../types";

export const AI_PROVIDER_OPTIONS: Array<{
  id: AiProviderId;
  label: string;
  shortLabel: string;
  hasUrlPrefill: boolean;
}> = [
  { id: "gemini", label: "Gemini", shortLabel: "Gemini", hasUrlPrefill: false },
  { id: "chatgpt", label: "ChatGPT", shortLabel: "ChatGPT", hasUrlPrefill: true },
  { id: "claude", label: "Claude", shortLabel: "Claude", hasUrlPrefill: true },
  { id: "perplexity", label: "Perplexity", shortLabel: "Perplexity", hasUrlPrefill: true },
  { id: "grok", label: "Grok", shortLabel: "Grok", hasUrlPrefill: true },
  { id: "custom", label: "Custom", shortLabel: "Custom", hasUrlPrefill: false },
];

export function getAiDisplayName(
  prefs: Pick<AppPreferences, "aiProvider" | "customAiName">,
): string {
  switch (prefs.aiProvider) {
    case "chatgpt":
      return "ChatGPT";
    case "claude":
      return "Claude";
    case "perplexity":
      return "Perplexity";
    case "grok":
      return "Grok";
    case "custom": {
      const trimmed = (prefs.customAiName || "").trim();
      return trimmed || "Custom AI";
    }
    default:
      return "Gemini";
  }
}

export function getAiOpenLabel(
  prefs: Pick<AppPreferences, "aiProvider" | "customAiName">,
): string {
  return `Open ${getAiDisplayName(prefs)}`;
}

export function getAiSendLabel(
  prefs: Pick<AppPreferences, "aiProvider" | "customAiName">,
): string {
  return `Send to ${getAiDisplayName(prefs)}`;
}

export function aiSupportsPrefill(
  prefs: Pick<AppPreferences, "aiProvider" | "customAiUrl">,
  promptLen: number,
): boolean {
  if (promptLen <= 0 || promptLen > 1800) return false;
  switch (prefs.aiProvider) {
    case "chatgpt":
    case "claude":
    case "perplexity":
    case "grok":
      return true;
    case "custom":
      return (prefs.customAiUrl || "").includes("{q}");
    default:
      return false;
  }
}

interface AiProviderIconProps {
  provider: AiProviderId;
  className?: string;
}

/**
 * Clean minimal monochrome icons matching Lucide stroke weight for each AI preset.
 */
export function AiProviderIcon({
  provider,
  className = "h-3.5 w-3.5",
}: AiProviderIconProps) {
  switch (provider) {
    case "chatgpt":
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M12 3a4.5 4.5 0 0 1 3.9 2.3A4.5 4.5 0 0 1 20 11a4.5 4.5 0 0 1-1.9 5.3A4.5 4.5 0 0 1 12 21a4.5 4.5 0 0 1-3.9-2.3A4.5 4.5 0 0 1 4 13a4.5 4.5 0 0 1 1.9-5.3A4.5 4.5 0 0 1 12 3Z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      );
    case "claude":
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M12 3v18" />
          <path d="M4.2 7.5l15.6 9" />
          <path d="M19.8 7.5l-15.6 9" />
          <path d="M7 4.2l10 15.6" />
          <path d="M17 4.2l-10 15.6" />
        </svg>
      );
    case "perplexity":
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M12 3v18" />
          <path d="M5 7h14v10H5z" />
          <path d="M5 7l7 5 7-5" />
          <path d="M12 12l-5 5" />
          <path d="M12 12l5 5" />
        </svg>
      );
    case "grok":
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.95"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <circle cx="12" cy="12" r="8.2" />
          <path d="M7.5 16.5L17 7" />
        </svg>
      );
    case "custom":
      return <Bot className={className} />;
    default:
      return <Sparkles className={className} />;
  }
}
