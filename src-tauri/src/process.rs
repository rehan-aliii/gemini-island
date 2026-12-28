//! Lightweight background AI process watcher & local Antigravity monitor.
//!
//! Zero API keys, zero busy idle loops:
//! - Background 2s watcher detects when **Antigravity** is actively working
//!   (active child processes, `language_server.exe` CPU delta, or recent writes
//!   to `%USERPROFILE%\.gemini\antigravity\conversations` / `brain`), plus
//!   fallback checks for Gemini CLI, Ollama, and Llama Server.
//! - Live Antigravity monitor snapshot (`get_antigravity_snapshot`) runs ONLY
//!   when the Antigravity tab is opened (or polled gently by the open tab),
//!   driving:
//!   - 4-step pipeline (`Read`, `Edit`, `Run`, `Done`)
//!   - Workspace selector (persisted custom folders + auto-detected projects)
//!   - Real `git diff --unified=1` when `git` is installed & workspace is a repo,
//!     with a clean native filesystem snapshot-diff fallback when `git` isn't
//!     present or the folder isn't initialized with git
//!   - Real active child command line (cached per PID via documented CIM query)
//!   - Focus Antigravity window helper (`focus_antigravity_window`)

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub path: String,
    pub name: String,
    pub is_active: bool,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PipelineState {
    pub read: String, // "pending" | "active" | "done"
    pub edit: String,
    pub run: String,
    pub done: String,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            read: "pending".into(),
            edit: "pending".into(),
            run: "pending".into(),
            done: "pending".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub line_no: u32,
    pub kind: String, // "add" | "del" | "context"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiffSnapshot {
    pub file_name: String,
    pub relative_path: String,
    pub language_badge: String,
    pub is_git_diff: bool,
    pub is_preview: bool,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravitySnapshot {
    pub is_running: bool,
    pub status_label: String,
    pub elapsed_secs: u64,
    pub active_workspace: String,
    pub workspace_name: String,
    pub workspaces: Vec<WorkspaceInfo>,
    pub pipeline: PipelineState,
    pub changed_file_count: usize,
    pub diff: Option<FileDiffSnapshot>,
    pub active_command: Option<String>,
    pub command_status: String, // "running" | "ready"
    pub antigravity_window_found: bool,
    #[serde(default)]
    pub antigravity_installed: bool,
    pub git_available: bool,
}

#[derive(Debug, Clone, Default)]
struct LiveSignals {
    is_running: bool,
    read_now: bool,
    run_now: bool,
    active_command: Option<String>,
    active_cmd_pid: Option<u32>,
    had_session: bool,
    ever_read: bool,
    ever_edit: bool,
    ever_run: bool,
    session_key: u64,
    last_edit_session_key: u64,
    antigravity_window_found: bool,
    cached_cmdlines: HashMap<u32, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SavedWorkspaces {
    selected: Option<String>,
    custom: Vec<String>,
}

struct CachedFileSnapshot {
    modified: SystemTime,
    lines: Vec<String>,
}

pub struct AntigravityMonitorState {
    signals: Mutex<LiveSignals>,
    saved: Mutex<SavedWorkspaces>,
    file_baselines: Mutex<HashMap<PathBuf, CachedFileSnapshot>>,
    last_computed_diff: Mutex<HashMap<PathBuf, (SystemTime, FileDiffSnapshot)>>,
    git_exe: Option<PathBuf>,
}

impl Default for AntigravityMonitorState {
    fn default() -> Self {
        let mut saved = load_saved_workspaces();
        if saved.selected.is_none() {
            if let Some(first) = detect_default_workspaces().into_iter().next() {
                saved.selected = Some(first);
            }
        }
        Self {
            signals: Mutex::new(LiveSignals::default()),
            saved: Mutex::new(saved),
            file_baselines: Mutex::new(HashMap::new()),
            last_computed_diff: Mutex::new(HashMap::new()),
            git_exe: find_git_executable(),
        }
    }
}

fn workspaces_config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("gemini-island").join("workspaces.json"))
}

fn load_saved_workspaces() -> SavedWorkspaces {
    if crate::is_demo_mode() {
        return SavedWorkspaces::default();
    }
    let Some(path) = workspaces_config_path() else {
        return SavedWorkspaces::default();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<SavedWorkspaces>(&s).ok())
        .unwrap_or_default()
}

fn save_workspaces(saved: &SavedWorkspaces) {
    if crate::is_demo_mode() {
        return;
    }
    let Some(path) = workspaces_config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(saved) {
        let _ = fs::write(path, json);
    }
}

fn find_git_executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join("git.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"),
            PathBuf::from(r"C:\Program Files\Git\bin\git.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Git\cmd\git.exe"),
        ];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(local);
            candidates.push(base.join(r"Programs\Git\cmd\git.exe"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(PathBuf::from("git"))
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn is_project_dir(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    [
        ".git",
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "go.mod",
        "src-tauri",
    ]
    .iter()
    .any(|marker| path.join(marker).exists())
}

fn detect_default_workspaces() -> Vec<String> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut add_if_project = |p: PathBuf| {
        let key = p.to_string_lossy().to_ascii_lowercase();
        if !seen.insert(key) {
            return;
        }
        if is_project_dir(&p) {
            let mtime = fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            found.push((mtime, p));
        }
    };

    // Always prefer the current working directory if launched from a project folder.
    if let Ok(cwd) = std::env::current_dir() {
        if is_project_dir(&cwd) {
            add_if_project(cwd);
        } else if let Some(parent) = cwd.parent() {
            if is_project_dir(parent) {
                add_if_project(parent.to_path_buf());
            }
        }
    }

    // Check executable ancestor when running from target/debug.
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().take(6) {
            if is_project_dir(anc) {
                add_if_project(anc.to_path_buf());
                break;
            }
        }
    }

    // Scan common Desktop / OneDrive Desktop / Documents / source folders shallowly (depth 1).
    let mut roots = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        roots.push(profile.join("OneDrive").join("Desktop"));
        roots.push(profile.join("Desktop"));
        roots.push(profile.join("source").join("repos"));
        roots.push(profile.join("Projects"));
        roots.push(profile.join("Documents"));
    }

    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && is_project_dir(&path) {
                add_if_project(path);
            }
        }
    }

    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .take(4)
        .map(|(_, p)| p.to_string_lossy().into_owned())
        .collect()
}

