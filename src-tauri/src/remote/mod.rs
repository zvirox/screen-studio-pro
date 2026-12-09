//! Phase 14.2 — optional loopback-only companion control surface (API §8).
//!
//! UDS (§7) stays the default external bridge. This module binds `127.0.0.1`
//! only, when §2.6 `remote.enabled` is true, and calls the SAME shared tool
//! dispatcher in `starship_bridge`. No HTTP routes, no cloud, no media bytes.
//!
//! Audit S1 hardening: loopback alone is not a trust boundary for browsers
//! (any page can open a WebSocket to 127.0.0.1), so the handshake rejects
//! any `Origin` header and non-loopback `Host`, and every client must
//! present the per-run token (0600 file in `$XDG_RUNTIME_DIR/ssp/`) as its
//! first frame before any tool runs.

pub mod ws;

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri::{Listener, Manager};
use tokio::sync::mpsc;

use crate::ipc::events::topic;
use crate::util::error::CoreError;

/// The six §7 tools are shared verbatim (one dispatcher, API §7/§8).
pub use crate::starship_bridge::invoke_tool;

/// Every §3 topic a companion client may subscribe to. Mirrors API §3's
/// table; no new event shape is introduced here.
pub(crate) fn all_topics() -> &'static [&'static str] {
    &[
        topic::SHELL_ERROR,
        topic::RECORDING_STARTED,
        topic::RECORDING_TICK,
        topic::RECORDING_METERS,
        topic::RECORDING_STATS,
        topic::RECORDING_FLAGGED,
        topic::RECORDING_SPLIT,
        topic::RECORDING_ERROR,
        topic::RECORDING_FINISHED,
        topic::LIBRARY_UPDATED,
        topic::SOURCE_LOST,
        topic::DEVICE_CHANGED,
        topic::STREAM_ENDED,
        topic::COMPANION_HISTORY_CHANGED,
    ]
}

/// Audit S1: hard caps so one slow/dead client cannot grow memory without
/// bound (API §8 transport limits).
pub(crate) const MAX_CLIENTS: usize = 4;
pub(crate) const CLIENT_QUEUE_FRAMES: usize = 64;

struct Client {
    /// The writer task owns the WS sink; listeners only push text frames.
    /// Bounded: a slow reader drops meter frames first, then disconnects.
    tx: mpsc::Sender<String>,
    topics: HashSet<String>,
}

/// Per-run companion token: 32 random bytes, hex (64 chars). Written 0600
/// to `$XDG_RUNTIME_DIR/ssp/remote.token`; regenerated every boot.
pub(crate) fn generate_token() -> String {
    let mut buf = [0u8; 32];
    match std::fs::File::open("/dev/urandom") {
        Ok(mut f) => {
            let _ = f.read_exact(&mut buf);
        }
        Err(_) => {
            // Fallback mixing (urandom unavailable): time + pid + counter.
            let seeded = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0)
                ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            for (i, b) in buf.iter_mut().enumerate() {
                *b = ((seeded >> ((i % 8) * 8)) & 0xFF) as u8 ^ (i as u8).wrapping_mul(31);
            }
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn token_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("ssp").join("remote.token"))
}

fn write_token_file(path: &std::path::Path, token: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    use std::io::Write as _;
    file.write_all(token.as_bytes())
}

/// Shared connection registry. Event listeners (synchronous Tauri callbacks)
/// and WS reader tasks (async) both reach it through this lock.
#[derive(Default)]
pub(crate) struct ClientRegistry {
    next_id: AtomicU64,
    clients: Mutex<HashMap<u64, Client>>,
}

