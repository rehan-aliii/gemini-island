//! Instant Phone Transfer — ephemeral zero-cloud local HTTP server + offline SVG QR generator.
//!
//! Spawns ONLY when the user triggers a transfer (0 MB RAM, 0 open ports when idle).
//! Streams files directly from disk in 64 KB chunks so even large files stay far below
//! the app's idle memory budget, and shuts itself down automatically after 90 seconds
//! of inactivity, on completion grace timeout, on Close/Done, or on app exit.

use crate::gmail::guess_mime_type;
use crate::study::{copy_text_native, read_clipboard_text_native};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub const TRANSFER_TIMEOUT_SECS: u64 = 90;
pub const RECEIVE_TIMEOUT_SECS: u64 = 120;
const COMPLETE_GRACE_SECS: u64 = 15;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_REQUEST_HEAD_BYTES: usize = 16 * 1024;
const MAX_PART_HEAD_BYTES: usize = 16 * 1024;
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_CONCURRENT_UPLOADS: usize = 4;
const MAX_CONCURRENT_CONNS: usize = 16;
const MAX_UPLOAD_FILE_BYTES: u64 = 500 * 1024 * 1024; // 500 MB per file
const MAX_SESSION_UPLOAD_BYTES: u64 = 1024 * 1024 * 1024; // 1 GB per session
const MAX_UPLOAD_FILES: usize = 50;
const HEADER_READ_DEADLINE: Duration = Duration::from_secs(10);

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct PhoneTransferState {
    active: Mutex<Option<ActiveServer>>,
}

struct ActiveServer {
    session_id: u64,
    shutdown: Arc<AtomicBool>,
    bind_ip: Ipv4Addr,
    port: u16,
}

