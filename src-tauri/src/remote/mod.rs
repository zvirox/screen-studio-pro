//! Phase 14.2 — optional loopback-only companion control surface (API §8).
//!
//! UDS (§7) stays the default external bridge. This module binds `127.0.0.1`
//! only, when §2.6 `remote.enabled` is true, and calls the SAME shared tool
//! dispatcher in `starship_bridge`. No HTTP routes, no cloud, no media bytes.

pub mod ws;

use std::collections::{HashMap, HashSet};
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
    ]
}

struct Client {
    /// The writer task owns the WS sink; listeners only push text frames.
    tx: mpsc::UnboundedSender<String>,
    topics: HashSet<String>,
}

/// Shared connection registry. Event listeners (synchronous Tauri callbacks)
/// and WS reader tasks (async) both reach it through this lock.
#[derive(Default)]
pub(crate) struct ClientRegistry {
    next_id: AtomicU64,
    clients: Mutex<HashMap<u64, Client>>,
}

impl ClientRegistry {
    pub(crate) fn add(&self, tx: mpsc::UnboundedSender<String>) -> u64 {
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
            .is_some_and(|client| client.tx.send(frame).is_ok())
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
        // Only subscribers receive the topic; a dead connection is dropped
        // lazily, the writer task still owns the normal teardown.
        clients.retain(|_, client| {
            if client.topics.contains(topic) {
                client.tx.send(frame.clone()).is_ok()
            } else {
                true
            }
        });
    }
}

/// Managed service handle. Dropping it on app exit aborts the listener task
/// and removes the Tauri event listeners.
pub struct RemoteHandle {
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    listeners: Mutex<Vec<tauri::EventId>>,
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
            Ok(listener) => ws::serve(listener, invoker, clients).await,
            Err(err) => {
                tracing::warn!(%err, "companion listener could not enter the Tokio runtime")
            }
        }
    });
    app.manage(RemoteHandle {
        task: Mutex::new(Some(task)),
        listeners: Mutex::new(listeners),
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
        assert_eq!(all_topics().len(), 12);
        assert!(all_topics().contains(&topic::RECORDING_STATS));
        assert!(all_topics().contains(&topic::RECORDING_SPLIT));
    }

    #[test]
    fn registry_fans_out_only_to_subscribers() {
        let registry = ClientRegistry::default();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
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
}