impl ClientRegistry {
    pub(crate) fn count(&self) -> usize {
        self.clients.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub(crate) fn add(&self, tx: mpsc::Sender<String>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        clients.insert(
            id,
            Client {
                tx,
                topics: HashSet::new(),
            },
        );
        id
    }

    pub(crate) fn set_topics(&self, id: u64, topics: HashSet<String>, subscribe: bool) -> bool {
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        let Some(client) = clients.get_mut(&id) else {
            return false;
        };
        if subscribe {
            client.topics.extend(topics);
        } else if topics.is_empty() {
            client.topics.clear();
        } else {
            client.topics.retain(|t| !topics.contains(t));
        }
        true
    }

    pub(crate) fn send(&self, id: u64, frame: String) -> bool {
        let clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        clients
            .get(&id)
            .is_some_and(|client| client.tx.try_send(frame).is_ok())
    }

    pub(crate) fn remove(&self, id: u64) {
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        clients.remove(&id);
    }

    /// Forward one §3 event to subscribed clients with the unchanged payload.
    pub(crate) fn broadcast(&self, topic: &str, payload: &str) {
        let payload: Value =
            serde_json::from_str(payload).unwrap_or_else(|_| Value::String(payload.to_owned()));
        let frame = json!({
            "type": "event",
            "topic": topic,
            "payload": payload,
        })
        .to_string();
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        // Audit S1 backpressure: only subscribers receive the topic. A full
        // queue drops live meter frames (lossy by design, API §6) but
        // disconnects on any other topic — a client that cannot keep up
        // with tick/stats must not silently lose control replies either.
        clients.retain(|_, client| {
            if !client.topics.contains(topic) {
                return true;
            }
            match client.tx.try_send(frame.clone()) {
                Ok(()) => true,
                Err(mpsc::error::TrySendError::Full(_))
                    if topic == crate::ipc::events::topic::RECORDING_METERS =>
                {
                    true
                }
                Err(_) => false,
            }
        });
    }
}

/// Managed service handle. Dropping it on app exit aborts the listener task
/// and removes the Tauri event listeners.
pub struct RemoteHandle {
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    listeners: Mutex<Vec<tauri::EventId>>,
    token_path: Option<PathBuf>,
}

/// Start the opt-in loopback server. A disabled setting, a busy port or a
/// missing settings state is non-fatal: the local UI never depends on it.
pub fn start(app: &tauri::AppHandle) -> Result<(), CoreError> {
    let (enabled, port) = {
        let store = app.state::<Mutex<crate::settings::SettingsStore>>();
        let settings = store.lock().unwrap_or_else(|p| p.into_inner());
        (settings.get().remote.enabled, settings.get().remote.port)
    };
    if !enabled {
        return Ok(());
    }

    let listener = ws::bind_loopback(port).map_err(|err| {
        CoreError::ipc(
            "ipc.task_failed",
            true,
            "Companion server could not bind its loopback port; local recording is unchanged.",
        )
        .with_details(json!({ "port": port, "cause": err.to_string() }))
    })?;
    listener.set_nonblocking(true).map_err(|err| {
        CoreError::ipc(
            "ipc.task_failed",
            true,
            "Companion server listener could not be made non-blocking.",
        )
        .with_details(json!({ "cause": err.to_string() }))
    })?;
    // `from_std` needs a Tokio reactor; `setup` runs synchronously before
    // the runtime context is installed. Convert inside the spawned task.

    // Audit S1: per-run token (0600, same-uid readable only). If the token
    // file cannot be written, refuse to serve rather than run unauthenticated.
    let token = generate_token();
    let token_file = token_path();
    if let Some(path) = &token_file {
        write_token_file(path, &token).map_err(|err| {
            CoreError::ipc(
                "ipc.task_failed",
                true,
                "Companion server token file could not be written; companion control stays off.",
            )
            .with_details(json!({ "path": path.to_string_lossy(), "cause": err.to_string() }))
        })?;
    } else {
        tracing::warn!("XDG_RUNTIME_DIR unset; companion token has no on-disk copy");
    }
    let auth_token = Arc::new(token);

    let clients = Arc::new(ClientRegistry::default());
    let mut listeners = Vec::new();
    for &topic_name in all_topics() {
        let clients = clients.clone();
        listeners.push(app.listen(topic_name, move |event| {
            clients.broadcast(topic_name, event.payload());
        }));
    }

    let invoker = ws::AppInvoker::new(app.clone());
    let task = tauri::async_runtime::spawn(async move {
        match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => ws::serve(listener, invoker, clients, auth_token).await,
            Err(err) => {
                tracing::warn!(%err, "companion listener could not enter the Tokio runtime")
            }
        }
    });
    app.manage(RemoteHandle {
        task: Mutex::new(Some(task)),
        listeners: Mutex::new(listeners),
        token_path: token_file,
    });
    tracing::info!(port, "loopback companion bridge listening");
    Ok(())
}

/// Clean-exit counterpart of `start` (called from `app_state::Action::Quit`).
pub fn shutdown(app: &tauri::AppHandle) {
    let Some(handle) = app.try_state::<RemoteHandle>() else {
        return;
    };
    if let Some(task) = handle.task.lock().unwrap_or_else(|p| p.into_inner()).take() {
        task.abort();
    }
    if let Some(path) = &handle.token_path {
        let _ = std::fs::remove_file(path);
    }
    for id in handle
        .listeners
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .drain(..)
    {
        app.unlisten(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_list_matches_api_section_3() {
        assert_eq!(all_topics().len(), 14);
        assert!(all_topics().contains(&topic::RECORDING_STATS));
        assert!(all_topics().contains(&topic::RECORDING_SPLIT));
        assert!(all_topics().contains(&topic::STREAM_ENDED));
        assert!(all_topics().contains(&topic::COMPANION_HISTORY_CHANGED));
    }

    #[test]
    fn registry_fans_out_only_to_subscribers() {
        let registry = ClientRegistry::default();
        let (tx1, mut rx1) = mpsc::channel(2);
        let (tx2, mut rx2) = mpsc::channel(2);
        let a = registry.add(tx1);
        let b = registry.add(tx2);
        assert!(registry.set_topics(a, HashSet::from(["recording/tick".into()]), true));
        registry.broadcast("recording/tick", "{\"elapsedMs\":1000}");
        assert!(rx1.try_recv().is_ok());
        assert!(rx2.try_recv().is_err());
        assert!(!registry.set_topics(999, HashSet::new(), false)); // unknown id
        assert!(registry.set_topics(b, HashSet::from(["recording/tick".into()]), true));
        registry.remove(a);
        assert!(!registry.send(a, "x".into()));
    }

    #[test]
    fn registry_drops_meters_but_disconnects_on_other_overflow() {
        let registry = ClientRegistry::default();
        let (tx, mut rx) = mpsc::channel(1);
        let id = registry.add(tx);
        assert!(registry.set_topics(
            id,
            HashSet::from(["recording/meters".into(), "recording/tick".into()]),
            true
        ));
        registry.broadcast("recording/meters", "{\"peak\":0.5}");
        // Queue full (1/1): the next meter frame is dropped, client kept.
        registry.broadcast("recording/meters", "{\"peak\":0.6}");
        assert!(rx.try_recv().is_ok(), "first meter frame delivered");
        // Refill, then a tick on a full queue disconnects the client.
        registry.broadcast("recording/tick", "{\"elapsedMs\":1}");
        registry.broadcast("recording/tick", "{\"elapsedMs\":2}");
        assert!(
            !registry.send(id, "gone".into()),
            "overflow on tick disconnects"
        );
    }

    #[test]
    fn tokens_are_64_hex_chars_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        assert!(token_path().is_some() || std::env::var_os("XDG_RUNTIME_DIR").is_none());
    }
}