fn build_workspace_list(saved: &SavedWorkspaces) -> (Vec<WorkspaceInfo>, PathBuf) {
    let mut list: Vec<(PathBuf, bool)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for c in &saved.custom {
        let p = PathBuf::from(c);
        if p.is_dir() {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                list.push((p, true));
            }
        }
    }

    for d in detect_default_workspaces() {
        let p = PathBuf::from(d);
        if p.is_dir() {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                list.push((p, false));
            }
        }
    }

    let selected = saved
        .selected
        .as_ref()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| list.first().map(|(p, _)| p.clone()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let selected_key = selected.to_string_lossy().to_ascii_lowercase();
    if seen.insert(selected_key.clone()) && selected.is_dir() {
        list.insert(0, (selected.clone(), false));
    }

    let workspaces = list
        .into_iter()
        .take(5)
        .map(|(p, is_custom)| {
            let is_active = p.to_string_lossy().to_ascii_lowercase() == selected_key;
            WorkspaceInfo {
                name: folder_name(&p),
                path: p.to_string_lossy().into_owned(),
                is_active,
                is_custom,
            }
        })
        .collect();

    (workspaces, selected)
}

fn language_badge_for_file(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "RS",
        "tsx" => "TSX",
        "ts" => "TS",
        "jsx" => "JSX",
        "js" | "mjs" | "cjs" => "JS",
        "css" | "scss" => "CSS",
        "html" => "HTML",
        "json" => "JSON",
        "toml" => "TOML",
        "py" => "PY",
        "md" => "MD",
        "ps1" => "PS1",
        "sh" => "SH",
        "go" => "GO",
        "sql" => "SQL",
        "yaml" | "yml" => "YML",
        _ => "FILE",
    }
}

fn is_ignored_dir_name(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "target" | "dist" | ".git" | ".next" | "build" | "gen" | "__pycache__" | ".venv"
    )
}

fn is_source_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "rs" | "tsx"
            | "ts"
            | "jsx"
            | "js"
            | "mjs"
            | "css"
            | "scss"
            | "html"
            | "json"
            | "toml"
            | "py"
            | "md"
            | "go"
            | "sql"
            | "yaml"
            | "yml"
    )
}

fn scan_recent_files(root: &Path, max_depth: usize) -> Vec<(SystemTime, PathBuf)> {
    let mut files = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut visited = 0usize;

    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth || visited > 250 {
            continue;
        }
        visited += 1;
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < max_depth {
                    let name = entry.file_name();
                    let name_s = name.to_string_lossy();
                    if !is_ignored_dir_name(&name_s) {
                        stack.push((path, depth + 1));
                    }
                }
            } else if meta.is_file() && is_source_file(&path) {
                if let Ok(modified) = meta.modified() {
                    files.push((modified, path));
                }
            }
        }
    }

    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
}

fn run_git_command(git_exe: &Path, workspace: &Path, args: &[&str]) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(git_exe);
    cmd.arg("-C")
        .arg(workspace)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_unified_diff(raw: &str, max_lines: usize) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let mut old_line: u32 = 1;
    let mut new_line: u32 = 1;
    let mut in_hunk = false;

    for raw_line in raw.lines() {
        if raw_line.starts_with("@@") {
            in_hunk = true;
            // Parse @@ -old_start,count +new_start,count @@
            let parts: Vec<&str> = raw_line.split_whitespace().collect();
            for part in parts {
                if let Some(s) = part.strip_prefix('-') {
                    if let Some(num) = s.split(',').next().and_then(|n| n.parse::<u32>().ok()) {
                        old_line = num.max(1);
                    }
                } else if let Some(s) = part.strip_prefix('+') {
                    if let Some(num) = s.split(',').next().and_then(|n| n.parse::<u32>().ok()) {
                        new_line = num.max(1);
                    }
                }
            }
            continue;
        }
        if !in_hunk {
            continue;
        }
        if raw_line.starts_with("diff ")
            || raw_line.starts_with("index ")
            || raw_line.starts_with("---")
            || raw_line.starts_with("+++")
        {
            continue;
        }

        if let Some(rest) = raw_line.strip_prefix('-') {
            lines.push(DiffLine {
                line_no: old_line,
                kind: "del".into(),
                text: rest.to_string(),
            });
            old_line = old_line.saturating_add(1);
        } else if let Some(rest) = raw_line.strip_prefix('+') {
            lines.push(DiffLine {
                line_no: new_line,
                kind: "add".into(),
                text: rest.to_string(),
            });
            new_line = new_line.saturating_add(1);
        } else if let Some(rest) = raw_line.strip_prefix(' ') {
            if !lines.is_empty() && !rest.trim().is_empty() {
                lines.push(DiffLine {
                    line_no: new_line,
                    kind: "context".into(),
                    text: rest.to_string(),
                });
            }
            old_line = old_line.saturating_add(1);
            new_line = new_line.saturating_add(1);
        }

        if lines.len() >= max_lines {
            break;
        }
    }

    lines
}

fn read_text_lines_capped(path: &Path) -> Option<Vec<String>> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > 262_144 {
        return None;
    }
    let content = fs::read_to_string(path).ok()?;
    Some(content.lines().take(1200).map(|s| s.to_string()).collect())
}

/// Computes a compact changed-lines diff between two in-memory snapshots when `git` is unavailable.
fn compute_simple_diff(old_lines: &[String], new_lines: &[String], max_lines: usize) -> Vec<DiffLine> {
    let mut prefix = 0usize;
    let min_len = old_lines.len().min(new_lines.len());
    while prefix < min_len && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }
    if prefix == old_lines.len() && prefix == new_lines.len() {
        return Vec::new();
    }

    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > prefix && new_end > prefix && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }

    let mut out = Vec::new();
    for i in prefix..old_end {
        let text = old_lines[i].trim_end();
        if text.is_empty() {
            continue;
        }
        out.push(DiffLine {
            line_no: (i + 1) as u32,
            kind: "del".into(),
            text: text.to_string(),
        });
        if out.len() >= max_lines / 2 + 1 {
            break;
        }
    }
    for i in prefix..new_end {
        if out.len() >= max_lines {
            break;
        }
        let text = new_lines[i].trim_end();
        if text.is_empty() {
            continue;
        }
        out.push(DiffLine {
            line_no: (i + 1) as u32,
            kind: "add".into(),
            text: text.to_string(),
        });
    }
    out
}

fn preview_lines_for_file(lines: &[String], max_lines: usize) -> Vec<DiffLine> {
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//!")
            || trimmed.starts_with("/*")
            || trimmed == "*"
            || trimmed == "*/"
        {
            continue;
        }
        out.push(DiffLine {
            line_no: (idx + 1) as u32,
            kind: "context".into(),
            text: line.to_string(),
        });
        if out.len() >= max_lines {
            break;
        }
    }
    if out.is_empty() {
        for (idx, line) in lines.iter().take(max_lines).enumerate() {
            out.push(DiffLine {
                line_no: (idx + 1) as u32,
                kind: "context".into(),
                text: line.to_string(),
            });
        }
    }
    out
}

fn relative_display_path(workspace: &Path, file: &Path) -> String {
    file.strip_prefix(workspace)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| folder_name(file))
}