impl ActiveServer {
    fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Unblock any pending accept() immediately on the bound interface.
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from((self.bind_ip, self.port)),
            Duration::from_millis(120),
        );
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneTransferSession {
    pub session_id: u64,
    pub kind: String, // "file" | "files" | "url" | "text" | "receive"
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceivedFileInfo {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub mime_type: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneTransferReceivedPayload {
    pub session_id: u64,
    pub kind: String, // "files" | "text"
    pub files: Vec<ReceivedFileInfo>,
    pub text: Option<String>,
    pub is_url: bool,
}

/// Returns `%TEMP%\gemini-island-received\`.
pub fn receive_dir() -> PathBuf {
    std::env::temp_dir().join("gemini-island-received")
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
    if crate::is_demo_mode() {
        let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let demo_ip = "192.168.1.42";
        let demo_port = 54321u16;
        let first_name = paths
            .first()
            .map(|p| file_name_fallback(Path::new(p.trim())))
            .unwrap_or_else(|| "demo-file.pdf".to_string());
        let count = paths.iter().filter(|p| !p.trim().is_empty()).count().max(1);
        let url = if count == 1 {
            format!("http://{demo_ip}:{demo_port}/demo/{}", encode_path_segment(&first_name))
        } else {
            format!("http://{demo_ip}:{demo_port}/demo/files")
        };
        let qr_svg = render_qr_svg(&url)?;
        return Ok(PhoneTransferSession {
            session_id,
            kind: if count == 1 { "file" } else { "files" }.to_string(),
            title: if count == 1 { first_name } else { format!("{count} files") },
            subtitle: "Demo preview".to_string(),
            url,
            qr_svg,
            lan_ip: demo_ip.to_string(),
            port: demo_port,
            expires_in_secs: TRANSFER_TIMEOUT_SECS,
            file_count: count,
            total_bytes: 0,
            preview_text: None,
            demo: true,
        });
    }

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

#[tauri::command]
pub fn start_phone_receive(
    state: State<'_, PhoneTransferState>,
    app: AppHandle,
) -> Result<PhoneTransferSession, String> {
    if crate::is_demo_mode() {
        let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let demo_ip = "192.168.1.42";
        let demo_port = 54321u16;
        let url = format!("http://{demo_ip}:{demo_port}/demo/receive");
        let qr_svg = render_qr_svg(&url)?;
        return Ok(PhoneTransferSession {
            session_id,
            kind: "receive".to_string(),
            title: "Receive from Phone".to_string(),
            subtitle: "Waiting for phone...".to_string(),
            url,
            qr_svg,
            lan_ip: demo_ip.to_string(),
            port: demo_port,
            expires_in_secs: RECEIVE_TIMEOUT_SECS,
            file_count: 0,
            total_bytes: 0,
            preview_text: None,
            demo: true,
        });
    }

    // Stop any previous server immediately so only one ephemeral port is ever open.
    if let Some(prev) = state.active.lock().unwrap().take() {
        prev.stop();
    }

    let lan_ip = detect_lan_ipv4().ok_or_else(|| {
        "Couldn't detect a local Wi-Fi/LAN IP address. Connect to Wi-Fi and try again.".to_string()
    })?;

    let token = generate_session_token()?;
    let (listener, bind_ip) = bind_lan_ephemeral(lan_ip)
        .map_err(|e| format!("Failed to start local receive server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to read local receive port: {e}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to configure receive socket: {e}"))?;

    let url = format!("http://{lan_ip}:{port}/{token}/receive");
    let qr_svg = render_qr_svg(&url)?;

    let session_id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_bg = Arc::clone(&shutdown);
    let app_bg = app.clone();
    let token_bg = token.clone();
    let dest_dir = receive_dir();

    *state.active.lock().unwrap() = Some(ActiveServer {
        session_id,
        shutdown: Arc::clone(&shutdown),
        bind_ip,
        port,
    });

    thread::Builder::new()
        .name(format!("phone-receive-{session_id}"))
        .spawn(move || {
            let emitter = Arc::new(TauriReceiveEmitter {
                app: app_bg.clone(),
                session_id,
            });
            run_receive_server_loop(
                listener,
                token_bg,
                dest_dir,
                Duration::from_secs(RECEIVE_TIMEOUT_SECS),
                shutdown_bg,
                emitter,
            );

            // Clear our active slot only if we are still the current session.
            if let Some(state) = app_bg.try_state::<PhoneTransferState>() {
                let mut guard = state.active.lock().unwrap();
                if guard.as_ref().map(|s| s.session_id) == Some(session_id) {
                    guard.take();
                }
            }
        })
        .map_err(|e| {
            *state.active.lock().unwrap() = None;
            format!("Failed to launch receive thread: {e}")
        })?;

    Ok(PhoneTransferSession {
        session_id,
        kind: "receive".to_string(),
        title: "Receive from Phone".to_string(),
        subtitle: "Waiting for phone...".to_string(),
        url,
        qr_svg,
        lan_ip: lan_ip.to_string(),
        port,
        expires_in_secs: RECEIVE_TIMEOUT_SECS,
        file_count: 0,
        total_bytes: 0,
        preview_text: None,
        demo: false,
    })
}

fn bind_lan_ephemeral(lan_ip: Ipv4Addr) -> std::io::Result<(TcpListener, Ipv4Addr)> {
    match TcpListener::bind((lan_ip, 0)) {
        Ok(l) => Ok((l, lan_ip)),
        Err(_) => Ok((TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?, Ipv4Addr::LOCALHOST)),
    }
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
    let (listener, bind_ip) = bind_lan_ephemeral(lan_ip)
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
        bind_ip,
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

    let Some(subpath) = validate_session_token(path_only, token) else {
        let _ = write_simple_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return None;
    };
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
    let deadline = Instant::now() + HEADER_READ_DEADLINE;
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    loop {
        if Instant::now() >= deadline {
            return None;
        }
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_REQUEST_HEAD_BYTES {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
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
Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'\r\n\
X-Frame-Options: DENY\r\n\
X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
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
X-Frame-Options: DENY\r\n\
X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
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

// ============================================================================
// Receive Mode (ephemeral streaming upload + text/link clipboard beam)
// ============================================================================

trait ReceiveEventSink: Send + Sync + 'static {
    fn on_status(&self, state: &str, count: usize, total: usize, message: String);
    fn on_files(&self, files: Vec<ReceivedFileInfo>, total_count: usize);
    fn on_text(&self, text: String, is_url: bool);
}

struct TauriReceiveEmitter {
    app: AppHandle,
    session_id: u64,
}

impl ReceiveEventSink for TauriReceiveEmitter {
    fn on_status(&self, state: &str, count: usize, total: usize, message: String) {
        emit_status(&self.app, self.session_id, state, count, total, message);
    }

    fn on_files(&self, files: Vec<ReceivedFileInfo>, total_count: usize) {
        let msg = if total_count == 1 {
            "Received 1 file ✓".to_string()
        } else {
            format!("Received {total_count} files ✓")
        };
        let _ = self.app.emit(
            "phone_transfer_received",
            PhoneTransferReceivedPayload {
                session_id: self.session_id,
                kind: "files".to_string(),
                files,
                text: None,
                is_url: false,
            },
        );
        emit_status(&self.app, self.session_id, "completed", total_count, total_count, msg);
    }

    fn on_text(&self, text: String, is_url: bool) {
        let _ = copy_text_native(&text);
        let _ = self.app.emit(
            "phone_transfer_received",
            PhoneTransferReceivedPayload {
                session_id: self.session_id,
                kind: "text".to_string(),
                files: Vec::new(),
                text: Some(text),
                is_url,
            },
        );
        emit_status(
            &self.app,
            self.session_id,
            "completed",
            0,
            0,
            "Copied from phone ✓".to_string(),
        );
    }
}

struct ReceiveShared {
    started_at: Instant,
    last_activity_ms: AtomicU64,
    active_conns: AtomicUsize,
    active_uploads: AtomicUsize,
    received_files_count: AtomicUsize,
    received_total_bytes: AtomicU64,
    shutdown: Arc<AtomicBool>,
    dest_dir: PathBuf,
    token: String,
    emitter: Arc<dyn ReceiveEventSink>,
}

impl ReceiveShared {
    fn touch(&self) {
        let ms = self.started_at.elapsed().as_millis() as u64;
        self.last_activity_ms.store(ms, Ordering::Release);
    }

    fn is_expired(&self, timeout: Duration) -> bool {
        if self.active_uploads.load(Ordering::Acquire) > 0 {
            return false;
        }
        let now_ms = self.started_at.elapsed().as_millis() as u64;
        let last_ms = self.last_activity_ms.load(Ordering::Acquire);
        now_ms.saturating_sub(last_ms) >= timeout.as_millis() as u64
    }
}

struct ActiveUploadGuard {
    shared: Arc<ReceiveShared>,
}

impl ActiveUploadGuard {
    fn acquire(shared: &Arc<ReceiveShared>) -> Option<Self> {
        loop {
            let cur = shared.active_uploads.load(Ordering::Acquire);
            if cur >= MAX_CONCURRENT_UPLOADS {
                return None;
            }
            if shared
                .active_uploads
                .compare_exchange(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                shared.touch();
                return Some(Self {
                    shared: Arc::clone(shared),
                });
            }
        }
    }
}

impl Drop for ActiveUploadGuard {
    fn drop(&mut self) {
        self.shared.touch();
        self.shared.active_uploads.fetch_sub(1, Ordering::AcqRel);
    }
}

struct ActiveConnGuard {
    shared: Arc<ReceiveShared>,
}

impl ActiveConnGuard {
    fn acquire(shared: &Arc<ReceiveShared>) -> Option<Self> {
        loop {
            let cur = shared.active_conns.load(Ordering::Acquire);
            if cur >= MAX_CONCURRENT_CONNS {
                return None;
            }
            if shared
                .active_conns
                .compare_exchange(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Some(Self {
                    shared: Arc::clone(shared),
                });
            }
        }
    }
}

impl Drop for ActiveConnGuard {
    fn drop(&mut self) {
        self.shared.active_conns.fetch_sub(1, Ordering::AcqRel);
    }
}

fn run_receive_server_loop(
    listener: TcpListener,
    token: String,
    dest_dir: PathBuf,
    inactivity_timeout: Duration,
    shutdown: Arc<AtomicBool>,
    emitter: Arc<dyn ReceiveEventSink>,
) {
    let shared = Arc::new(ReceiveShared {
        started_at: Instant::now(),
        last_activity_ms: AtomicU64::new(0),
        active_conns: AtomicUsize::new(0),
        active_uploads: AtomicUsize::new(0),
        received_files_count: AtomicUsize::new(0),
        received_total_bytes: AtomicU64::new(0),
        shutdown: Arc::clone(&shutdown),
        dest_dir,
        token,
        emitter: Arc::clone(&emitter),
    });

    let mut expired = false;

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        if shared.is_expired(inactivity_timeout) {
            expired = true;
            break;
        }

        match listener.accept() {
            Ok((mut stream, _addr)) => {
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                let Some(conn_guard) = ActiveConnGuard::acquire(&shared) else {
                    let _ = write_simple_response(
                        &mut stream,
                        "503 Service Unavailable",
                        "text/plain",
                        b"Server busy",
                    );
                    continue;
                };
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

                let shared_req = Arc::clone(&shared);
                let _ = thread::Builder::new()
                    .name("phone-receive-conn".to_string())
                    .spawn(move || {
                        let _cg = conn_guard;
                        handle_receive_client(stream, shared_req);
                    });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(90));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(90));
            }
        }
    }

    // Wait briefly for any in-flight upload to clean up only if closing normally.
    let wait_deadline = Instant::now() + Duration::from_secs(2);
    while shared.active_uploads.load(Ordering::Acquire) > 0 && Instant::now() < wait_deadline {
        thread::sleep(Duration::from_millis(30));
    }

    if expired && !shutdown.load(Ordering::SeqCst) {
        let count = shared.received_files_count.load(Ordering::Acquire);
        emitter.on_status("expired", count, count, "Receive link expired".to_string());
    }
}

fn handle_receive_client(mut stream: TcpStream, shared: Arc<ReceiveShared>) {
    let Some(head) = read_http_head(&mut stream, &shared.shutdown) else {
        return;
    };

    let path_only = head.target.split('?').next().unwrap_or(&head.target);
    if path_only == "/favicon.ico" {
        let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        return;
    }

    let Some(subpath) = validate_session_token(path_only, &shared.token) else {
        let _ = write_simple_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return;
    };

    // Valid token: refresh inactivity timer.
    shared.touch();

    match head.method.as_str() {
        "GET" | "HEAD" => {
            if subpath.is_empty() || subpath == "receive" {
                let is_head = head.method == "HEAD";
                if !is_head {
                    let count = shared.received_files_count.load(Ordering::Acquire);
                    if count == 0 {
                        shared.emitter.on_status(
                            "connected",
                            0,
                            0,
                            "Phone connected · choose a file or send text".to_string(),
                        );
                    }
                }
                let html = build_receive_html(&shared.token);
                let _ = write_html_response(&mut stream, html.as_bytes(), is_head);
            } else {
                let _ = write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
            }
        }
        "POST" => {
            if subpath != "upload" {
                let _ = write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
                return;
            }
            let Some(_guard) = ActiveUploadGuard::acquire(&shared) else {
                let _ = write_simple_response(
                    &mut stream,
                    "429 Too Many Requests",
                    "application/json",
                    br#"{"ok":false,"error":"Too many simultaneous uploads"}"#,
                );
                return;
            };
            handle_receive_upload(&mut stream, &head, &shared);
        }
        _ => {
            let _ = write_simple_response(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain",
                b"Method Not Allowed",
            );
        }
    }
}

fn handle_receive_upload(stream: &mut TcpStream, head: &HttpHead, shared: &Arc<ReceiveShared>) {
    let content_type = head.header("content-type").unwrap_or("").to_string();
    let ct_lower = content_type.to_ascii_lowercase();
    let has_content_length = head.header("content-length").is_some();
    let content_length = head
        .header("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok());
    let has_transfer_encoding = head.header("transfer-encoding").is_some();
    let is_chunked = head
        .header("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);

    // Reject ambiguous HTTP framing (both Transfer-Encoding and Content-Length).
    if has_transfer_encoding && has_content_length {
        let _ = write_simple_response(
            stream,
            "400 Bad Request",
            "application/json",
            br#"{"ok":false,"error":"Ambiguous request framing"}"#,
        );
        return;
    }

    if !is_chunked && content_length.is_none() {
        let _ = write_simple_response(
            stream,
            "411 Length Required",
            "application/json",
            br#"{"ok":false,"error":"Content-Length required"}"#,
        );
        return;
    }

    // Validate Content-Type & boundary BEFORE acknowledging Expect: 100-continue.
    let mp_boundary = if ct_lower.starts_with("multipart/form-data") {
        let Some(b) = extract_header_param(&content_type, "boundary")
            .filter(|b| !b.is_empty() && b.len() <= 200 && !b.contains('\r') && !b.contains('\n'))
        else {
            let _ = write_simple_response(
                stream,
                "400 Bad Request",
                "application/json",
                br#"{"ok":false,"error":"Missing multipart boundary"}"#,
            );
            return;
        };
        Some(b)
    } else if !(ct_lower.starts_with("application/json") || ct_lower.starts_with("text/")) {
        let _ = write_simple_response(
            stream,
            "415 Unsupported Media Type",
            "application/json",
            br#"{"ok":false,"error":"Unsupported Content-Type"}"#,
        );
        return;
    } else {
        None
    };

    if let Some(len) = content_length {
        if len > MAX_SESSION_UPLOAD_BYTES {
            let _ = write_simple_response(
                stream,
                "413 Payload Too Large",
                "application/json",
                br#"{"ok":false,"error":"Upload exceeds maximum allowed size"}"#,
            );
            return;
        }
    }

    // Support Expect: 100-continue (curl sends this for uploads > 1 KB).
    if let Some(expect) = head.header("expect") {
        if expect.eq_ignore_ascii_case("100-continue") {
            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
            let _ = stream.flush();
        }
    }

    let mut body = BodyReader::new(
        stream,
        head.leftover.clone(),
        if is_chunked { None } else { content_length },
        is_chunked,
        Arc::clone(shared),
    );

    if let Some(boundary) = mp_boundary {
        let result = parse_multipart_stream(&mut body, &boundary, content_length, shared);
        let stream = body.into_inner();
        match result {
            Ok((files, texts)) => {
                if shared.shutdown.load(Ordering::SeqCst) {
                    for f in &files {
                        let _ = fs::remove_file(&f.path);
                    }
                    return;
                }
                if files.is_empty() && texts.is_empty() {
                    let _ = write_simple_response(
                        stream,
                        "400 Bad Request",
                        "application/json",
                        br#"{"ok":false,"error":"No file or text received"}"#,
                    );
                    return;
                }
                let mut total_count = shared.received_files_count.load(Ordering::Acquire);
                if !files.is_empty() {
                    total_count = shared
                        .received_files_count
                        .fetch_add(files.len(), Ordering::AcqRel)
                        + files.len();
                    shared.emitter.on_files(files.clone(), total_count);
                }
                for text in &texts {
                    if shared.shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    let is_url = is_http_url(text);
                    shared.emitter.on_text(text.clone(), is_url);
                }
                shared.touch();
                let resp = serde_json::json!({
                    "ok": true,
                    "fileCount": files.len(),
                    "totalFiles": total_count,
                    "textCount": texts.len(),
                    "files": files.iter().map(|f| serde_json::json!({
                        "name": f.name,
                        "sizeBytes": f.size_bytes,
                    })).collect::<Vec<_>>(),
                });
                let _ = write_simple_response(
                    stream,
                    "200 OK",
                    "application/json",
                    resp.to_string().as_bytes(),
                );
            }
            Err(err) => {
                let status = if err.contains("exceeds") || err.contains("Too many") || err.contains("too large") {
                    "413 Payload Too Large"
                } else {
                    "400 Bad Request"
                };
                let err_json = serde_json::json!({ "ok": false, "error": err });
                let _ = write_simple_response(
                    stream,
                    status,
                    "application/json",
                    err_json.to_string().as_bytes(),
                );
            }
        }
        return;
    }

    if ct_lower.starts_with("application/json") || ct_lower.starts_with("text/") {
        let mut text_buf = Vec::new();
        let mut chunk = vec![0u8; 8192];
        loop {
            match body.read_chunk(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if text_buf.len() + n > MAX_TEXT_BYTES {
                        let _ = write_simple_response(
                            body.into_inner(),
                            "413 Payload Too Large",
                            "application/json",
                            br#"{"ok":false,"error":"Text is too large"}"#,
                        );
                        return;
                    }
                    text_buf.extend_from_slice(&chunk[..n]);
                }
                Err(_) => {
                    let _ = write_simple_response(
                        body.into_inner(),
                        "400 Bad Request",
                        "application/json",
                        br#"{"ok":false,"error":"Failed to read request body"}"#,
                    );
                    return;
                }
            }
        }

        let stream = body.into_inner();
        let raw_text = if ct_lower.starts_with("application/json") {
            let Ok(val) = serde_json::from_slice::<serde_json::Value>(&text_buf) else {
                let _ = write_simple_response(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    br#"{"ok":false,"error":"Invalid JSON"}"#,
                );
                return;
            };
            val.get("text")
                .or_else(|| val.get("url"))
                .or_else(|| val.get("note"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            String::from_utf8_lossy(&text_buf).trim().to_string()
        };

        if raw_text.is_empty() {
            let _ = write_simple_response(
                stream,
                "400 Bad Request",
                "application/json",
                br#"{"ok":false,"error":"Text is empty"}"#,
            );
            return;
        }

        if shared.shutdown.load(Ordering::SeqCst) {
            return;
        }
        let is_url = is_http_url(&raw_text);
        shared.touch();
        shared.emitter.on_text(raw_text, is_url);
        let resp = serde_json::json!({
            "ok": true,
            "kind": "text",
            "isUrl": is_url,
        });
        let _ = write_simple_response(
            stream,
            "200 OK",
            "application/json",
            resp.to_string().as_bytes(),
        );
        return;
    }

    let _ = write_simple_response(
        body.into_inner(),
        "415 Unsupported Media Type",
        "application/json",
        br#"{"ok":false,"error":"Unsupported Content-Type"}"#,
    );
}

struct HttpHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    leftover: Vec<u8>,
}

impl HttpHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_http_head(stream: &mut TcpStream, shutdown: &AtomicBool) -> Option<HttpHead> {
    let deadline = Instant::now() + HEADER_READ_DEADLINE;
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let split = loop {
        if shutdown.load(Ordering::SeqCst) || Instant::now() >= deadline {
            return None;
        }
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() >= MAX_REQUEST_HEAD_BYTES {
            return None;
        }
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let head_text = std::str::from_utf8(&buf[..split]).ok()?;
    let leftover = buf[split + 4..].to_vec();
    let mut lines = head_text.split("\r\n");
    let req_line = lines.next()?.trim();
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();

    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }

    Some(HttpHead {
        method,
        target,
        headers,
        leftover,
    })
}

struct BodyReader<'a> {
    stream: &'a mut TcpStream,
    leftover: Vec<u8>,
    leftover_pos: usize,
    remaining: Option<u64>,
    chunked: bool,
    chunk_remaining: usize,
    chunk_done: bool,
    bytes_read: u64,
    shared: Arc<ReceiveShared>,
}

impl<'a> BodyReader<'a> {
    fn new(
        stream: &'a mut TcpStream,
        leftover: Vec<u8>,
        content_length: Option<u64>,
        chunked: bool,
        shared: Arc<ReceiveShared>,
    ) -> Self {
        Self {
            stream,
            leftover,
            leftover_pos: 0,
            remaining: content_length,
            chunked,
            chunk_remaining: 0,
            chunk_done: false,
            bytes_read: 0,
            shared,
        }
    }

    fn into_inner(self) -> &'a mut TcpStream {
        self.stream
    }

    fn raw_read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.leftover_pos < self.leftover.len() {
            let avail = self.leftover.len() - self.leftover_pos;
            let take = avail.min(out.len());
            out[..take].copy_from_slice(&self.leftover[self.leftover_pos..self.leftover_pos + take]);
            self.leftover_pos += take;
            if self.leftover_pos >= self.leftover.len() {
                self.leftover.clear();
                self.leftover_pos = 0;
            }
            return Ok(take);
        }
        self.stream.read(out)
    }

    fn read_line_crlf(&mut self) -> std::io::Result<String> {
        let mut line = Vec::with_capacity(64);
        let mut byte = [0u8; 1];
        loop {
            let n = self.raw_read(&mut byte)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Unexpected EOF in chunk header",
                ));
            }
            line.push(byte[0]);
            if line.ends_with(b"\r\n") {
                line.truncate(line.len() - 2);
                return Ok(String::from_utf8_lossy(&line).to_string());
            }
            if line.len() > 256 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Chunk header line too long",
                ));
            }
        }
    }

    fn read_chunk(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.shared.shutdown.load(Ordering::SeqCst) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "Server shutting down",
            ));
        }

        let n = if self.chunked {
            if self.chunk_done {
                0
            } else {
                if self.chunk_remaining == 0 {
                    let size_line = self.read_line_crlf()?;
                    let hex = size_line.split(';').next().unwrap_or("").trim();
                    let sz = usize::from_str_radix(hex, 16).map_err(|_| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid chunk size")
                    })?;
                    if sz == 0 {
                        self.chunk_done = true;
                        let trailer = self.read_line_crlf()?;
                        if !trailer.is_empty() {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "Unexpected chunk trailer",
                            ));
                        }
                        0
                    } else {
                        self.chunk_remaining = sz;
                        let take = out.len().min(self.chunk_remaining);
                        let r = self.raw_read(&mut out[..take])?;
                        self.chunk_remaining -= r;
                        if self.chunk_remaining == 0 {
                            let crlf = self.read_line_crlf()?;
                            if !crlf.is_empty() {
                                return Err(std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    "Missing CRLF after chunk payload",
                                ));
                            }
                        }
                        r
                    }
                } else {
                    let take = out.len().min(self.chunk_remaining);
                    let r = self.raw_read(&mut out[..take])?;
                    self.chunk_remaining -= r;
                    if self.chunk_remaining == 0 {
                        let crlf = self.read_line_crlf()?;
                        if !crlf.is_empty() {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "Missing CRLF after chunk payload",
                            ));
                        }
                    }
                    r
                }
            }
        } else if let Some(rem) = self.remaining {
            if rem == 0 {
                0
            } else {
                let take = (out.len() as u64).min(rem) as usize;
                let r = self.raw_read(&mut out[..take])?;
                self.remaining = Some(rem.saturating_sub(r as u64));
                r
            }
        } else {
            self.raw_read(out)?
        };

        if n > 0 {
            self.bytes_read = self.bytes_read.saturating_add(n as u64);
            self.shared.touch();
        }
        Ok(n)
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn cleanup_partial_files(files: &[ReceivedFileInfo]) {
    for f in files {
        let _ = fs::remove_file(&f.path);
    }
}

