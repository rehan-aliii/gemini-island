//! Instant Phone Transfer — ephemeral zero-cloud local HTTP server + offline SVG QR generator.
//!
//! Spawns ONLY when the user triggers a transfer (0 MB RAM, 0 open ports when idle).
//! Streams files directly from disk in 64 KB chunks so even large files stay far below
//! the app's idle memory budget, and shuts itself down automatically after 90 seconds
//! of inactivity, on completion grace timeout, on Close/Done, or on app exit.

use crate::gmail::guess_mime_type;
use crate::study::read_clipboard_text_native;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub const TRANSFER_TIMEOUT_SECS: u64 = 90;
const COMPLETE_GRACE_SECS: u64 = 15;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_REQUEST_HEAD_BYTES: usize = 16 * 1024;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct PhoneTransferState {
    active: Mutex<Option<ActiveServer>>,
}

struct ActiveServer {
    session_id: u64,
    shutdown: Arc<AtomicBool>,
    port: u16,
}

impl ActiveServer {
    fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Unblock any pending accept() immediately on loopback.
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_millis(120),
        );
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneTransferSession {
    pub session_id: u64,
    pub kind: String, // "file" | "files" | "url" | "text"
    pub title: String,
    pub subtitle: String,
    pub url: String,
    pub qr_svg: String,
    pub lan_ip: String,
    pub port: u16,
    pub expires_in_secs: u64,
    pub file_count: usize,
    pub total_bytes: u64,
    pub preview_text: Option<String>,
    pub demo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneTransferStatusPayload {
    pub session_id: u64,
    pub state: String, // "ready" | "connected" | "completed" | "expired" | "closed" | "error"
    pub downloaded_count: usize,
    pub total_count: usize,
    pub message: String,
}

#[derive(Clone)]
struct RegisteredFile {
    path: PathBuf,
    name: String,
    mime: &'static str,
    size_bytes: u64,
    encoded_name: String,
    ascii_name: String,
}

#[derive(Clone)]
enum TransferPayload {
    SingleFile(RegisteredFile),
    MultiFile(Vec<RegisteredFile>),
    Snippet { text: String, is_url: bool },
}

/// Immediately stops any active ephemeral HTTP server (safe to call on exit or idle).
pub fn shutdown_active_server(app: &AppHandle) {
    if let Some(state) = app.try_state::<PhoneTransferState>() {
        let prev = state.active.lock().unwrap().take();
        if let Some(server) = prev {
            server.stop();
        }
    }
}

#[tauri::command]
pub fn stop_phone_transfer(state: State<'_, PhoneTransferState>, app: AppHandle) {
    let prev = state.active.lock().unwrap().take();
    if let Some(server) = prev {
        server.stop();
        emit_status(
            &app,
            server.session_id,
            "closed",
            0,
            0,
            "Transfer closed".to_string(),
        );
    }
}

#[tauri::command]
pub fn pick_transfer_files() -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let script = r#"
Add-Type -AssemblyName System.Windows.Forms | Out-Null
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Choose file(s) to send to your phone'
$dlg.Multiselect = $true
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    foreach ($f in $dlg.FileNames) {
        Write-Output $f
    }
}
"#;
        let Ok(output) = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-STA",
                "-WindowStyle",
                "Hidden",
                "-Command",
                script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return Vec::new();
        };

        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && Path::new(l).is_file())
            .collect()
    }

    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