fn collect_workspace_diff(
    state: &AntigravityMonitorState,
    workspace: &Path,
) -> (usize, bool, Option<FileDiffSnapshot>) {
    let now = SystemTime::now();
    let edit_window = Duration::from_secs(15);
    let recent_count_window = Duration::from_secs(15 * 60);

    // Path 1: Real `git status --porcelain` + `git diff --unified=1` when available.
    if let Some(ref git_exe) = state.git_exe {
        if workspace.join(".git").exists() {
            if let Some(status_out) =
                run_git_command(git_exe, workspace, &["status", "--porcelain"])
            {
                let mut changed_files: Vec<(SystemTime, PathBuf, String)> = Vec::new();
                for line in status_out.lines() {
                    if line.len() < 4 {
                        continue;
                    }
                    let Some(after_prefix) = line.get(3..) else {
                        continue;
                    };
                    let rel = after_prefix.trim().trim_matches('"');
                    let rel = rel.split(" -> ").last().unwrap_or(rel);
                    let abs = workspace.join(rel);
                    let mtime = fs::metadata(&abs)
                        .and_then(|m| m.modified())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    changed_files.push((mtime, abs, rel.replace('\\', "/")));
                }

                changed_files.sort_by(|a, b| b.0.cmp(&a.0));
                let changed_count = changed_files.len();
                let recently_edited = changed_files
                    .first()
                    .and_then(|(t, _, _)| now.duration_since(*t).ok())
                    .map(|age| age <= edit_window)
                    .unwrap_or(false);

                if let Some((_, top_abs, top_rel)) = changed_files.first() {
                    let mut diff_raw = run_git_command(
                        git_exe,
                        workspace,
                        &["diff", "--unified=1", "--", top_rel],
                    )
                    .unwrap_or_default();

                    if diff_raw.trim().is_empty() {
                        diff_raw = run_git_command(
                            git_exe,
                            workspace,
                            &["diff", "--cached", "--unified=1", "--", top_rel],
                        )
                        .unwrap_or_default();
                    }

                    let parsed = parse_unified_diff(&diff_raw, 5);
                    if !parsed.is_empty() {
                        return (
                            changed_count,
                            recently_edited,
                            Some(FileDiffSnapshot {
                                file_name: folder_name(top_abs),
                                relative_path: top_rel.clone(),
                                language_badge: language_badge_for_file(top_abs).into(),
                                is_git_diff: true,
                                is_preview: false,
                                lines: parsed,
                            }),
                        );
                    }

                    // Untracked or newly staged binary-free file preview
                    if let Some(lines) = read_text_lines_capped(top_abs) {
                        return (
                            changed_count,
                            recently_edited,
                            Some(FileDiffSnapshot {
                                file_name: folder_name(top_abs),
                                relative_path: top_rel.clone(),
                                language_badge: language_badge_for_file(top_abs).into(),
                                is_git_diff: false,
                                is_preview: true,
                                lines: preview_lines_for_file(&lines, 5),
                            }),
                        );
                    }
                }
                // Clean git repo: fall through to show most recently modified source file cleanly.
            }
        }
    }

    // Path 2: Native filesystem scan (works without `git` or `.git`).
    let recent_files = scan_recent_files(workspace, 4);
    let recently_edited = recent_files
        .first()
        .and_then(|(t, _)| now.duration_since(*t).ok())
        .map(|age| age <= edit_window)
        .unwrap_or(false);

    let recent_count = recent_files
        .iter()
        .filter(|(t, _)| {
            now.duration_since(*t)
                .map(|age| age <= recent_count_window)
                .unwrap_or(false)
        })
        .count();

    let Some((top_mtime, top_path)) = recent_files.first().cloned() else {
        return (0, false, None);
    };

    // Check cached computed diff if the file hasn't changed since last inspection.
    {
        let diff_cache = state.last_computed_diff.lock().unwrap();
        if let Some((cached_mtime, cached_snap)) = diff_cache.get(&top_path) {
            if *cached_mtime == top_mtime {
                return (recent_count, recently_edited, Some(cached_snap.clone()));
            }
        }
    }

    let Some(current_lines) = read_text_lines_capped(&top_path) else {
        return (recent_count, recently_edited, None);
    };

    let mut baselines = state.file_baselines.lock().unwrap();
    let computed_diff = if let Some(prev) = baselines.get(&top_path) {
        if prev.modified != top_mtime {
            let changes = compute_simple_diff(&prev.lines, &current_lines, 5);
            if !changes.is_empty() {
                Some(FileDiffSnapshot {
                    file_name: folder_name(&top_path),
                    relative_path: relative_display_path(workspace, &top_path),
                    language_badge: language_badge_for_file(&top_path).into(),
                    is_git_diff: false,
                    is_preview: false,
                    lines: changes,
                })
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    // Cap baseline map size to keep memory tiny (~few KB).
    if baselines.len() > 16 {
        baselines.clear();
    }
    baselines.insert(
        top_path.clone(),
        CachedFileSnapshot {
            modified: top_mtime,
            lines: current_lines.clone(),
        },
    );
    drop(baselines);

    let snap = computed_diff.unwrap_or_else(|| FileDiffSnapshot {
        file_name: folder_name(&top_path),
        relative_path: relative_display_path(workspace, &top_path),
        language_badge: language_badge_for_file(&top_path).into(),
        is_git_diff: false,
        is_preview: true,
        lines: preview_lines_for_file(&current_lines, 5),
    });

    {
        let mut diff_cache = state.last_computed_diff.lock().unwrap();
        if diff_cache.len() > 12 {
            diff_cache.clear();
        }
        diff_cache.insert(top_path, (top_mtime, snap.clone()));
    }

    (recent_count, recently_edited, Some(snap))
}

fn build_pipeline(sig: &LiveSignals, edit_now: bool) -> PipelineState {
    if sig.is_running {
        if sig.run_now {
            PipelineState {
                read: "done".into(),
                edit: if sig.ever_edit || edit_now {
                    "done"
                } else {
                    "done"
                }
                .into(),
                run: "active".into(),
                done: "pending".into(),
            }
        } else if edit_now {
            PipelineState {
                read: "done".into(),
                edit: "active".into(),
                run: if sig.ever_run { "done" } else { "pending" }.into(),
                done: "pending".into(),
            }
        } else {
            PipelineState {
                read: "active".into(),
                edit: if sig.ever_edit { "done" } else { "pending" }.into(),
                run: if sig.ever_run { "done" } else { "pending" }.into(),
                done: "pending".into(),
            }
        }
    } else if sig.had_session {
        PipelineState {
            read: "done".into(),
            edit: "done".into(),
            run: "done".into(),
            done: "done".into(),
        }
    } else {
        PipelineState::default()
    }
}

pub fn start_process_monitor(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    win32::spawn_monitor(app.clone());
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

#[tauri::command]
pub fn get_antigravity_snapshot(app: AppHandle) -> AntigravitySnapshot {
    let state = app.state::<AntigravityMonitorState>();
    let saved = state.saved.lock().unwrap().clone();
    let (workspaces, selected_path) = build_workspace_list(&saved);
    let (changed_file_count, edit_now, diff) = collect_workspace_diff(&state, &selected_path);

    let activity = crate::activity::current_state(&app);
    let mut sig = state.signals.lock().unwrap();
    if edit_now && sig.is_running {
        sig.ever_edit = true;
        sig.last_edit_session_key = sig.session_key;
    }

    let is_running = sig.is_running;
    let pipeline = build_pipeline(&sig, edit_now);
    let active_command = if is_running && sig.run_now {
        sig.active_command.clone()
    } else {
        None
    };
    let command_status = if active_command.is_some() {
        "running".into()
    } else {
        "ready".into()
    };
    let elapsed_secs = if is_running {
        activity.gemini_elapsed_secs
    } else {
        0
    };
    let antigravity_window_found = sig.antigravity_window_found;
    let antigravity_installed = antigravity_window_found || check_antigravity_installed();
    drop(sig);

    AntigravitySnapshot {
        is_running,
        status_label: if is_running {
            "Antigravity".into()
        } else {
            "Idle".into()
        },
        elapsed_secs,
        workspace_name: folder_name(&selected_path),
        active_workspace: selected_path.to_string_lossy().into_owned(),
        workspaces,
        pipeline,
        changed_file_count,
        diff,
        active_command,
        command_status,
        antigravity_window_found,
        antigravity_installed,
        git_available: state.git_exe.is_some() && selected_path.join(".git").exists(),
    }
}

fn check_antigravity_installed() -> bool {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        if PathBuf::from(profile)
            .join(".gemini")
            .join("antigravity")
            .is_dir()
        {
            return true;
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local).join("Programs").join("Antigravity");
        if base.join("Antigravity.exe").is_file() {
            return true;
        }
    }
    false
}

#[tauri::command]
pub fn select_antigravity_workspace(path: String, app: AppHandle) -> AntigravitySnapshot {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        let state = app.state::<AntigravityMonitorState>();
        let mut saved = state.saved.lock().unwrap();
        let norm = p.to_string_lossy().into_owned();
        saved.selected = Some(norm.clone());
        save_workspaces(&saved);
    }
    get_antigravity_snapshot(app)
}

#[tauri::command]
pub async fn pick_workspace_folder(app: AppHandle) -> Option<AntigravitySnapshot> {
    #[cfg(target_os = "windows")]
    {
        let app_clone = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            use std::os::windows::process::CommandExt;
            use std::process::{Command, Stdio};
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let script = r#"
Add-Type -AssemblyName System.Windows.Forms | Out-Null
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = 'Select a project workspace to monitor in Gemini Island'
$dlg.ShowNewFolderButton = $false
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.SelectedPath
}
"#;
            let output = Command::new("powershell.exe")
                .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", script])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .ok()?;

            let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if chosen.is_empty() {
                return None;
            }
            let p = PathBuf::from(&chosen);
            if !p.is_dir() {
                return None;
            }

            let state = app_clone.state::<AntigravityMonitorState>();
            {
                let mut saved = state.saved.lock().unwrap();
                let norm = p.to_string_lossy().into_owned();
                if !saved
                    .custom
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&norm))
                {
                    saved.custom.insert(0, norm.clone());
                    saved.custom.truncate(4);
                }
                saved.selected = Some(norm);
                save_workspaces(&saved);
            }
            Some(get_antigravity_snapshot(app_clone))
        })
        .await
        .ok()
        .flatten();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        None
    }
}