fn find_boundary_with_suffix(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() + 2 {
        return None;
    }
    let mut offset = 0usize;
    while let Some(rel) = find_bytes(&haystack[offset..], needle) {
        let pos = offset + rel;
        let after = pos + needle.len();
        if after + 2 > haystack.len() {
            return None;
        }
        let sfx = &haystack[after..after + 2];
        if sfx == b"\r\n" || sfx == b"--" {
            return Some(pos);
        }
        offset = pos + 1;
    }
    None
}

fn parse_multipart_stream(
    body: &mut BodyReader<'_>,
    boundary: &str,
    content_length: Option<u64>,
    shared: &Arc<ReceiveShared>,
) -> Result<(Vec<ReceivedFileInfo>, Vec<String>), String> {
    let first_boundary = format!("--{boundary}").into_bytes();
    let delim = format!("\r\n--{boundary}").into_bytes();

    let mut buf: Vec<u8> = Vec::with_capacity(STREAM_CHUNK_BYTES * 2);
    let mut tmp = vec![0u8; STREAM_CHUNK_BYTES];
    let mut files: Vec<ReceivedFileInfo> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    let mut last_progress_emit = Instant::now() - Duration::from_secs(1);

    let read_more = |body: &mut BodyReader<'_>, buf: &mut Vec<u8>, tmp: &mut [u8]| -> Result<usize, String> {
        let n = body.read_chunk(tmp).map_err(|e| format!("Upload stream interrupted: {e}"))?;
        if n > 0 {
            buf.extend_from_slice(&tmp[..n]);
        }
        Ok(n)
    };

    // 1. Seek initial `--<boundary>` followed immediately by `\r\n` or `--`.
    loop {
        if let Some(pos) = find_boundary_with_suffix(&buf, &first_boundary) {
            buf.drain(..pos + first_boundary.len());
            break;
        }
        if buf.len() > first_boundary.len() * 2 + 1024 {
            let keep = first_boundary.len() + 2;
            let drain_to = buf.len() - keep;
            buf.drain(..drain_to);
        }
        if read_more(body, &mut buf, &mut tmp)? == 0 {
            return Err("Missing opening multipart boundary".to_string());
        }
    }

    // 2. Process parts until closing `--`.
    loop {
        while buf.len() < 2 {
            if read_more(body, &mut buf, &mut tmp)? == 0 {
                return Err("Truncated multipart boundary".to_string());
            }
        }
        if &buf[..2] == b"--" {
            // Closing boundary reached.
            break;
        }
        if &buf[..2] == b"\r\n" {
            buf.drain(..2);
        } else {
            return Err("Malformed multipart boundary suffix".to_string());
        }

        // Read part headers up to `\r\n\r\n`.
        let head_end = loop {
            if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
                break pos;
            }
            if buf.len() >= MAX_PART_HEAD_BYTES {
                return Err("Multipart part headers too large".to_string());
            }
            if read_more(body, &mut buf, &mut tmp)? == 0 {
                return Err("Truncated multipart part headers".to_string());
            }
        };

        let head_str = String::from_utf8_lossy(&buf[..head_end]).to_string();
        buf.drain(..head_end + 4);

        let mut disp_name: Option<String> = None;
        let mut raw_filename: Option<String> = None;
        for line in head_str.split("\r\n") {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-disposition") {
                    disp_name = extract_header_param(v, "name");
                    raw_filename = extract_rfc5987_filename(v)
                        .or_else(|| extract_header_param(v, "filename"));
                }
            }
        }

        let is_file = raw_filename
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);

        if is_file {
            let existing_count = shared.received_files_count.load(Ordering::Acquire);
            if existing_count + files.len() >= MAX_UPLOAD_FILES {
                cleanup_partial_files(&files);
                return Err("Too many files in this receive session".to_string());
            }

            let safe_name = sanitize_received_filename(raw_filename.as_deref().unwrap_or("file"));
            if let Err(e) = fs::create_dir_all(&shared.dest_dir) {
                cleanup_partial_files(&files);
                return Err(format!("Couldn't create receive folder: {e}"));
            }
            let (dest_path, mut file, final_name) = match create_unique_file(&shared.dest_dir, &safe_name) {
                Ok(v) => v,
                Err(e) => {
                    cleanup_partial_files(&files);
                    return Err(e);
                }
            };

            let mut written_bytes: u64 = 0;
            let write_res: Result<(), String> = (|| {
                loop {
                    if let Some(pos) = find_boundary_with_suffix(&buf, &delim) {
                        if pos > 0 {
                            let next_file_sz = written_bytes.saturating_add(pos as u64);
                            if next_file_sz > MAX_UPLOAD_FILE_BYTES {
                                return Err("File exceeds maximum upload size".to_string());
                            }
                            let next_sess_sz = shared.received_total_bytes.load(Ordering::Acquire).saturating_add(pos as u64);
                            if next_sess_sz > MAX_SESSION_UPLOAD_BYTES {
                                return Err("Session exceeds maximum upload size".to_string());
                            }
                            file.write_all(&buf[..pos])
                                .map_err(|e| format!("Failed saving file: {e}"))?;
                            written_bytes = next_file_sz;
                            shared.received_total_bytes.fetch_add(pos as u64, Ordering::AcqRel);
                            shared.touch();
                        }
                        buf.drain(..pos + delim.len());
                        break;
                    }
                    let keep_tail = delim.len() + 2;
                    if buf.len() > keep_tail {
                        let flush_len = buf.len() - keep_tail;
                        let next_file_sz = written_bytes.saturating_add(flush_len as u64);
                        if next_file_sz > MAX_UPLOAD_FILE_BYTES {
                            return Err("File exceeds maximum upload size".to_string());
                        }
                        let next_sess_sz = shared.received_total_bytes.load(Ordering::Acquire).saturating_add(flush_len as u64);
                        if next_sess_sz > MAX_SESSION_UPLOAD_BYTES {
                            return Err("Session exceeds maximum upload size".to_string());
                        }
                        file.write_all(&buf[..flush_len])
                            .map_err(|e| format!("Failed saving file: {e}"))?;
                        written_bytes = next_file_sz;
                        shared.received_total_bytes.fetch_add(flush_len as u64, Ordering::AcqRel);
                        buf.drain(..flush_len);
                        shared.touch();

                        if last_progress_emit.elapsed() >= Duration::from_millis(180) {
                            last_progress_emit = Instant::now();
                            let msg = if let Some(total) = content_length.filter(|&t| t > 0) {
                                let pct = ((body.bytes_read.saturating_mul(100)) / total).min(99);
                                format!("Receiving... {pct}%")
                            } else {
                                "Receiving...".to_string()
                            };
                            let count = shared.received_files_count.load(Ordering::Acquire);
                            shared.emitter.on_status("connected", count, count, msg);
                        }
                    }
                    if read_more(body, &mut buf, &mut tmp)? == 0 {
                        return Err("Upload ended unexpectedly before completion".to_string());
                    }
                }
                file.flush().map_err(|e| format!("Failed flushing file: {e}"))?;
                Ok(())
            })();

            drop(file);
            if let Err(err) = write_res {
                let _ = fs::remove_file(&dest_path);
                shared.received_total_bytes.fetch_sub(written_bytes, Ordering::AcqRel);
                cleanup_partial_files(&files);
                return Err(err);
            }

            let mime = guess_mime_type(&dest_path).to_string();
            files.push(ReceivedFileInfo {
                path: dest_path.to_string_lossy().to_string(),
                name: final_name,
                size_bytes: written_bytes,
                mime_type: mime,
            });
        } else {
            let mut value_bytes = Vec::new();
            let keep_value = matches!(
                disp_name.as_deref().map(|s| s.to_ascii_lowercase()).as_deref(),
                Some("text") | Some("url") | Some("note") | Some("message")
            );
            loop {
                if let Some(pos) = find_boundary_with_suffix(&buf, &delim) {
                    if keep_value && value_bytes.len() + pos <= MAX_TEXT_BYTES {
                        value_bytes.extend_from_slice(&buf[..pos]);
                    }
                    buf.drain(..pos + delim.len());
                    break;
                }
                let keep_tail = delim.len() + 2;
                if buf.len() > keep_tail {
                    let take = buf.len() - keep_tail;
                    if keep_value {
                        if value_bytes.len() + take > MAX_TEXT_BYTES {
                            cleanup_partial_files(&files);
                            return Err("Text field is too large".to_string());
                        }
                        value_bytes.extend_from_slice(&buf[..take]);
                    }
                    buf.drain(..take);
                }
                if read_more(body, &mut buf, &mut tmp)? == 0 {
                    cleanup_partial_files(&files);
                    return Err("Upload ended unexpectedly in text field".to_string());
                }
            }
            if keep_value {
                let text = String::from_utf8_lossy(&value_bytes).trim().to_string();
                if !text.is_empty() {
                    texts.push(text);
                }
            }
        }
    }

    Ok((files, texts))
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Strictly validates the cryptographic session token and rejects path traversal.
fn validate_session_token<'a>(path_only: &'a str, token: &str) -> Option<&'a str> {
    if token.is_empty() || path_only.contains('\0') || path_only.contains('\\') || path_only.contains("..") {
        return None;
    }
    let lower = path_only.to_ascii_lowercase();
    if lower.contains("%2e%2e")
        || lower.contains("%2e.")
        || lower.contains(".%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
    {
        return None;
    }
    let rest = path_only.strip_prefix('/')?;
    let (candidate, subpath) = match rest.split_once('/') {
        Some((tok, sub)) => (tok, sub),
        None => (rest, ""),
    };
    if !ct_eq(candidate.as_bytes(), token.as_bytes()) {
        return None;
    }
    Some(subpath)
}