#[tauri::command]
pub fn start_phone_transfer_files(
    paths: Vec<String>,
    state: State<'_, PhoneTransferState>,
    app: AppHandle,
) -> Result<PhoneTransferSession, String> {
    let mut files = Vec::new();
    let mut total_bytes = 0u64;

    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        let meta = fs::metadata(&path)
            .map_err(|_| format!("Couldn't access {}", file_name_fallback(&path)))?;
        if !meta.is_file() {
            continue;
        }
        let name = file_name_fallback(&path);
        let size_bytes = meta.len();
        total_bytes = total_bytes.saturating_add(size_bytes);
        files.push(RegisteredFile {
            mime: guess_mime_type(&path),
            encoded_name: encode_path_segment(&name),
            ascii_name: sanitize_ascii_filename(&name),
            name,
            path,
            size_bytes,
        });
    }

    if files.is_empty() {
        return Err("Select at least one valid file to send.".to_string());
    }

    if crate::is_demo_mode() {
        let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let demo_ip = "192.168.1.42";
        let demo_port = 54321u16;
        let first = &files[0];
        let url = if files.len() == 1 {
            format!("http://{demo_ip}:{demo_port}/demo/{}", first.encoded_name)
        } else {
            format!("http://{demo_ip}:{demo_port}/demo/files")
        };
        let qr_svg = render_qr_svg(&url)?;
        return Ok(PhoneTransferSession {
            session_id,
            kind: if files.len() == 1 { "file" } else { "files" }.to_string(),
            title: if files.len() == 1 {
                first.name.clone()
            } else {
                format!("{} files", files.len())
            },
            subtitle: format_bytes(total_bytes),
            url,
            qr_svg,
            lan_ip: demo_ip.to_string(),
            port: demo_port,
            expires_in_secs: TRANSFER_TIMEOUT_SECS,
            file_count: files.len(),
            total_bytes,
            preview_text: None,
            demo: true,
        });
    }

    let (kind, title, payload, path_suffix) = if files.len() == 1 {
        let f = files.remove(0);
        let suffix = f.encoded_name.clone();
        let name = f.name.clone();
        ("file", name, TransferPayload::SingleFile(f), suffix)
    } else {
        let title = format!("{} files", files.len());
        (
            "files",
            title,
            TransferPayload::MultiFile(files.clone()),
            "files".to_string(),
        )
    };

    let file_count = match &payload {
        TransferPayload::SingleFile(_) => 1,
        TransferPayload::MultiFile(list) => list.len(),
        TransferPayload::Snippet { .. } => 1,
    };

    start_server_with_payload(
        app,
        state,
        payload,
        kind.to_string(),
        title,
        format_bytes(total_bytes),
        path_suffix,
        file_count,
        total_bytes,
        None,
    )
}

#[tauri::command]
pub fn start_phone_transfer_text(
    text: String,
    state: State<'_, PhoneTransferState>,
    app: AppHandle,
) -> Result<PhoneTransferSession, String> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err("Clipboard or text snippet is empty.".to_string());
    }
    let is_url = is_http_url(&trimmed);
    let kind = if is_url { "url" } else { "text" };
    let title = if is_url {
        short_url_label(&trimmed)
    } else {
        "Clipboard snippet".to_string()
    };
    let subtitle = if is_url {
        "Link ready to open or copy".to_string()
    } else {
        let chars = trimmed.chars().count();
        format!("{chars} char{}", if chars == 1 { "" } else { "s" })
    };
    let preview = Some(truncate_chars(&trimmed, 120));

    if crate::is_demo_mode() {
        let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let url = if is_url {
            trimmed.clone()
        } else {
            "http://192.168.1.42:54321/demo/snippet".to_string()
        };
        let qr_svg = render_qr_svg(&url)?;
        return Ok(PhoneTransferSession {
            session_id,
            kind: kind.to_string(),
            title,
            subtitle,
            url,
            qr_svg,
            lan_ip: "192.168.1.42".to_string(),
            port: 54321,
            expires_in_secs: TRANSFER_TIMEOUT_SECS,
            file_count: 1,
            total_bytes: trimmed.len() as u64,
            preview_text: preview,
            demo: true,
        });
    }

    start_server_with_payload(
        app,
        state,
        TransferPayload::Snippet {
            text: trimmed,
            is_url,
        },
        kind.to_string(),
        title,
        subtitle,
        "snippet".to_string(),
        1,
        0,
        preview,
    )
}

#[tauri::command]
pub fn start_phone_transfer_clipboard(
    state: State<'_, PhoneTransferState>,
    app: AppHandle,
) -> Result<PhoneTransferSession, String> {
    if crate::is_demo_mode() {
        return start_phone_transfer_text(
            "https://github.com/rehan/gemini-island".to_string(),
            state,
            app,
        );
    }
    let text = read_clipboard_text_native()?;
    start_phone_transfer_text(text, state, app)
}