#[tauri::command]
pub fn focus_antigravity_window() -> bool {
    #[cfg(target_os = "windows")]
    {
        return win32::focus_antigravity();
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceToolStatus {
    pub tool_id: String,
    pub display_name: String,
    pub is_running: bool,
    pub is_installed: bool,
    pub window_title: Option<String>,
    pub project_name: Option<String>,
    pub target_path: Option<String>,
    pub is_url: bool,
    pub claude_cli_running: bool,
}

fn clean_project_title(tool_id: &str, raw_title: &str) -> String {
    let mut t = raw_title.trim();
    let suffixes: &[&str] = match tool_id {
        "cursor" => &[" - Cursor", " — Cursor"],
        "vscode" => &[" - Visual Studio Code", " — Visual Studio Code", " - Code"],
        "windsurf" => &[" - Windsurf", " — Windsurf"],
        "terminal" => &[" - Windows Terminal"],
        _ => &[],
    };
    for s in suffixes {
        if let Some(stripped) = t.strip_suffix(s) {
            t = stripped.trim();
            break;
        }
    }
    // Many VS Code / Cursor titles are "file.ts - project - Cursor"; pick the last segment after stripping the IDE name.
    if matches!(tool_id, "cursor" | "vscode" | "windsurf") {
        if let Some(idx) = t.rfind(" - ") {
            let right = t[idx + 3..].trim();
            if !right.is_empty() && right.len() <= 48 {
                return right.to_string();
            }
        }
        if let Some(idx) = t.rfind(" — ") {
            let right = t[idx + " — ".len()..].trim();
            if !right.is_empty() && right.len() <= 48 {
                return right.to_string();
            }
        }
    }
    t.to_string()
}

fn workspace_tool_display_name(tool_id: &str, custom_name: &str) -> String {
    match tool_id {
        "cursor" => "Cursor".into(),
        "vscode" => "VS Code".into(),
        "windsurf" => "Windsurf".into(),
        "terminal" => "Terminal".into(),
        "custom" => {
            let trimmed = custom_name.trim();
            if trimmed.is_empty() {
                "Custom App".into()
            } else {
                trimmed.to_string()
            }
        }
        "hidden" => "Hidden".into(),
        _ => "Antigravity".into(),
    }
}

fn normalize_custom_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return url::Url::parse(trimmed).ok().map(|_| trimmed.to_string());
    }
    None
}