/// Quote-aware header parameter parser so `filename="a;b.jpg"` never splits inside quotes.
fn extract_header_param(header: &str, param_name: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in header.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ';' && !in_quotes {
            parts.push(&header[start..i]);
            start = i + 1;
        }
    }
    parts.push(&header[start..]);

    for part in parts.into_iter().skip(1) {
        let trimmed = part.trim();
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if !k.trim().eq_ignore_ascii_case(param_name) {
            continue;
        }
        let val = v.trim();
        if val.starts_with('"') && val.ends_with('"') && val.len() >= 2 {
            let inner = &val[1..val.len() - 1];
            let mut out = String::with_capacity(inner.len());
            let mut chars = inner.chars();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(esc) = chars.next() {
                        out.push(esc);
                    }
                } else {
                    out.push(ch);
                }
            }
            return Some(out);
        }
        return Some(val.to_string());
    }
    None
}

fn extract_rfc5987_filename(header: &str) -> Option<String> {
    let raw = extract_header_param(header, "filename*")?;
    let encoded = raw
        .split_once("''")
        .map(|(_, rest)| rest)
        .unwrap_or(&raw);
    Some(percent_decode(encoded))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Strictly sanitizes incoming filenames for Windows safety and path traversal protection.
fn sanitize_received_filename(raw: &str) -> String {
    // Strip null bytes and control characters first.
    let no_ctrl: String = raw
        .chars()
        .filter(|&c| c != '\0' && !c.is_control())
        .collect();

    // Keep only the final path component across both `/` and `\`.
    let base = no_ctrl
        .split(|c| c == '/' || c == '\\')
        .filter(|seg| !seg.is_empty() && *seg != "." && *seg != "..")
        .last()
        .unwrap_or("");

    // Trim trailing dots/spaces first so `"photo.jpg...   "` cleans to `"photo.jpg"`,
    // then strip any remaining `..` sequences and replace invalid Windows characters.
    let pre_trimmed = base.trim().trim_end_matches(|c| c == '.' || c == ' ');
    let replaced: String = pre_trimmed
        .replace("..", "_")
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();

    // Windows forbids trailing spaces and dots, and reject names made only of dots/spaces.
    let trimmed = replaced.trim().trim_end_matches(|c| c == '.' || c == ' ');
    let mut name = if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "file".to_string()
    } else {
        trimmed.to_string()
    };

    // Guard against reserved Windows device names (CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM1-9, LPT1-9).
    // Windows checks the portion before the FIRST dot (trimmed of trailing spaces).
    let first_seg = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let is_reserved = matches!(
        first_seg.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        name = format!("_{name}");
    }

    // Cap total length while preserving the extension.
    if name.chars().count() > 180 {
        let (stem, ext) = split_stem_ext(&name);
        let ext_len = ext.chars().count();
        let keep_stem = 180usize.saturating_sub(ext_len);
        let short_stem: String = stem.chars().take(keep_stem).collect();
        name = format!("{short_stem}{ext}");
    }

    name
}

