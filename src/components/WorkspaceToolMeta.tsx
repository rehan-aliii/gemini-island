import {
  Code2,
  FolderGit2,
  Sparkles,
  Terminal,
  Wrench,
} from "lucide-react";
import type { AppPreferences, WorkspaceToolId } from "../types";

export const WORKSPACE_TOOL_OPTIONS: Array<{
  id: WorkspaceToolId;
  label: string;
  shortLabel: string;
}> = [
  { id: "antigravity", label: "Antigravity", shortLabel: "Antigravity" },
  { id: "cursor", label: "Cursor", shortLabel: "Cursor" },
  { id: "vscode", label: "VS Code", shortLabel: "VS Code" },
  { id: "windsurf", label: "Windsurf", shortLabel: "Windsurf" },
  { id: "terminal", label: "Claude Code / Terminal", shortLabel: "Terminal" },
  { id: "custom", label: "Custom App", shortLabel: "Custom" },
  { id: "hidden", label: "Hide Tab", shortLabel: "Hide" },
];

export function getWorkspaceToolLabel(
  prefs: Pick<AppPreferences, "workspaceTool" | "customToolName">,
): string {
  switch (prefs.workspaceTool) {
    case "cursor":
      return "Cursor";
    case "vscode":
      return "VS Code";
    case "windsurf":
      return "Windsurf";
    case "terminal":
      return "Terminal";
    case "custom": {
      const trimmed = (prefs.customToolName || "").trim();
      return trimmed || "Custom App";
    }
    case "hidden":
      return "Hidden";
    default:
      return "Antigravity";
  }
}

export function getWorkspaceToolIcon(toolId: WorkspaceToolId) {
  switch (toolId) {
    case "cursor":
    case "vscode":
    case "windsurf":
      return Code2;
    case "terminal":
      return Terminal;
    case "custom":
      return Wrench;
    case "hidden":
      return FolderGit2;
    default:
      return Sparkles;
  }
}