#[allow(clippy::too_many_arguments)]
fn start_server_with_payload(
    app: AppHandle,
    state: State<'_, PhoneTransferState>,
    payload: TransferPayload,
    kind: String,
    title: String,
    subtitle: String,
    path_suffix: String,
    file_count: usize,
    total_bytes: u64,
    preview_text: Option<String>,
) -> Result<PhoneTransferSession, String> {
    // Stop any previous server immediately so only one ephemeral port is ever open.
    if let Some(prev) = state.active.lock().unwrap().take() {
        prev.stop();
    }

    let lan_ip = detect_lan_ipv4().ok_or_else(|| {
        "Couldn't detect a local Wi-Fi/LAN IP address. Connect to Wi-Fi and try again.".to_string()
    })?;

    let token = generate_session_token()?;
    let listener = TcpListener::bind("0.0.0.0:0")
        .map_err(|e| format!("Failed to start local transfer server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to read local transfer port: {e}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to configure transfer socket: {e}"))?;

    let url = format!("http://{lan_ip}:{port}/{token}/{path_suffix}");
    let qr_svg = render_qr_svg(&url)?;

    let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_bg = Arc::clone(&shutdown);
    let app_bg = app.clone();
    let token_bg = token.clone();
    let total_count = file_count;

    *state.active.lock().unwrap() = Some(ActiveServer {
        session_id,
        shutdown: Arc::clone(&shutdown),
        port,
    });

    thread::Builder::new()
        .name(format!("phone-transfer-{session_id}"))
        .spawn(move || {
            run_server_loop(
                listener,
                app_bg,
                session_id,
                token_bg,
                payload,
                total_count,
                shutdown_bg,
            );
        })
        .map_err(|e| {
            *state.active.lock().unwrap() = None;
            format!("Failed to launch transfer thread: {e}")
        })?;

    Ok(PhoneTransferSession {
        session_id,
        kind,
        title,
        subtitle,
        url,
        qr_svg,
        lan_ip: lan_ip.to_string(),
        port,
        expires_in_secs: TRANSFER_TIMEOUT_SECS,
        file_count,
        total_bytes,
        preview_text,
        demo: false,
    })
}

fn run_server_loop(
    listener: TcpListener,
    app: AppHandle,
    session_id: u64,
    token: String,
    payload: TransferPayload,
    total_count: usize,
    shutdown: Arc<AtomicBool>,
) {
    let started_at = Instant::now();
    let timeout = Duration::from_secs(TRANSFER_TIMEOUT_SECS);
    let mut completed_deadline: Option<Instant> = None;
    let mut downloaded_indices: HashSet<usize> = HashSet::new();
    let mut completed_emitted = false;
    let mut expired = false;

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        if let Some(deadline) = completed_deadline {
            if now >= deadline {
                break;
            }
        } else if now.duration_since(started_at) >= timeout {
            expired = true;
            break;
        }

        match listener.accept() {
            Ok((stream, _addr)) => {
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

                let outcome = handle_client(
                    stream,
                    &token,
                    &payload,
                    &app,
                    session_id,
                    total_count,
                );

                if let Some(idx) = outcome {
                    downloaded_indices.insert(idx);
                    let count = downloaded_indices.len();
                    if count >= total_count || matches!(payload, TransferPayload::SingleFile(_) | TransferPayload::Snippet { .. }) {
                        if !completed_emitted {
                            completed_emitted = true;
                            completed_deadline =
                                Some(Instant::now() + Duration::from_secs(COMPLETE_GRACE_SECS));
                            let msg = match &payload {
                                TransferPayload::SingleFile(_) => "Sent to phone ✓".to_string(),
                                TransferPayload::MultiFile(list) => {
                                    format!("{} of {} sent ✓", count, list.len())
                                }
                                TransferPayload::Snippet { is_url: true, .. } => {
                                    "Link opened on phone ✓".to_string()
                                }
                                TransferPayload::Snippet { is_url: false, .. } => {
                                    "Sent to phone ✓".to_string()
                                }
                            };
                            emit_status(&app, session_id, "completed", count, total_count, msg);
                        }
                    } else {
                        emit_status(
                            &app,
                            session_id,
                            "connected",
                            count,
                            total_count,
                            format!("{count}/{total_count} downloaded"),
                        );
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(110));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(110));
            }
        }
    }

    // Clear our active slot only if we are still the current session.
    if let Some(state) = app.try_state::<PhoneTransferState>() {
        let mut guard = state.active.lock().unwrap();
        if guard.as_ref().map(|s| s.session_id) == Some(session_id) {
            guard.take();
        }
    }

    if expired && !completed_emitted && !shutdown.load(Ordering::SeqCst) {
        emit_status(
            &app,
            session_id,
            "expired",
            downloaded_indices.len(),
            total_count,
            "Transfer link expired".to_string(),
        );
    }
}