fn split_stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

/// Atomically creates a unique destination file (handling duplicates like `photo (1).jpg`).
fn create_unique_file(dir: &Path, sanitized_name: &str) -> Result<(PathBuf, File, String), String> {
    let (stem, ext) = split_stem_ext(sanitized_name);
    for attempt in 0..1000u32 {
        let candidate_name = if attempt == 0 {
            sanitized_name.to_string()
        } else {
            format!("{stem} ({attempt}){ext}")
        };
        let candidate_path = dir.join(&candidate_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate_path)
        {
            Ok(file) => return Ok((candidate_path, file, candidate_name)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create destination file: {e}")),
        }
    }
    Err("Too many duplicate filenames in receive folder".to_string())
}

/// Zero-dependency, mobile-first dark-glass upload page (<10 KB inline).
fn build_receive_html(token: &str) -> String {
    let upload_url = format!("/{token}/upload");
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#0b0d12">
<title>Send to Gemini Island</title>
<style>
*{{box-sizing:border-box;-webkit-tap-highlight-color:transparent}}
html,body{{margin:0;min-height:100%;background:radial-gradient(circle at 50% -10%,#1d2433 0%,#0b0d12 58%);color:#f5f7fb;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}}
body{{display:flex;align-items:center;justify-content:center;padding:max(20px,env(safe-area-inset-top)) 18px max(24px,env(safe-area-inset-bottom))}}
.card{{width:100%;max-width:420px;background:rgba(255,255,255,.065);backdrop-filter:blur(20px);-webkit-backdrop-filter:blur(20px);border:1px solid rgba(255,255,255,.15);border-radius:26px;padding:24px 20px;box-shadow:0 24px 60px rgba(0,0,0,.5)}}
.badge{{display:inline-flex;align-items:center;gap:6px;font-size:11px;font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:rgba(255,255,255,.6);background:rgba(255,255,255,.07);border:1px solid rgba(255,255,255,.11);border-radius:999px;padding:5px 10px}}
.dot{{width:6px;height:6px;border-radius:99px;background:#34d399;box-shadow:0 0 8px #34d399}}
h1{{margin:14px 0 4px;font-size:22px;letter-spacing:-.025em;font-weight:700}}
.sub{{margin:0 0 20px;font-size:13.5px;color:rgba(255,255,255,.58);line-height:1.4}}
.pick{{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:6px;width:100%;min-height:112px;border:1.5px dashed rgba(255,255,255,.26);border-radius:20px;background:rgba(255,255,255,.09);color:#fff;font-size:16px;font-weight:700;cursor:pointer;padding:18px;text-align:center;transition:transform .12s,background .15s}}
.pick:active{{transform:scale(.98);background:rgba(255,255,255,.14)}}
.pick small{{font-size:12px;font-weight:500;color:rgba(255,255,255,.58)}}
input[type=file]{{position:absolute;width:1px;height:1px;opacity:0;pointer-events:none}}
.divider{{display:flex;align-items:center;gap:10px;margin:18px 0 12px;font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:.04em;color:rgba(255,255,255,.4)}}
.divider:before,.divider:after{{content:"";flex:1;height:1px;background:rgba(255,255,255,.11)}}
.row{{display:flex;gap:8px}}
.txt{{flex:1;min-width:0;appearance:none;border:1px solid rgba(255,255,255,.14);border-radius:14px;background:rgba(0,0,0,.32);color:#fff;padding:12px 13px;font-size:16px;outline:none}}
.txt:focus{{border-color:rgba(255,255,255,.36)}}
.btn{{appearance:none;border:0;border-radius:14px;background:#fff;color:#0b0d12;font-size:15px;font-weight:700;padding:12px 18px;cursor:pointer;white-space:nowrap}}
.btn:disabled{{opacity:.5}}
.btn.sec{{width:100%;background:rgba(255,255,255,.12);color:#fff;border:1px solid rgba(255,255,255,.16);margin-top:12px}}
.prog{{display:none;margin-top:14px}}
.prog.show{{display:block}}
.phead{{display:flex;justify-content:space-between;font-size:13px;font-weight:600;color:rgba(255,255,255,.85);margin-bottom:7px}}
.track{{height:7px;border-radius:99px;background:rgba(255,255,255,.12);overflow:hidden}}
.fill{{height:100%;width:0;border-radius:99px;background:linear-gradient(90deg,#34d399,#6ee7b7);transition:width .12s linear}}
.done{{display:none;text-align:center;padding:18px 8px 6px}}
.done.show{{display:block}}
.ok{{width:52px;height:52px;margin:0 auto 12px;border-radius:99px;background:#34d399;color:#04140d;display:flex;align-items:center;justify-content:center;font-size:26px;font-weight:900;box-shadow:0 0 24px rgba(52,211,153,.4)}}
.err{{display:none;margin-top:12px;font-size:12.5px;color:#fda4af;background:rgba(244,63,94,.12);border:1px solid rgba(244,63,94,.28);border-radius:12px;padding:9px 12px}}
.err.show{{display:block}}
.hide{{display:none!important}}
.foot{{margin-top:18px;text-align:center;font-size:11.5px;color:rgba(255,255,255,.38)}}
</style>
</head>
<body>
<main class="card">
  <div class="badge"><span class="dot"></span>Local Wi-Fi</div>
  <h1>Send to Gemini Island</h1>
  <p class="sub">Files go straight to your laptop over Wi-Fi. No cloud.</p>

  <section id="formBox">
    <label class="pick" for="fileInput">
      <span>Select Photos / Files</span>
      <small>Photos, videos, PDFs, or multiple files</small>
    </label>
    <input id="fileInput" type="file" multiple>

    <div class="prog" id="prog">
      <div class="phead"><span id="progLabel">Uploading...</span><span id="progPct">0%</span></div>
      <div class="track"><div class="fill" id="progFill"></div></div>
    </div>

    <div class="divider">Send text or link</div>
    <form class="row" id="textForm">
      <input class="txt" id="textInput" type="text" placeholder="Paste link or note..." autocomplete="off">
      <button class="btn" id="sendBtn" type="submit">Send</button>
    </form>
  </section>

  <section class="done" id="doneBox">
    <div class="ok">&#10003;</div>
    <h1 style="margin-top:0;font-size:20px" id="doneTitle">Sent to Gemini Island &#10003;</h1>
    <p class="sub" style="margin-bottom:6px" id="doneSub">Ready in your Tray on Windows.</p>
    <button class="btn sec" id="againBtn" type="button">Send another</button>
  </section>

  <div class="err" id="errBox"></div>
  <div class="foot">Gemini Island · Private local transfer</div>
</main>
<script>
const URL_UP="{upload_url}";
const formBox=document.getElementById("formBox");
const doneBox=document.getElementById("doneBox");
const doneTitle=document.getElementById("doneTitle");
const doneSub=document.getElementById("doneSub");
const fileInput=document.getElementById("fileInput");
const prog=document.getElementById("prog");
const progLabel=document.getElementById("progLabel");
const progPct=document.getElementById("progPct");
const progFill=document.getElementById("progFill");
const errBox=document.getElementById("errBox");
const textForm=document.getElementById("textForm");
const textInput=document.getElementById("textInput");
const sendBtn=document.getElementById("sendBtn");
const againBtn=document.getElementById("againBtn");
let busy=false;

function showErr(m){{errBox.textContent=m;errBox.classList.add("show");}}
function clearErr(){{errBox.textContent="";errBox.classList.remove("show");}}
function setProg(label,pct){{
  prog.classList.add("show");
  const p=Math.max(0,Math.min(100,Math.round(pct)));
  progLabel.textContent=label;
  progPct.textContent=p+"%";
  progFill.style.width=p+"%";
}}
function showDone(title,sub){{
  doneTitle.textContent=title;
  doneSub.textContent=sub;
  formBox.classList.add("hide");
  doneBox.classList.add("show");
  prog.classList.remove("show");
}}

function uploadOne(file,idx,total){{
  return new Promise((resolve,reject)=>{{
    const fd=new FormData();
    fd.append("file",file,file.name);
    const xhr=new XMLHttpRequest();
    xhr.open("POST",URL_UP,true);
    xhr.upload.onprogress=(e)=>{{
      if(e.lengthComputable){{
        const p=Math.round(e.loaded/e.total*100);
        setProg(total>1?"Uploading "+(idx+1)+"/"+total+"... "+p+"%":"Uploading... "+p+"%",p);
      }}else{{
        setProg("Uploading...",50);
      }}
    }};
    xhr.onload=()=>{{
      if(xhr.status>=200&&xhr.status<300)resolve();
      else reject("Upload failed ("+xhr.status+")");
    }};
    xhr.onerror=()=>reject("Connection lost. Keep phone on same Wi-Fi.");
    xhr.send(fd);
  }});
}}

fileInput.addEventListener("change",async()=>{{
  const list=Array.from(fileInput.files||[]);
  if(!list.length||busy)return;
  busy=true;clearErr();sendBtn.disabled=true;
  try{{
    for(let i=0;i<list.length;i++){{
      setProg(list.length>1?"Uploading "+(i+1)+"/"+list.length+"... 0%":"Uploading... 0%",0);
      await uploadOne(list[i],i,list.length);
    }}
    setProg("Done",100);
    showDone("Sent to Gemini Island \u2713",list.length===1?"1 file ready in your Tray.":list.length+" files ready in your Tray.");
  }}catch(e){{
    showErr(String(e));
    prog.classList.remove("show");
  }}finally{{
    busy=false;sendBtn.disabled=false;fileInput.value="";
  }}
}});

textForm.addEventListener("submit",async(e)=>{{
  e.preventDefault();
  const txt=(textInput.value||"").trim();
  if(!txt||busy)return;
  busy=true;clearErr();sendBtn.disabled=true;
  try{{
    const res=await fetch(URL_UP,{{
      method:"POST",
      headers:{{"Content-Type":"application/json"}},
      body:JSON.stringify({{text:txt}})
    }});
    if(!res.ok)throw new Error("Send failed ("+res.status+")");
    textInput.value="";
    showDone("Sent to Gemini Island \u2713","Copied straight to your laptop clipboard.");
  }}catch(err){{
    showErr(err.message||"Connection lost.");
  }}finally{{
    busy=false;sendBtn.disabled=false;
  }}
}});

againBtn.addEventListener("click",()=>{{
  clearErr();
  doneBox.classList.remove("show");
  formBox.classList.remove("hide");
}});
</script>
</body>
</html>"##
    )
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

    #[derive(Default)]
    struct TestReceiveLog {
        statuses: Mutex<Vec<(String, usize, String)>>,
        files: Mutex<Vec<ReceivedFileInfo>>,
        texts: Mutex<Vec<(String, bool)>>,
    }

    impl ReceiveEventSink for TestReceiveLog {
        fn on_status(&self, state: &str, count: usize, _total: usize, message: String) {
            self.statuses.lock().unwrap().push((state.to_string(), count, message));
        }

        fn on_files(&self, mut received: Vec<ReceivedFileInfo>, _total_count: usize) {
            self.files.lock().unwrap().append(&mut received);
        }

        fn on_text(&self, text: String, is_url: bool) {
            self.texts.lock().unwrap().push((text, is_url));
        }
    }

    #[test]
    fn receive_html_is_compact_and_mobile_ready() {
        let html = build_receive_html("0123456789abcdef0123456789abcdef");
        assert!(html.len() < 10_240, "HTML too large: {} bytes", html.len());
        assert!(html.contains(r#"<input id="fileInput" type="file" multiple>"#));
        assert!(html.contains("Select Photos / Files"));
        assert!(html.contains("Send text or link"));
        assert!(html.contains("Sent to Gemini Island"));
        assert!(html.contains("/0123456789abcdef0123456789abcdef/upload"));
    }

    #[test]
    fn sanitizes_received_filenames_strictly() {
        assert_eq!(sanitize_received_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_received_filename(r"C:\Users\bob\..\secret.txt"), "secret.txt");
        assert_eq!(sanitize_received_filename("bad\0name:<>\"|?*.png"), "badname_______.png");
        assert_eq!(sanitize_received_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_received_filename("CON.tar.gz"), "_CON.tar.gz");
        assert_eq!(sanitize_received_filename("CON .txt"), "_CON .txt");
        assert_eq!(sanitize_received_filename("CONIN$"), "_CONIN$");
        assert_eq!(sanitize_received_filename("nul"), "_nul");
        assert_eq!(sanitize_received_filename("..."), "file");
        assert_eq!(sanitize_received_filename("photo.jpg...   "), "photo.jpg");

        // Quote-aware header param parser must preserve semicolons inside quotes.
        assert_eq!(
            extract_header_param(
                r#"form-data; name="file"; filename="a;b.jpg""#,
                "filename"
            ).as_deref(),
            Some("a;b.jpg")
        );
    }

    #[test]
    fn validates_session_token_strictly() {
        let tok = "deadbeef01234567deadbeef01234567";
        assert_eq!(validate_session_token(&format!("/{tok}/receive"), tok), Some("receive"));
        assert_eq!(validate_session_token(&format!("/{tok}/upload"), tok), Some("upload"));
        assert_eq!(validate_session_token(&format!("/{tok}"), tok), Some(""));
        assert_eq!(validate_session_token("/wrong/receive", tok), None);
        assert_eq!(validate_session_token(&format!("/{tok}/../secret"), tok), None);
        assert_eq!(validate_session_token(&format!("/{tok}/%2e%2e/secret"), tok), None);
        assert_eq!(validate_session_token(&format!("/{tok}/a%2fb"), tok), None);
    }

    fn http_raw_exchange(port: u16, req: &[u8]) -> String {
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        client.write_all(req).unwrap();
        client.flush().unwrap();
        let mut resp = Vec::new();
        client.read_to_end(&mut resp).unwrap();
        String::from_utf8_lossy(&resp).to_string()
    }

    #[test]
    fn receive_server_handles_multipart_text_duplicates_bad_tokens_and_shutdown() {
        let temp_root = std::env::temp_dir().join(format!(
            "gemini_island_recv_unit_{}",
            NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&temp_root);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();

        let token = generate_session_token().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let log = Arc::new(TestReceiveLog::default());

        let t_tok = token.clone();
        let t_dir = temp_root.clone();
        let t_sd = Arc::clone(&shutdown);
        let t_log = Arc::clone(&log);
        let handle = thread::spawn(move || {
            run_receive_server_loop(
                listener,
                t_tok,
                t_dir,
                Duration::from_secs(30),
                t_sd,
                t_log,
            );
        });

        // 1. Bad token must be rejected with 403.
        let bad = http_raw_exchange(
            port,
            b"GET /badtoken/receive HTTP/1.1\r\nHost: localhost\r\n\r\n",
        );
        assert!(bad.starts_with("HTTP/1.1 403 Forbidden"), "got: {bad}");

        let bad_post = http_raw_exchange(
            port,
            b"POST /badtoken/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 14\r\n\r\n{\"text\":\"bad\"}",
        );
        assert!(bad_post.starts_with("HTTP/1.1 403 Forbidden"), "got: {bad_post}");

        // 2. Valid GET /<token>/receive returns 200 mobile page.
        let page = http_raw_exchange(
            port,
            format!("GET /{token}/receive HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes(),
        );
        assert!(page.starts_with("HTTP/1.1 200 OK"), "got: {page}");
        assert!(page.contains("Content-Security-Policy:"), "missing CSP");
        assert!(page.contains("X-Frame-Options: DENY"), "missing XFO");
        assert!(page.contains("X-Content-Type-Options: nosniff"), "missing nosniff");
        assert!(page.contains("Referrer-Policy: no-referrer"), "missing referrer policy");
        assert!(page.contains("Select Photos / Files"));

        // Dual Transfer-Encoding + Content-Length must be rejected with 400.
        let dual = http_raw_exchange(
            port,
            format!("POST /{token}/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\nhi").as_bytes(),
        );
        assert!(dual.starts_with("HTTP/1.1 400 Bad Request"), "got: {dual}");

        // Chunked upload works cleanly.
        let chunked_body = "2\r\nhi\r\n0\r\n\r\n";
        let chunked_req = format!(
            "POST /{token}/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n{chunked_body}"
        );
        let chunked_resp = http_raw_exchange(port, chunked_req.as_bytes());
        assert!(chunked_resp.starts_with("HTTP/1.1 200 OK"), "got: {chunked_resp}");
        assert_eq!(log.texts.lock().unwrap().last().unwrap().0, "hi");
        log.texts.lock().unwrap().clear();

        // 3. Multi-file streaming upload (with duplicate filename + traversal attempt + >150KB binary).
        let boundary = "----GeminiBoundary123";
        let big_bytes: Vec<u8> = (0..180_000).map(|i| (i % 251) as u8).collect();
        let mut mp = Vec::new();
        mp.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"../../photo.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
            )
            .as_bytes(),
        );
        mp.extend_from_slice(b"first-photo-bytes");
        mp.extend_from_slice(
            format!(
                "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
            )
            .as_bytes(),
        );
        mp.extend_from_slice(b"second-photo-bytes");
        mp.extend_from_slice(
            format!(
                "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        mp.extend_from_slice(&big_bytes);
        mp.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let mut req = format!(
            "POST /{token}/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\n\r\n",
            mp.len()
        )
        .into_bytes();
        req.extend_from_slice(&mp);

        let upload_resp = http_raw_exchange(port, &req);
        assert!(upload_resp.starts_with("HTTP/1.1 200 OK"), "got: {upload_resp}");
        assert!(upload_resp.contains("\"fileCount\":3"), "got: {upload_resp}");

        let rec_files = log.files.lock().unwrap().clone();
        assert_eq!(rec_files.len(), 3);
        assert_eq!(rec_files[0].name, "photo.jpg");
        assert_eq!(rec_files[1].name, "photo (1).jpg");
        assert_eq!(rec_files[2].name, "big.bin");
        assert_eq!(fs::read(&rec_files[0].path).unwrap(), b"first-photo-bytes");
        assert_eq!(fs::read(&rec_files[1].path).unwrap(), b"second-photo-bytes");
        assert_eq!(fs::read(&rec_files[2].path).unwrap(), big_bytes);

        // 4. Text / URL upload via JSON.
        let body = r#"{"text":"https://example.com/hello"}"#;
        let text_req = format!(
            "POST /{token}/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let text_resp = http_raw_exchange(port, text_req.as_bytes());
        assert!(text_resp.starts_with("HTTP/1.1 200 OK"), "got: {text_resp}");
        let rec_texts = log.texts.lock().unwrap().clone();
        assert_eq!(rec_texts.len(), 1);
        assert_eq!(rec_texts[0], ("https://example.com/hello".to_string(), true));

        // 5. Clean shutdown stops listener promptly.
        shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_millis(120),
        );
        handle.join().unwrap();

        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn receive_server_expires_after_inactivity() {
        let temp_root = std::env::temp_dir().join(format!(
            "gemini_island_recv_exp_{}",
            NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();

        let token = generate_session_token().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let log = Arc::new(TestReceiveLog::default());
        let t_log = Arc::clone(&log);

        run_receive_server_loop(
            listener,
            token,
            temp_root.clone(),
            Duration::from_millis(250),
            shutdown,
            t_log,
        );

        // After loop exits, port must be closed.
        assert!(
            TcpStream::connect_timeout(
                &std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                Duration::from_millis(120),
            )
            .is_err()
        );
        let statuses = log.statuses.lock().unwrap();
        assert!(statuses.iter().any(|(s, _, _)| s == "expired"));
        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn receive_dir_targets_temp_folder_and_streams_real_http_post() {
        let dir = receive_dir();
        assert!(
            dir.ends_with("gemini-island-received"),
            "unexpected receive dir: {dir:?}"
        );

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();

        let token = generate_session_token().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let log = Arc::new(TestReceiveLog::default());

        let t_tok = token.clone();
        let t_dir = dir.clone();
        let t_sd = Arc::clone(&shutdown);
        let t_log = Arc::clone(&log);
        let handle = thread::spawn(move || {
            run_receive_server_loop(
                listener,
                t_tok,
                t_dir,
                Duration::from_millis(450),
                t_sd,
                t_log,
            );
        });

        // Stream a file slowly past the 450ms inactivity timeout to prove timer resets mid-upload.
        let boundary = "----SlowBoundary";
        let prefix = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"slow_verify.txt\"\r\nContent-Type: text/plain\r\n\r\n"
        );
        let part1 = b"chunk-one-";
        let part2 = b"chunk-two-";
        let part3 = b"chunk-three";
        let suffix = format!("\r\n--{boundary}--\r\n");
        let total_len = prefix.len() + part1.len() + part2.len() + part3.len() + suffix.len();

        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            client,
            "POST /{token}/upload HTTP/1.1\r\nHost: localhost\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {total_len}\r\n\r\n{prefix}"
        )
        .unwrap();
        client.write_all(part1).unwrap();
        client.flush().unwrap();
        thread::sleep(Duration::from_millis(260));
        client.write_all(part2).unwrap();
        client.flush().unwrap();
        thread::sleep(Duration::from_millis(260));
        client.write_all(part3).unwrap();
        client.write_all(suffix.as_bytes()).unwrap();
        client.flush().unwrap();

        let mut resp = Vec::new();
        client.read_to_end(&mut resp).unwrap();
        let resp_str = String::from_utf8_lossy(&resp);
        assert!(resp_str.starts_with("HTTP/1.1 200 OK"), "got: {resp_str}");

        let rec = log.files.lock().unwrap().clone();
        assert_eq!(rec.len(), 1);
        let saved_path = PathBuf::from(&rec[0].path);
        assert!(saved_path.starts_with(&dir));
        assert_eq!(fs::read(&saved_path).unwrap(), b"chunk-one-chunk-two-chunk-three");
        let _ = fs::remove_file(&saved_path);

        // Clean shutdown
        shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_millis(120),
        );
        handle.join().unwrap();
    }
}
