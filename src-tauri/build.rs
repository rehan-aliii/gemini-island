use std::process::Command;

fn parse_github_repo_slug(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/');
    let without_git = trimmed.strip_suffix(".git").unwrap_or(trimmed);

    let path = if let Some(rest) = without_git.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = without_git.strip_prefix("http://github.com/") {
        rest
    } else if let Some(rest) = without_git.strip_prefix("git@github.com:") {
        rest
    } else if let Some(rest) = without_git.strip_prefix("ssh://git@github.com/") {
        rest
    } else {
        return None;
    };

    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if owner.contains(' ') || repo.contains(' ') {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn detect_repo_slug() -> String {
    if let Ok(output) = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(slug) = parse_github_repo_slug(&stdout) {
                return slug;
            }
        }
    }
    "rehan-aliii/gemini-island".to_string()
}

fn main() {
    let repo_slug = detect_repo_slug();
    println!("cargo:rustc-env=GEMINI_ISLAND_REPO={repo_slug}");
    println!("cargo:rerun-if-changed=../.git/config");
    tauri_build::build()
}