#[tauri::command]
pub fn get_workspace_tool_status(app: AppHandle) -> WorkspaceToolStatus {
    let (tool_id, custom_name, custom_target) = {
        let state = app.state::<crate::window::WindowController>();
        let cfg = state.config.lock().unwrap();
        (
            cfg.workspace_tool.clone(),
            cfg.custom_tool_name.clone(),
            cfg.custom_tool_target.clone(),
        )
    };
    let display_name = workspace_tool_display_name(&tool_id, &custom_name);

    if tool_id == "hidden" {
        return WorkspaceToolStatus {
            tool_id,
            display_name,
            is_running: false,
            is_installed: false,
            window_title: None,
            project_name: None,
            target_path: None,
            is_url: false,
            claude_cli_running: false,
        };
    }

    if tool_id == "custom" {
        if let Some(url_str) = normalize_custom_url(&custom_target) {
            return WorkspaceToolStatus {
                tool_id,
                display_name,
                is_running: false,
                is_installed: true,
                window_title: Some(url_str.clone()),
                project_name: None,
                target_path: Some(url_str),
                is_url: true,
                claude_cli_running: false,
            };
        }
        #[cfg(target_os = "windows")]
        {
            let cleaned = custom_target.trim().trim_matches('"').to_string();
            let exists = !cleaned.is_empty() && Path::new(&cleaned).is_file();
            let found_title = if !cleaned.is_empty() {
                win32::find_window_title_by_exe_path(&cleaned)
            } else {
                None
            };
            return WorkspaceToolStatus {
                tool_id,
                display_name,
                is_running: found_title.is_some(),
                is_installed: exists,
                project_name: found_title.as_deref().map(|t| t.trim().to_string()),
                window_title: found_title,
                target_path: if cleaned.is_empty() {
                    None
                } else {
                    Some(cleaned)
                },
                is_url: false,
                claude_cli_running: false,
            };
        }
    }

    #[cfg(target_os = "windows")]
    {
        let (exe_names, installed_path) = match tool_id.as_str() {
            "cursor" => (
                &["cursor.exe"][..],
                win32::locate_tool_executable("cursor"),
            ),
            "vscode" => (
                &["code.exe"][..],
                win32::locate_tool_executable("vscode"),
            ),
            "windsurf" => (
                &["windsurf.exe"][..],
                win32::locate_tool_executable("windsurf"),
            ),
            "terminal" => (
                &["windowsterminal.exe"][..],
                win32::locate_tool_executable("terminal"),
            ),
            _ => (
                &["antigravity.exe"][..],
                None,
            ),
        };

        let found_title = win32::find_window_title_by_exe_names(exe_names);
        let claude_cli_running = if tool_id == "terminal" {
            win32::is_process_name_running("claude.exe")
        } else {
            false
        };
        let is_running = found_title.is_some() || claude_cli_running;
        let project_name = found_title
            .as_deref()
            .map(|t| clean_project_title(&tool_id, t))
            .filter(|s| !s.is_empty());

        return WorkspaceToolStatus {
            tool_id,
            display_name,
            is_running,
            is_installed: is_running || installed_path.is_some(),
            window_title: found_title,
            project_name,
            target_path: installed_path.map(|p| p.to_string_lossy().into_owned()),
            is_url: false,
            claude_cli_running,
        };
    }

    #[cfg(not(target_os = "windows"))]
    WorkspaceToolStatus {
        tool_id,
        display_name,
        is_running: false,
        is_installed: false,
        window_title: None,
        project_name: None,
        target_path: None,
        is_url: false,
        claude_cli_running: false,
    }
}

