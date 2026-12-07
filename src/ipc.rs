//! Localhost single-instance & live sidecar remote-control IPC.
//!
//! Enables `<2ms` wakeups when VMD is already running (or minimized in the system tray)
//! and allows AI coding agents (`vmd present`, `vmd status`, `vmd mcp`) to inspect or drive
//! the human engineer's live VMD sidecar window bidirectionally.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::state::{ReviewComment, ViewMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceInfo {
    pub pid: u32,
    pub port: u16,
    pub token: String,
    pub version: String,
}

impl InstanceInfo {
    pub fn storage_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("vmd").join("instance.json"))
    }

    pub fn load() -> Option<Self> {
        let path = Self::storage_path()?;
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::storage_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &json)?;
        if std::fs::rename(&tmp, &path).is_err() {
            std::fs::write(&path, &json)?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEnvelope {
    pub token: String,
    pub request: IpcRequest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IpcRequest {
    Ping,
    Present {
        files: Vec<PathBuf>,
        folder: Option<PathBuf>,
        section: Option<String>,
        line: Option<usize>,
        mode: Option<ViewMode>,
        dark_mode: Option<bool>,
        sidebar_open: Option<bool>,
        open_settings: bool,
        follow_agent: Option<bool>,
        always_on_top: Option<bool>,
        #[serde(default)]
        zen_mode: Option<bool>,
        focus: bool,
    },
    GetStatus,
    ReloadReviews,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResponse {
    Pong {
        pid: u32,
        version: String,
    },
    Ok {
        message: String,
    },
    LiveStatus {
        state: Box<LiveSidecarStatus>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSidecarStatus {
    pub running: bool,
    pub pid: u32,
    pub version: String,
    pub active_file: Option<String>,
    pub active_title: Option<String>,
    pub active_mode: Option<String>,
    pub active_section: Option<String>,
    pub approx_scroll_pct: u8,
    pub follow_agent: bool,
    pub always_on_top: bool,
    pub workspace_root: Option<String>,
    pub open_tabs: Vec<LiveTabInfo>,
    pub open_reviews_count: usize,
    pub open_reviews: Vec<ReviewComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveTabInfo {
    pub title: String,
    pub path: Option<String>,
    pub mode: String,
    pub active: bool,
    pub dirty: bool,
    pub disk_conflict: bool,
    pub changed_blocks: usize,
    pub lines: usize,
    pub words: usize,
    pub approx_tokens: usize,
    pub tasks_done: usize,
    pub tasks_todo: usize,
}

pub struct IncomingIpcCommand {
    pub request: IpcRequest,
    pub reply: SyncSender<IpcResponse>,
}

pub struct InstanceGuard {
    pid: u32,
}

impl InstanceGuard {
    pub fn cleanup(&self) {
        if let Some(info) = InstanceInfo::load()
            && info.pid == self.pid
            && let Some(path) = InstanceInfo::storage_path()
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn generate_local_token(pid: u32, port: u16) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h1 = DefaultHasher::new();
    pid.hash(&mut h1);
    port.hash(&mut h1);
    nanos.hash(&mut h1);
    let addr = (&nanos as *const u128) as usize;
    addr.hash(&mut h1);
    let part1 = h1.finish();

    let mut h2 = DefaultHasher::new();
    part1.rotate_left(19).hash(&mut h2);
    nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15).hash(&mut h2);
    let part2 = h2.finish();

    format!("{part1:016x}{part2:016x}")
}

/// Starts the localhost IPC listener thread and writes `instance.json`.
pub fn start_ipc_server() -> Option<(Receiver<IncomingIpcCommand>, InstanceGuard)> {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let pid = std::process::id();
    let token = generate_local_token(pid, port);
    let version = env!("CARGO_PKG_VERSION").to_string();

    let info = InstanceInfo {
        pid,
        port,
        token: token.clone(),
        version: version.clone(),
    };
    let _ = info.save();

    let (tx, rx) = mpsc::channel::<IncomingIpcCommand>();
    std::thread::Builder::new()
        .name("vmd-ipc".to_string())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

                let mut reader = BufReader::new(match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => continue,
                });
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                    continue;
                }

                let response = match serde_json::from_str::<IpcEnvelope>(line.trim()) {
                    Ok(env) if env.token == token => match env.request {
                        IpcRequest::Ping => IpcResponse::Pong {
                            pid,
                            version: version.clone(),
                        },
                        other => {
                            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                            if tx
                                .send(IncomingIpcCommand {
                                    request: other,
                                    reply: reply_tx,
                                })
                                .is_ok()
                            {
                                reply_rx
                                    .recv_timeout(Duration::from_millis(1200))
                                    .unwrap_or_else(|_| IpcResponse::Ok {
                                        message: "Queued in VMD sidecar".to_string(),
                                    })
                            } else {
                                IpcResponse::Error {
                                    message: "VMD UI channel closed".to_string(),
                                }
                            }
                        }
                    },
                    Ok(_) => IpcResponse::Error {
                        message: "Invalid instance auth token".to_string(),
                    },
                    Err(e) => IpcResponse::Error {
                        message: format!("Malformed IPC payload: {e}"),
                    },
                };

                if let Ok(mut out_json) = serde_json::to_string(&response) {
                    out_json.push('\n');
                    let mut writer = stream;
                    let _ = writer.write_all(out_json.as_bytes());
                    let _ = writer.flush();
                }
            }
        })
        .ok()?;

    Some((rx, InstanceGuard { pid }))
}

/// Attempts to send a command to an already-running VMD GUI instance.
/// Returns `None` if no live VMD instance is reachable.
pub fn try_send_ipc(request: &IpcRequest, allow_foreground: bool) -> Option<IpcResponse> {
    let info = InstanceInfo::load()?;
    if info.pid == std::process::id() {
        return None;
    }

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), info.port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(160)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    if allow_foreground {
        crate::tray::allow_foreground_process(info.pid);
    }

    let envelope = IpcEnvelope {
        token: info.token,
        request: request.clone(),
    };
    let mut payload = serde_json::to_string(&envelope).ok()?;
    payload.push('\n');
    stream.write_all(payload.as_bytes()).ok()?;
    stream.flush().ok()?;

    let mut reader = BufReader::new(stream);
    let mut reply_line = String::new();
    reader.read_line(&mut reply_line).ok()?;
    if reply_line.trim().is_empty() {
        return None;
    }
    serde_json::from_str(reply_line.trim()).ok()
}
