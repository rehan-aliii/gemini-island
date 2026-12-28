//! Lightweight, cached synced-lyrics lookup via LRCLIB (zero API keys, zero polling).
//! Invoked ONLY when the user views the Music tab and the active track changes.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub found: bool,
    pub synced: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricsResult {
    fn empty() -> Self {
        Self {
            found: false,
            synced: false,
            lines: Vec::new(),
        }
    }
}

pub struct LyricsCache {
    entries: Mutex<HashMap<String, LyricsResult>>,
}

impl Default for LyricsCache {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }
}

pub fn clear_cache(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(cache) = app.try_state::<LyricsCache>() {
        if let Ok(mut map) = cache.entries.lock() {
            if !map.is_empty() {
                map.clear();
                map.shrink_to_fit();
            }
        }
    }
}

#[derive(Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    // Format: mm:ss.xx or mm:ss.xxx
    let mut parts = tag.split(':');
    let mins: u64 = parts.next()?.trim().parse().ok()?;
    let secs_part = parts.next()?.trim();
    let mut sp = secs_part.split('.');
    let secs: u64 = sp.next()?.parse().ok()?;
    let frac_str = sp.next().unwrap_or("0");
    let ms: u64 = if frac_str.len() == 1 {
        frac_str.parse::<u64>().ok()? * 100
    } else if frac_str.len() == 2 {
        frac_str.parse::<u64>().ok()? * 10
    } else {
        frac_str.chars().take(3).collect::<String>().parse::<u64>().ok()?
    };
    let mins_ms = mins.saturating_mul(60_000);
    let secs_ms = secs.saturating_mul(1_000);
    Some(mins_ms.saturating_add(secs_ms).saturating_add(ms))
}

fn parse_synced_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end_idx) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..end_idx];
        let text = trimmed[end_idx + 1..].trim();
        if text.is_empty() {
            continue;
        }
        if let Some(time_ms) = parse_lrc_timestamp(tag) {
            out.push(LyricLine {
                time_ms,
                text: text.to_string(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

#[tauri::command]
pub async fn fetch_track_lyrics(
    title: String,
    artist: String,
    duration_secs: u64,
    cache: State<'_, LyricsCache>,
) -> Result<LyricsResult, String> {
    if crate::is_demo_mode() {
        return Ok(LyricsResult::empty());
    }
    let clean_title = title.trim().to_string();
    let clean_artist = artist.trim().to_string();
    if clean_title.is_empty() {
        return Ok(LyricsResult::empty());
    }

    let key = format!(
        "{}|{}",
        clean_title.to_ascii_lowercase(),
        clean_artist.to_ascii_lowercase()
    );
    {
        let map = cache.entries.lock().unwrap();
        if let Some(hit) = map.get(&key) {
            return Ok(hit.clone());
        }
    }

    let fetched = tauri::async_runtime::spawn_blocking(move || -> LyricsResult {
        let Ok(client) = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(4))
            .user_agent("gemini-island/0.1")
            .build()
        else {
            return LyricsResult::empty();
        };

        let mut params = vec![("track_name", clean_title.clone())];
        if !clean_artist.is_empty() {
            params.push(("artist_name", clean_artist.clone()));
        }
        if duration_secs > 0 {
            params.push(("duration", duration_secs.to_string()));
        }
        let Ok(url) = url::Url::parse_with_params("https://lrclib.net/api/get", params) else {
            return LyricsResult::empty();
        };

        let Ok(resp) = client.get(url).send() else {
            return LyricsResult::empty();
        };
        if !resp.status().is_success() {
            return LyricsResult::empty();
        }
        let Ok(data) = resp.json::<LrcLibResponse>() else {
            return LyricsResult::empty();
        };

        if let Some(synced) = data.synced_lyrics {
            let lines = parse_synced_lrc(&synced);
            if !lines.is_empty() {
                return LyricsResult {
                    found: true,
                    synced: true,
                    lines,
                };
            }
        }
        if let Some(plain) = data.plain_lyrics {
            let lines: Vec<LyricLine> = plain
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .enumerate()
                .map(|(i, text)| LyricLine {
                    time_ms: (i as u64) * 4000,
                    text: text.to_string(),
                })
                .collect();
            if !lines.is_empty() {
                return LyricsResult {
                    found: true,
                    synced: false,
                    lines,
                };
            }
        }
        LyricsResult::empty()
    })
    .await
    .unwrap_or_else(|_| LyricsResult::empty());

    {
        let mut map = cache.entries.lock().unwrap();
        if map.len() > 24 {
            map.clear();
        }
        map.insert(key, fetched.clone());
    }

    Ok(fetched)
}