/// Returns `Some(item_index)` when a real content GET finished streaming cleanly.
fn handle_client(
    mut stream: TcpStream,
    token: &str,
    payload: &TransferPayload,
    app: &AppHandle,
    session_id: u64,
    total_count: usize,
) -> Option<usize> {
    let req_line = read_request_line(&mut stream)?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?;
    let raw_target = parts.next()?;

    if method != "GET" && method != "HEAD" {
        let _ = write_simple_response(&mut stream, "405 Method Not Allowed", "text/plain", b"Method Not Allowed");
        return None;
    }

    let path_only = raw_target.split('?').next().unwrap_or(raw_target);
    if path_only == "/favicon.ico" {
        let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        return None;
    }

    if path_only.contains("..") {
        let _ = write_simple_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return None;
    }

    let prefix = format!("/{token}");
    if path_only != prefix && !path_only.starts_with(&format!("{prefix}/")) {
        let _ = write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        return None;
    }

    let subpath = path_only
        .strip_prefix(&prefix)
        .unwrap_or("")
        .trim_start_matches('/');
    let is_head = method == "HEAD";

    match payload {
        TransferPayload::SingleFile(file) => {
            if !is_head {
                emit_status(
                    app,
                    session_id,
                    "connected",
                    0,
                    total_count,
                    "Phone connected · sending...".to_string(),
                );
            }
            if stream_file(&mut stream, file, is_head).is_ok() && !is_head {
                Some(0)
            } else {
                None
            }
        }
        TransferPayload::MultiFile(files) => {
            if subpath.is_empty() || subpath == "files" {
                let html = build_multi_file_html(token, files);
                let _ = write_html_response(&mut stream, html.as_bytes(), is_head);
                return None;
            }
            let idx_str = subpath.split('/').next().unwrap_or("");
            let Ok(idx) = idx_str.parse::<usize>() else {
                let _ = write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
                return None;
            };
            let Some(file) = files.get(idx) else {
                let _ = write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
                return None;
            };
            if !is_head {
                emit_status(
                    app,
                    session_id,
                    "connected",
                    0,
                    total_count,
                    format!("Sending {}...", file.name),
                );
            }
            if stream_file(&mut stream, file, is_head).is_ok() && !is_head {
                Some(idx)
            } else {
                None
            }
        }
        TransferPayload::Snippet { text, is_url } => {
            let html = build_snippet_html(text, *is_url);
            let ok = write_html_response(&mut stream, html.as_bytes(), is_head).is_ok();
            if ok && !is_head {
                Some(0)
            } else {
                None
            }
        }
    }
}

fn read_request_line(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_REQUEST_HEAD_BYTES {
            break;
        }
    }
    let text = std::str::from_utf8(&buf).ok()?;
    text.lines().next().map(|s| s.trim().to_string())
}