#[tauri::command]
pub fn focus_or_launch_workspace_tool(app: AppHandle) -> Result<String, String> {
    let (tool_id, custom_target, preferred_browser) = {
        let state = app.state::<crate::window::WindowController>();
        let cfg = state.config.lock().unwrap();
        (
            cfg.workspace_tool.clone(),
            cfg.custom_tool_target.clone(),
            cfg.preferred_browser.clone(),
        )
    };

    if tool_id == "hidden" {
        return Err("Coding tab is hidden.".into());
    }

    if tool_id == "antigravity" {
        if focus_antigravity_window() {
            return Ok("focused".into());
        }
        return Err("Antigravity window not found.".into());
    }

    if tool_id == "custom" {
        if let Some(url_str) = normalize_custom_url(&custom_target) {
            crate::gmail::open_url_in_preferred_browser(&url_str, &preferred_browser)?;
            return Ok("launched".into());
        }
        #[cfg(target_os = "windows")]
        {
            let cleaned = custom_target.trim().trim_matches('"');
            if cleaned.is_empty() {
                return Err("Set a custom .exe path or URL in Settings.".into());
            }
            if win32::focus_window_by_exe_path(cleaned) {
                return Ok("focused".into());
            }
            if Path::new(cleaned).is_file() {
                win32::shell_open_path(cleaned)?;
                return Ok("launched".into());
            }
            return Err("Custom app path was not found.".into());
        }
    }

    #[cfg(target_os = "windows")]
    {
        let exe_names: &[&str] = match tool_id.as_str() {
            "cursor" => &["cursor.exe"],
            "vscode" => &["code.exe"],
            "windsurf" => &["windsurf.exe"],
            "terminal" => &["windowsterminal.exe"],
            _ => return Err("Unsupported tool.".into()),
        };

        if win32::focus_window_by_exe_names(exe_names) {
            return Ok("focused".into());
        }

        if let Some(path) = win32::locate_tool_executable(&tool_id) {
            win32::shell_open_path(&path.to_string_lossy())?;
            return Ok("launched".into());
        }

        if tool_id == "terminal" {
            if win32::shell_open_path("wt.exe").is_ok() {
                return Ok("launched".into());
            }
            win32::shell_open_path("powershell.exe")?;
            return Ok("launched".into());
        }

        Err(format!("Could not find installed executable for {tool_id}."))
    }

    #[cfg(not(target_os = "windows"))]
    Err("Workspace tool launcher is Windows-only.".into())
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::collections::HashSet;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Instant;
    use tauri::Emitter;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindow, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GW_OWNER, SW_RESTORE, SW_SHOW,
    };

    const POLL_INTERVAL: Duration = Duration::from_secs(2);
    const ACTIVE_FILE_WINDOW: Duration = Duration::from_secs(4);
    const DEBOUNCE_GRACE: Duration = Duration::from_millis(3500);
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[derive(Clone)]
    struct ProcEntry {
        pid: u32,
        ppid: u32,
        name_orig: String,
        name_lower: String,
    }

    fn ft_to_100ns(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    fn process_cpu_100ns(pid: u32) -> Option<u64> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut creation: FILETIME = std::mem::zeroed();
            let mut exit: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            let ok = GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user);
            CloseHandle(handle);
            if ok == 0 {
                return None;
            }
            Some(ft_to_100ns(kernel).saturating_add(ft_to_100ns(user)))
        }
    }

    fn process_image_path_lower(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(handle);
            if ok == 0 || size == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..size as usize]).to_ascii_lowercase())
        }
    }

    fn snapshot_processes() -> Vec<ProcEntry> {
        let mut out = Vec::with_capacity(256);
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name_orig = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    let name_lower = name_orig.to_ascii_lowercase();
                    out.push(ProcEntry {
                        pid: entry.th32ProcessID,
                        ppid: entry.th32ParentProcessID,
                        name_orig,
                        name_lower,
                    });
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }

    fn is_always_active_work_exe(name_lower: &str) -> bool {
        matches!(
            name_lower,
            "cargo.exe"
                | "rustc.exe"
                | "rustdoc.exe"
                | "python.exe"
                | "python3.exe"
                | "pip.exe"
                | "pytest.exe"
                | "git.exe"
                | "gcc.exe"
                | "g++.exe"
                | "clang.exe"
                | "cl.exe"
                | "link.exe"
                | "esbuild.exe"
                | "tsc.exe"
                | "go.exe"
                | "dotnet.exe"
                | "curl.exe"
                | "rg.exe"
                | "grep.exe"
        )
    }

    fn is_cpu_checked_work_exe(name_lower: &str) -> bool {
        matches!(
            name_lower,
            "powershell.exe" | "pwsh.exe" | "cmd.exe" | "node.exe"
        )
    }

    fn query_process_cmdline_friendly(pid: u32, fallback_exe: &str) -> String {
        let query = format!(
            "(Get-CimInstance Win32_Process -Filter \"ProcessId={pid}\").CommandLine"
        );
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &query])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let raw = output
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());

        let Some(cmd) = raw else {
            return fallback_exe.trim_end_matches(".exe").to_string();
        };

        // Shorten noisy absolute Windows paths for the compact pill footer.
        let cleaned = cmd
            .replace("powershell.exe -NoProfile -Command ", "")
            .replace("powershell.exe -Command ", "")
            .replace("cmd.exe /c ", "")
            .replace("cmd.exe /C ", "");

        let compact = if cleaned.len() > 54 {
            // Try showing the executable basename + trailing args cleanly.
            let parts: Vec<&str> = cleaned.split_whitespace().collect();
            if let Some(first) = parts.first() {
                let exe = Path::new(first.trim_matches('"'))
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| first.to_string());
                let rest = parts[1..].join(" ");
                let joined = format!("{exe} {rest}");
                joined.chars().take(54).collect::<String>()
            } else {
                cleaned.chars().take(54).collect::<String>()
            }
        } else {
            cleaned
        };

        compact
    }

    fn antigravity_dir() -> Option<PathBuf> {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join(".gemini").join("antigravity"))
    }

    fn has_recent_antigravity_file_activity(base: &PathBuf) -> bool {
        let now = SystemTime::now();
        let is_fresh = |meta: &fs::Metadata| -> bool {
            meta.modified()
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .map(|age| age <= ACTIVE_FILE_WINDOW)
                .unwrap_or(false)
        };

        let conv_dir = base.join("conversations");
        if let Ok(entries) = fs::read_dir(&conv_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_s = name.to_string_lossy();
                if name_s.ends_with(".db-wal") || name_s.ends_with(".db") {
                    if let Ok(meta) = entry.metadata() {
                        if is_fresh(&meta) {
                            return true;
                        }
                    }
                }
            }
        }

        let brain_dir = base.join("brain");
        let mut latest_brain: Option<(SystemTime, PathBuf)> = None;
        if let Ok(entries) = fs::read_dir(&brain_dir) {
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if !meta.is_dir() {
                    continue;
                }
                let Ok(mod_t) = meta.modified() else {
                    continue;
                };
                if latest_brain
                    .as_ref()
                    .map(|(t, _)| mod_t > *t)
                    .unwrap_or(true)
                {
                    latest_brain = Some((mod_t, entry.path()));
                }
            }
        }

        if let Some((_, conv_path)) = latest_brain {
            let logs = conv_path.join(".system_generated").join("logs");
            for fname in ["transcript.jsonl", "transcript_full.jsonl"] {
                if let Ok(meta) = fs::metadata(logs.join(fname)) {
                    if is_fresh(&meta) {
                        return true;
                    }
                }
            }
        }

        false
    }

    pub fn focus_antigravity() -> bool {
        focus_window_by_exe_names(&["antigravity.exe"])
    }

    struct ExeWindowSearch<'a> {
        own_pid: u32,
        exe_names: &'a [&'a str],
        exe_path_exact: Option<String>,
        found_hwnd: usize,
        found_title: String,
    }

    unsafe extern "system" fn enum_tool_windows(hwnd: HWND, lparam: LPARAM) -> i32 {
        let state = &mut *(lparam as *mut ExeWindowSearch<'_>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == state.own_pid {
            return 1;
        }
        let Some(exe_path) = process_image_path_lower(pid) else {
            return 1;
        };
        let matched = if let Some(ref target) = state.exe_path_exact {
            exe_path == *target
                || Path::new(&exe_path).file_name() == Path::new(target).file_name()
        } else {
            let file_name = Path::new(&exe_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            state.exe_names.iter().any(|n| *n == file_name)
        };
        if !matched {
            return 1;
        }

        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        if !title.trim().is_empty() {
            state.found_hwnd = hwnd as usize;
            state.found_title = title;
            return 0;
        }
        if state.found_hwnd == 0 {
            state.found_hwnd = hwnd as usize;
        }
        1
    }

    pub fn find_window_title_by_exe_names(exe_names: &[&str]) -> Option<String> {
        let mut search = ExeWindowSearch {
            own_pid: std::process::id(),
            exe_names,
            exe_path_exact: None,
            found_hwnd: 0,
            found_title: String::new(),
        };
        unsafe {
            EnumWindows(
                Some(enum_tool_windows),
                &mut search as *mut ExeWindowSearch<'_> as LPARAM,
            );
        }
        if search.found_hwnd == 0 {
            None
        } else {
            Some(search.found_title)
        }
    }

    pub fn find_window_title_by_exe_path(exe_path: &str) -> Option<String> {
        let mut search = ExeWindowSearch {
            own_pid: std::process::id(),
            exe_names: &[],
            exe_path_exact: Some(exe_path.trim().trim_matches('"').to_ascii_lowercase()),
            found_hwnd: 0,
            found_title: String::new(),
        };
        unsafe {
            EnumWindows(
                Some(enum_tool_windows),
                &mut search as *mut ExeWindowSearch<'_> as LPARAM,
            );
        }
        if search.found_hwnd == 0 {
            None
        } else {
            Some(search.found_title)
        }
    }

    pub fn focus_window_by_exe_names(exe_names: &[&str]) -> bool {
        let mut search = ExeWindowSearch {
            own_pid: std::process::id(),
            exe_names,
            exe_path_exact: None,
            found_hwnd: 0,
            found_title: String::new(),
        };
        unsafe {
            EnumWindows(
                Some(enum_tool_windows),
                &mut search as *mut ExeWindowSearch<'_> as LPARAM,
            );
            if search.found_hwnd == 0 {
                return false;
            }
            let hwnd = search.found_hwnd as HWND;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            true
        }
    }

    pub fn focus_window_by_exe_path(exe_path: &str) -> bool {
        let mut search = ExeWindowSearch {
            own_pid: std::process::id(),
            exe_names: &[],
            exe_path_exact: Some(exe_path.trim().trim_matches('"').to_ascii_lowercase()),
            found_hwnd: 0,
            found_title: String::new(),
        };
        unsafe {
            EnumWindows(
                Some(enum_tool_windows),
                &mut search as *mut ExeWindowSearch<'_> as LPARAM,
            );
            if search.found_hwnd == 0 {
                return false;
            }
            let hwnd = search.found_hwnd as HWND;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            true
        }
    }

    pub fn is_process_name_running(target_lower: &str) -> bool {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                    if name == target_lower {
                        found = true;
                        break;
                    }
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            found
        }
    }

    pub fn shell_open_path(target: &str) -> Result<(), String> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide = |s: &str| -> Vec<u16> {
            OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
        };
        let op = wide("open");
        let file = wide(target);
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if rc > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed ({rc}) for {target}"))
        }
    }

    pub fn locate_tool_executable(tool_id: &str) -> Option<PathBuf> {
        let mut candidates = Vec::new();
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);

        match tool_id {
            "cursor" => {
                if let Some(l) = local {
                    candidates.push(l.join(r"Programs\cursor\Cursor.exe"));
                    candidates.push(l.join(r"Programs\Cursor\Cursor.exe"));
                    candidates.push(l.join(r"Cursor\Cursor.exe"));
                }
                if let Some(p) = pf {
                    candidates.push(p.join(r"Cursor\Cursor.exe"));
                }
                if let Some(a) = appdata {
                    candidates.push(a.join(r"Microsoft\Windows\Start Menu\Programs\Cursor\Cursor.lnk"));
                    candidates.push(a.join(r"Microsoft\Windows\Start Menu\Programs\Cursor.lnk"));
                }
            }
            "vscode" => {
                if let Some(l) = local {
                    candidates.push(l.join(r"Programs\Microsoft VS Code\Code.exe"));
                }
                if let Some(p) = pf {
                    candidates.push(p.join(r"Microsoft VS Code\Code.exe"));
                }
                if let Some(p) = pf86 {
                    candidates.push(p.join(r"Microsoft VS Code\Code.exe"));
                }
                if let Some(a) = appdata {
                    candidates.push(a.join(r"Microsoft\Windows\Start Menu\Programs\Visual Studio Code\Visual Studio Code.lnk"));
                }
            }
            "windsurf" => {
                if let Some(l) = local {
                    candidates.push(l.join(r"Programs\Windsurf\Windsurf.exe"));
                    candidates.push(l.join(r"Windsurf\Windsurf.exe"));
                }
                if let Some(p) = pf {
                    candidates.push(p.join(r"Windsurf\Windsurf.exe"));
                }
                if let Some(a) = appdata {
                    candidates.push(a.join(r"Microsoft\Windows\Start Menu\Programs\Windsurf\Windsurf.lnk"));
                    candidates.push(a.join(r"Microsoft\Windows\Start Menu\Programs\Windsurf.lnk"));
                }
            }
            "terminal" => {
                if let Some(l) = local {
                    candidates.push(l.join(r"Microsoft\WindowsApps\wt.exe"));
                }
            }
            _ => {}
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    pub fn spawn_monitor(app: AppHandle) {
        thread::Builder::new()
            .name("island-process-watch".into())
            .spawn(move || {
                let ag_dir = antigravity_dir();
                let own_pid = std::process::id();
                let mut prev_cpu: HashMap<u32, u64> = HashMap::new();
                let mut last_active_label: Option<&'static str> = None;
                let mut last_active_at: Option<Instant> = None;

                let init_procs = snapshot_processes();
                for p in &init_procs {
                    if p.name_lower == "language_server.exe"
                        || p.name_lower == "ollama.exe"
                        || p.name_lower == "ollama_llama_server.exe"
                        || p.name_lower == "llama-server.exe"
                        || is_cpu_checked_work_exe(&p.name_lower)
                    {
                        if let Some(c) = process_cpu_100ns(p.pid) {
                            prev_cpu.insert(p.pid, c);
                        }
                    }
                }

                loop {
                    // Strict low-RAM rule: never scan processes or files unless Antigravity is the selected tool.
                    if !crate::window::is_antigravity_tool_active() {
                        if last_active_label.is_some() {
                            last_active_label = None;
                            last_active_at = None;
                            let mon = app.state::<AntigravityMonitorState>();
                            let mut sig = mon.signals.lock().unwrap();
                            sig.is_running = false;
                            sig.read_now = false;
                            sig.run_now = false;
                            sig.active_cmd_pid = None;
                            sig.active_command = None;
                            sig.cached_cmdlines.clear();
                            drop(sig);
                            crate::activity::update_process_active(&app, None);
                        }
                        prev_cpu.clear();
                        thread::sleep(Duration::from_secs(3));
                        continue;
                    }

                    thread::sleep(POLL_INTERVAL);

                    let procs = snapshot_processes();
                    let mut next_cpu: HashMap<u32, u64> = HashMap::new();

                    let mut children_map: HashMap<u32, Vec<&ProcEntry>> = HashMap::new();
                    let mut ag_roots: Vec<u32> = Vec::new();
                    let mut ls_pids: Vec<u32> = Vec::new();
                    let mut ag_all_pids: HashSet<u32> = HashSet::new();
                    let mut ag_window_running = false;

                    for p in &procs {
                        children_map.entry(p.ppid).or_default().push(p);
                        if p.name_lower == "antigravity.exe" {
                            ag_window_running = true;
                            ag_roots.push(p.pid);
                            ag_all_pids.insert(p.pid);
                        } else if p.name_lower == "language_server.exe" {
                            ag_roots.push(p.pid);
                            ls_pids.push(p.pid);
                            ag_all_pids.insert(p.pid);
                        }
                    }

                    let mut queue = ag_roots;
                    let mut tree_descendants: Vec<&ProcEntry> = Vec::new();
                    while let Some(parent_pid) = queue.pop() {
                        if let Some(kids) = children_map.get(&parent_pid) {
                            for kid in kids {
                                if kid.pid == own_pid {
                                    continue;
                                }
                                if ag_all_pids.insert(kid.pid) {
                                    tree_descendants.push(kid);
                                    queue.push(kid.pid);
                                }
                            }
                        }
                    }

                    let mut detected: Option<&'static str> = None;
                    let mut read_now = false;
                    let mut run_now = false;
                    let mut top_cmd_proc: Option<(u32, String)> = None;

                    // 1A. Antigravity: local brain/conversation file write within ~4s.
                    if let Some(ref base) = ag_dir {
                        if !ag_all_pids.is_empty() && has_recent_antigravity_file_activity(base) {
                            detected = Some("Antigravity");
                            read_now = true;
                        }
                    }

                    // 1B. Antigravity: language_server.exe sustained CPU activity.
                    for pid in &ls_pids {
                        if let Some(cur) = process_cpu_100ns(*pid) {
                            if let Some(prev) = prev_cpu.get(pid) {
                                let delta_ms = cur.saturating_sub(*prev) / 10_000;
                                if delta_ms > 50 {
                                    detected = Some("Antigravity");
                                    read_now = true;
                                }
                            }
                            next_cpu.insert(*pid, cur);
                        }
                    }

                    // 1C. Antigravity: active work child processes in Antigravity's tree.
                    for kid in &tree_descendants {
                        if kid.name_lower == "antigravity.exe"
                            || kid.name_lower == "language_server.exe"
                            || kid.name_lower == "conhost.exe"
                            || kid.name_lower == "gemini-island.exe"
                        {
                            continue;
                        }
                        if kid.name_lower == "cmd.exe" {
                            let hosts_ag = children_map
                                .get(&kid.pid)
                                .map(|c| c.iter().any(|x| x.name_lower == "antigravity.exe"))
                                .unwrap_or(false);
                            if hosts_ag {
                                continue;
                            }
                        }

                        if is_always_active_work_exe(&kid.name_lower) {
                            detected = Some("Antigravity");
                            run_now = true;
                            if top_cmd_proc.is_none() {
                                top_cmd_proc = Some((kid.pid, kid.name_orig.clone()));
                            }
                        } else if is_cpu_checked_work_exe(&kid.name_lower) {
                            if let Some(cur) = process_cpu_100ns(kid.pid) {
                                if let Some(prev) = prev_cpu.get(&kid.pid) {
                                    let delta_ms = cur.saturating_sub(*prev) / 10_000;
                                    if delta_ms > 35 {
                                        detected = Some("Antigravity");
                                        run_now = true;
                                        if top_cmd_proc.is_none() {
                                            top_cmd_proc = Some((kid.pid, kid.name_orig.clone()));
                                        }
                                    }
                                }
                                next_cpu.insert(kid.pid, cur);
                            }
                        }
                    }

                    // 2. Fallback checks for Gemini CLI / local LLM runners when Antigravity isn't active.
                    if detected.is_none() {
                        for p in &procs {
                            match p.name_lower.as_str() {
                                "ollama.exe" | "ollama_llama_server.exe" => {
                                    if let Some(cur) = process_cpu_100ns(p.pid) {
                                        if let Some(prev) = prev_cpu.get(&p.pid) {
                                            if cur.saturating_sub(*prev) / 10_000 > 50 {
                                                detected = Some("Ollama");
                                            }
                                        }
                                        next_cpu.insert(p.pid, cur);
                                    }
                                }
                                "llama-server.exe" => {
                                    if let Some(cur) = process_cpu_100ns(p.pid) {
                                        if let Some(prev) = prev_cpu.get(&p.pid) {
                                            if cur.saturating_sub(*prev) / 10_000 > 50 {
                                                detected = Some("Llama Server");
                                            }
                                        }
                                        next_cpu.insert(p.pid, cur);
                                    }
                                }
                                "gemini.exe" => {
                                    if let Some(path) = process_image_path_lower(p.pid) {
                                        if !path.contains(r"\google\gemini\") {
                                            detected = Some("Gemini CLI");
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else {
                        for p in &procs {
                            if matches!(
                                p.name_lower.as_str(),
                                "ollama.exe" | "ollama_llama_server.exe" | "llama-server.exe"
                            ) {
                                if let Some(cur) = process_cpu_100ns(p.pid) {
                                    next_cpu.insert(p.pid, cur);
                                }
                            }
                        }
                    }

                    prev_cpu = next_cpu;

                    // Update Antigravity live signals & cache command line only once per PID
                    // (run expensive CIM query OUTSIDE the signals mutex so UI IPC never stalls).
                    let active_ag = detected == Some("Antigravity");
                    let mon = app.state::<AntigravityMonitorState>();
                    let pending_cmdline = if active_ag {
                        if let Some((pid, exe_name)) = top_cmd_proc.as_ref() {
                            let is_cached = mon
                                .signals
                                .lock()
                                .unwrap()
                                .cached_cmdlines
                                .contains_key(pid);
                            if is_cached {
                                None
                            } else {
                                Some((*pid, query_process_cmdline_friendly(*pid, exe_name)))
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let should_emit_ag_signal = {
                        let mut sig = mon.signals.lock().unwrap();
                        let prev_running = sig.is_running;
                        let prev_run = sig.run_now;
                        let prev_read = sig.read_now;
                        let prev_cmd_pid = sig.active_cmd_pid;

                        sig.antigravity_window_found = ag_window_running;

                        if active_ag {
                            last_active_label = Some("Antigravity");
                            last_active_at = Some(Instant::now());

                            if !prev_running {
                                sig.session_key = sig.session_key.wrapping_add(1);
                                sig.ever_read = false;
                                sig.ever_edit = false;
                                sig.ever_run = false;
                                sig.cached_cmdlines.clear();
                            }
                            sig.is_running = true;
                            sig.had_session = true;
                            sig.read_now = read_now;
                            sig.run_now = run_now;
                            if read_now {
                                sig.ever_read = true;
                            }
                            if run_now {
                                sig.ever_run = true;
                            }

                            if let Some((pid, friendly)) = pending_cmdline {
                                if sig.cached_cmdlines.len() >= 128 {
                                    sig.cached_cmdlines.clear();
                                }
                                sig.cached_cmdlines.insert(pid, friendly);
                            }

                            if let Some((pid, exe_name)) = top_cmd_proc {
                                sig.active_cmd_pid = Some(pid);
                                sig.active_command = Some(
                                    sig.cached_cmdlines
                                        .get(&pid)
                                        .cloned()
                                        .unwrap_or(exe_name),
                                );
                            } else {
                                sig.active_cmd_pid = None;
                                sig.active_command = None;
                            }
                        } else {
                            let within_grace = last_active_at
                                .map(|t| t.elapsed() < DEBOUNCE_GRACE)
                                .unwrap_or(false);
                            if !within_grace {
                                sig.is_running = false;
                                sig.read_now = false;
                                sig.run_now = false;
                                sig.active_cmd_pid = None;
                                sig.active_command = None;
                                sig.cached_cmdlines.clear();
                            }
                        }

                        prev_running != sig.is_running
                            || prev_run != sig.run_now
                            || prev_read != sig.read_now
                            || prev_cmd_pid != sig.active_cmd_pid
                    };

                    if should_emit_ag_signal {
                        let _ = app.emit("antigravity_signal", ());
                    }

                    if let Some(label) = detected {
                        last_active_label = Some(label);
                        last_active_at = Some(Instant::now());
                        crate::activity::update_process_active(&app, Some(label.to_string()));
                    } else {
                        let within_grace = last_active_at
                            .map(|t| t.elapsed() < DEBOUNCE_GRACE)
                            .unwrap_or(false);
                        if !within_grace && last_active_label.is_some() {
                            last_active_label = None;
                            last_active_at = None;
                            crate::activity::update_process_active(&app, None);
                        }
                    }
                }
            })
            .ok();
    }
}