fn stream_file(stream: &mut TcpStream, reg: &RegisteredFile, is_head: bool) -> std::io::Result<()> {
    let mut file = File::open(&reg.path)?;
    let size = file.metadata()?.len();

    let header = format!(
        "HTTP/1.1 200 OK\r\n\
Content-Type: {mime}\r\n\
Content-Length: {size}\r\n\
Content-Disposition: attachment; filename=\"{ascii}\"; filename*=UTF-8''{enc}\r\n\
Cache-Control: no-store\r\n\
X-Content-Type-Options: nosniff\r\n\
Connection: close\r\n\r\n",
        mime = reg.mime,
        size = size,
        ascii = reg.ascii_name,
        enc = reg.encoded_name,
    );
    stream.write_all(header.as_bytes())?;

    if !is_head {
        let mut buf = [0u8; STREAM_CHUNK_BYTES];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            stream.write_all(&buf[..n])?;
        }
    }
    stream.flush()
}

fn write_html_response(stream: &mut TcpStream, body: &[u8], is_head: bool) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 200 OK\r\n\
Content-Type: text/html; charset=utf-8\r\n\
Content-Length: {}\r\n\
Cache-Control: no-store\r\n\
Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !is_head {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn write_simple_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
Content-Type: {content_type}; charset=utf-8\r\n\
Content-Length: {}\r\n\
Cache-Control: no-store\r\n\
Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn build_snippet_html(text: &str, is_url: bool) -> String {
    let escaped = html_escape(text);
    let open_btn = if is_url {
        format!(
            r#"<a class="btn primary" href="{escaped}" rel="noopener noreferrer">Open link</a>"#
        )
    } else {
        String::new()
    };
    let heading = if is_url { "Link from PC" } else { "Text from PC" };
    let copy_class = if is_url { "btn secondary" } else { "btn primary" };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{heading}</title>
<style>
  *{{box-sizing:border-box}}
  body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#0b0d12;color:#f5f7fb;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}}
  .card{{width:100%;max-width:440px;background:rgba(255,255,255,0.06);border:1px solid rgba(255,255,255,0.14);border-radius:22px;padding:22px;box-shadow:0 18px 42px rgba(0,0,0,0.45)}}
  .label{{font-size:12px;font-weight:600;letter-spacing:.03em;text-transform:uppercase;color:rgba(255,255,255,0.52);margin-bottom:10px}}
  .box{{width:100%;background:rgba(0,0,0,0.32);border:1px solid rgba(255,255,255,0.10);border-radius:14px;padding:14px;font-size:15px;line-height:1.45;color:#fff;white-space:pre-wrap;word-break:break-word;max-height:52vh;overflow:auto}}
  .actions{{display:flex;gap:10px;margin-top:16px}}
  .btn{{flex:1;appearance:none;border:0;border-radius:999px;padding:13px 16px;font-size:15px;font-weight:600;text-align:center;text-decoration:none;cursor:pointer}}
  .primary{{background:#fff;color:#0b0d12}}
  .secondary{{background:rgba(255,255,255,0.12);color:#fff;border:1px solid rgba(255,255,255,0.16)}}
  .note{{margin-top:12px;font-size:12px;color:rgba(255,255,255,0.42);text-align:center}}
</style>
</head>
<body>
  <div class="card">
    <div class="label">{heading}</div>
    <div class="box" id="snippet">{escaped}</div>
    <div class="actions">
      {open_btn}
      <button class="{copy_class}" id="copyBtn" type="button">Copy</button>
    </div>
    <div class="note">Gemini Island · Local Wi-Fi transfer</div>
  </div>
<script>
  const btn = document.getElementById('copyBtn');
  const txt = document.getElementById('snippet').textContent || '';
  btn.addEventListener('click', async () => {{
    let ok = false;
    if (navigator.clipboard && window.isSecureContext) {{
      try {{ await navigator.clipboard.writeText(txt); ok = true; }} catch (_) {{}}
    }}
    if (!ok) {{
      const ta = document.createElement('textarea');
      ta.value = txt;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.focus(); ta.select();
      try {{ ok = document.execCommand('copy'); }} catch (_) {{}}
      ta.remove();
    }}
    btn.textContent = ok ? 'Copied ✓' : 'Select text above';
    setTimeout(() => {{ btn.textContent = 'Copy'; }}, 2000);
  }});
</script>
</body>
</html>"#
    )
}

fn build_multi_file_html(token: &str, files: &[RegisteredFile]) -> String {
    let mut rows = String::new();
    for (idx, f) in files.iter().enumerate() {
        let name = html_escape(&f.name);
        let size = format_bytes(f.size_bytes);
        let href = format!("/{token}/{idx}/{}", f.encoded_name);
        rows.push_str(&format!(
            r#"<a class="row" href="{href}" download>
  <div class="meta">
    <div class="name">{name}</div>
    <div class="size">{size}</div>
  </div>
  <span class="dl">Save</span>
</a>"#
        ));
    }

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Files from PC</title>
<style>
  *{{box-sizing:border-box}}
  body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#0b0d12;color:#f5f7fb;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}}
  .card{{width:100%;max-width:440px;background:rgba(255,255,255,0.06);border:1px solid rgba(255,255,255,0.14);border-radius:22px;padding:22px;box-shadow:0 18px 42px rgba(0,0,0,0.45)}}
  .label{{font-size:12px;font-weight:600;letter-spacing:.03em;text-transform:uppercase;color:rgba(255,255,255,0.52);margin-bottom:14px}}
  .list{{display:flex;flex-direction:column;gap:10px}}
  .row{{display:flex;align-items:center;justify-content:space-between;gap:12px;text-decoration:none;color:#fff;background:rgba(0,0,0,0.28);border:1px solid rgba(255,255,255,0.10);border-radius:14px;padding:12px 14px}}
  .meta{{min-width:0;flex:1}}
  .name{{font-size:14px;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
  .size{{font-size:12px;color:rgba(255,255,255,0.52);margin-top:2px}}
  .dl{{background:#fff;color:#0b0d12;font-size:12px;font-weight:700;padding:7px 14px;border-radius:999px;flex-shrink:0}}
  .note{{margin-top:14px;font-size:12px;color:rgba(255,255,255,0.42);text-align:center}}
</style>
</head>
<body>
  <div class="card">
    <div class="label">{} files from PC</div>
    <div class="list">{rows}</div>
    <div class="note">Gemini Island · Local Wi-Fi transfer</div>
  </div>
</body>
</html>"#,
        files.len()
    )
}

fn emit_status(
    app: &AppHandle,
    session_id: u64,
    state: &str,
    downloaded_count: usize,
    total_count: usize,
    message: String,
) {
    let _ = app.emit(
        "phone_transfer_status",
        PhoneTransferStatusPayload {
            session_id,
            state: state.to_string(),
            downloaded_count,
            total_count,
            message,
        },
    );
}

/// Reliably detects the PC's real local LAN/Wi-Fi IPv4 address via UDP route lookup,
/// avoiding loopback (`127.0.0.1`), unspecified, and link-local virtual addresses.
fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let probes = [
        "8.8.8.8:80",
        "1.1.1.1:80",
        "192.168.1.1:80",
        "192.168.0.1:80",
        "10.0.0.1:80",
        "172.20.10.1:80",
        "192.168.43.1:80",
    ];
    for target in probes {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if sock.connect(target).is_err() {
            continue;
        }
        if let Ok(local) = sock.local_addr() {
            if let IpAddr::V4(ip) = local.ip() {
                if !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() {
                    return Some(ip);
                }
            }
        }
    }
    None
}

fn generate_session_token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("Failed to generate secure session token: {e}"))?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

/// Renders a crisp, 100%-offline vector SVG QR code with a clean 2-module quiet zone.
fn render_qr_svg(content: &str) -> Result<String, String> {
    let qr = QrCode::encode_text(content, QrCodeEcc::Medium)
        .map_err(|e| format!("Failed to generate QR code: {e}"))?;
    let border: i32 = 2;
    let size = qr.size();
    let total = size + border * 2;
    let mut path = String::with_capacity((size * size) as usize * 3);

    for y in 0..size {
        let mut x = 0;
        while x < size {
            if qr.get_module(x, y) {
                let start_x = x;
                while x < size && qr.get_module(x, y) {
                    x += 1;
                }
                let width = x - start_x;
                path.push_str(&format!(
                    "M{},{}h{}v1h-{}z",
                    start_x + border,
                    y + border,
                    width,
                    width
                ));
            } else {
                x += 1;
            }
        }
    }

    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}" shape-rendering="crispEdges" role="img" aria-label="QR Code"><rect width="{total}" height="{total}" fill="#FFFFFF"/><path d="{path}" fill="#0B0D12"/></svg>"##
    ))
}

fn file_name_fallback(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("file")
        .to_string()
}

fn sanitize_ascii_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii()
            && !ch.is_ascii_control()
            && ch != '"'
            && ch != '\\'
            && ch != '/'
            && ch != ';'
        {
            out.push(ch);
        } else if ch == ' ' {
            out.push(' ');
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed.to_string()
    }
}

fn encode_path_segment(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn is_http_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && !s.contains(char::is_whitespace)
}

fn short_url_label(s: &str) -> String {
    if let Ok(parsed) = url::Url::parse(s) {
        if let Some(host) = parsed.host_str() {
            let clean = host.strip_prefix("www.").unwrap_or(host);
            return truncate_chars(clean, 32);
        }
    }
    truncate_chars(s, 32)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return if kb < 10.0 {
            format!("{kb:.1} KB")
        } else {
            format!("{:.0} KB", kb)
        };
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.2} GB", mb / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_unique_hex_token() {
        let a = generate_session_token().unwrap();
        let b = generate_session_token().unwrap();
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn renders_offline_svg_qr() {
        let svg = render_qr_svg("http://192.168.1.42:54321/abc123/test.pdf").unwrap();
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("fill=\"#FFFFFF\""));
        assert!(svg.contains("fill=\"#0B0D12\""));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn escapes_snippet_html() {
        let html = build_snippet_html("<script>alert('x')</script>", false);
        assert!(html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert"));
    }

    #[test]
    fn encodes_and_sanitizes_filenames() {
        assert_eq!(encode_path_segment("My File (1).pdf"), "My%20File%20%281%29.pdf");
        assert_eq!(sanitize_ascii_filename("a\"b/c\\d;e.txt"), "a_b_c_d_e.txt");
    }

    #[test]
    fn streams_file_over_loopback_http() {
        let temp_path = std::env::temp_dir().join("gemini_island_transfer_test.bin");
        let payload_bytes: Vec<u8> = (0..150_000).map(|i| (i % 251) as u8).collect();
        fs::write(&temp_path, &payload_bytes).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let reg = RegisteredFile {
            path: temp_path.clone(),
            name: "test payload.bin".to_string(),
            mime: "application/octet-stream",
            size_bytes: payload_bytes.len() as u64,
            encoded_name: encode_path_segment("test payload.bin"),
            ascii_name: sanitize_ascii_filename("test payload.bin"),
        };

        let server_thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request_line(&mut stream);
            stream_file(&mut stream, &reg, false).unwrap();
        });

        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client
            .write_all(b"GET /tok/test%20payload.bin HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = Vec::new();
        client.read_to_end(&mut resp).unwrap();
        server_thread.join().unwrap();
        let _ = fs::remove_file(&temp_path);

        let split = resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP header separator");
        let head = std::str::from_utf8(&resp[..split]).unwrap();
        let body = &resp[split + 4..];

        assert!(head.contains("HTTP/1.1 200 OK"));
        assert!(head.contains("Content-Disposition: attachment; filename=\"test payload.bin\""));
        assert!(head.contains(&format!("Content-Length: {}", payload_bytes.len())));
        assert_eq!(body, payload_bytes.as_slice());
    }

    #[test]
    fn detects_non_loopback_lan_ip_when_online() {
        if let Some(ip) = detect_lan_ipv4() {
            assert!(!ip.is_loopback());
            assert!(!ip.is_unspecified());
            assert!(!ip.is_link_local());
        }
    }
}
