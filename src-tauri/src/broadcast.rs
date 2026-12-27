use crate::{
    app_state::{bad_state, reserve_broadcast},
    ipc::events::{TauriEventSink, topic},
    pipeline::{
        session::RecordingHandle,
        stats::{EventSink, SessionEvent},
    },
    util::error::{CoreError, IpcError},
};
use serde::Serialize;
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    phase: &'static str,
    elapsed_ms: u64,
    bitrate_kbps: Option<u64>,
    dropped_frames: Option<u64>,
    /// Audit B2: typed failure reason (`stream.auth` / `stream.dns` /
    /// `stream.tls` / `stream.refused` / `stream.connect_failed`) for the
    /// last failed publish attempt; `None` while connecting/live.
    reason: Option<&'static str>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            phase: "idle",
            elapsed_ms: 0,
            bitrate_kbps: None,
            dropped_frames: None,
            reason: None,
        }
    }
}
#[derive(Default)]
pub struct Publisher(Mutex<Status>);
impl Publisher {
    fn update<T>(&self, f: impl FnOnce(&mut Status) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
fn busy(phase: &str) -> bool {
    !matches!(phase, "idle" | "failed")
}
pub fn require_idle(app: &tauri::AppHandle) -> Result<(), CoreError> {
    if app.state::<Publisher>().update(|s| busy(s.phase)) {
        Err(bad_state("Stop the broadcast before changing the session."))
    } else {
        Ok(())
    }
}
pub fn reserve(app: &tauri::AppHandle) -> Result<(), CoreError> {
    app.state::<Publisher>().update(|s| {
        if busy(s.phase) {
            return Err(bad_state("A broadcast is already active."));
        }
        *s = Status {
            phase: "connecting",
            ..Default::default()
        };
        Ok(())
    })
}
pub fn cancel(app: &tauri::AppHandle) {
    app.state::<Publisher>().update(|s| {
        if busy(s.phase) {
            s.phase = "stopping"
        }
    });
}
#[tauri::command]
pub fn stream_status(app: tauri::AppHandle) -> Status {
    app.state::<Publisher>().update(|s| s.clone())
}
#[tauri::command]
pub fn stream_stop(app: tauri::AppHandle) {
    cancel(&app);
}

struct StreamEvents(tauri::AppHandle);
impl EventSink for StreamEvents {
    fn emit(&self, event: SessionEvent) {
        match event {
            SessionEvent::Meters { .. } => TauriEventSink::new(self.0.clone()).emit(event),
            SessionEvent::Tick { elapsed_ms, .. } => self
                .0
                .state::<Publisher>()
                .update(|s| s.elapsed_ms = elapsed_ms),
            SessionEvent::Stats(stats) => self.0.state::<Publisher>().update(|s| {
                s.bitrate_kbps = Some(stats.bitrate_kbps);
                s.dropped_frames = Some(stats.dropped_frames)
            }),
            _ => {}
        }
    }
}

fn destination(endpoint: &str, key: &str) -> Result<String, CoreError> {
    let invalid = || bad_state("Enter an RTMP or RTMPS server URL and a stream key.");
    // Audit B8: some ingest endpoints carry query strings (tokens), and
    // stream keys may contain `/` path separators that providers expect
    // raw — percent-encoding them as one segment (%2F) breaks those
    // receivers. Validate the parsed URL, then join textually: key goes
    // before any query string.
    let url = tauri::Url::parse(endpoint).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "rtmp" | "rtmps")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || endpoint.len() > 2048
        || key.is_empty()
        || key.len() > 1024
        || key.contains(['?', '#'])
        || key.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    let base = endpoint.trim_end_matches('/');
    let (path_part, query) = match base.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (base, None),
    };
    let joined = format!("{path_part}/{key}");
    Ok(match query {
        Some(q) => format!("{joined}?{q}"),
        None => joined,
    })
}

/// Audit B2: classify a publish failure into a typed reason the UI can
/// show (bad key vs DNS vs TLS vs refused look identical today). Best
/// effort over the §1 wire shape (code + human copy + details) — the raw
/// cause stays in tracing logs only.
fn classify_publish_error(err: &CoreError) -> &'static str {
    let text = serde_json::to_string(&err.to_ipc())
        .unwrap_or_default()
        .to_lowercase();
    let has = |needle: &str| text.contains(needle);
    if ["auth", "401", "403", "unauthorized", "credential"]
        .iter()
        .any(|k| has(k))
    {
        "stream.auth"
    } else if [
        "dns",
        "resolve",
        "name or service",
        "nodename",
        "name resolution",
    ]
    .iter()
    .any(|k| has(k))
    {
        "stream.dns"
    } else if ["tls", "ssl", "certificate"].iter().any(|k| has(k)) {
        "stream.tls"
    } else if [
        "refused",
        "connect",
        "timed out",
        "timeout",
        "unreachable",
        "network",
    ]
    .iter()
    .any(|k| has(k))
    {
        "stream.refused"
    } else {
        "stream.connect_failed"
    }
}

/// Audit B1: reconnect policy. The old loop allowed 3 attempts for the
/// whole broadcast lifetime — two drops early in a long stream doomed
/// it. Now: exponential backoff 1, 2, 4, 8… capped at 30 s, reset after
/// 60 s of sustained `live` time. Auth failures are terminal (see the
/// publish loop); other failures retry until the user stops.
#[derive(Default)]
struct RetryPolicy {
    failures: u32,
}

const SUSTAINED_LIVE: Duration = Duration::from_secs(60);

impl RetryPolicy {
    fn backoff(&self) -> Duration {
        let secs = 1u64.checked_shl(self.failures).unwrap_or(30).min(30);
        Duration::from_secs(secs.max(1))
    }
    fn note_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }
    fn note_sustained_live(&mut self, live: Duration) {
        if live >= SUSTAINED_LIVE {
            self.failures = 0;
        }
    }
    /// Audit finding 2: after this many consecutive failures without a
    /// sustained-live reset, the publish loop stops retrying (the
    /// broadcast reports `failed` instead of looping forever).
    fn exhausted(&self) -> bool {
        self.failures >= 10
    }
}

/// Sleep in short steps so `stream_stop` lands promptly (audit B7).
/// Returns true when stopping was requested during the wait.
fn sleep_interruptible(wait: Duration, stopping: &dyn Fn() -> bool) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        if stopping() {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return stopping();
        }
        std::thread::sleep(Duration::from_millis(100).min(deadline - now));
    }
}

#[tauri::command]
pub async fn stream_start(
    app: tauri::AppHandle,
    endpoint: String,
    key: String,
    preset: String,
    kbps: u32,
) -> Result<(), IpcError> {
    start(app, endpoint, key, preset, kbps)
        .await
        .map_err(IpcError::from)
}

/// The one publish entry behind `stream_start` and the external
/// `ssp.stream.start` tool (API §7/§8): destination validation,
/// profile/bitrate bounds, active-source requirement and the
/// recording⇄broadcast reservation live here so neither surface can
/// diverge. Returns once the publisher is spawned (phase `connecting`).
pub(crate) async fn start(
    app: tauri::AppHandle,
    endpoint: String,
    key: String,
    preset: String,
    kbps: u32,
) -> Result<(), CoreError> {
    let url = destination(&endpoint, &key)?;
    if !(500..=20000).contains(&kbps)
        || !crate::pipeline::presets::list()
            .iter()
            .any(|p| p.id == preset)
    {
        return Err(bad_state("Choose a supported stream profile and bitrate."));
    }
    let source = app
        .state::<crate::capture::CaptureHandle>()
        .active_id()
        .ok_or_else(|| bad_state("Select a capture source first."))?;
    reserve_broadcast(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Publisher>();
        let stopping = || state.update(|s| s.phase == "stopping");
        let source_changed = || {
            app.state::<crate::capture::CaptureHandle>()
                .active_id()
                .as_ref()
                != Some(&source)
        };
        let mut policy = RetryPolicy::default();
        let mut last_reason: Option<&'static str> = None;

        'publish: loop {
            if stopping() || source_changed() {
                break;
            }
            let handle = Arc::new(RecordingHandle::publisher(url.clone(), kbps));
            let (tx, rx) = channel();
            {
                let thread_handle = handle.clone();
                let thread_app = app.clone();
                let thread_preset = preset.clone();
                let thread_sink: Arc<dyn EventSink> = Arc::new(StreamEvents(app.clone()));
                // Detached connect thread (audit B7): start_publishing can
                // block for the connect ack (~7 s). The worker polls the
                // result channel so stream_stop lands promptly; if the
                // user stopped meanwhile, the thread stops its own handle
                // as soon as the connect resolves.
                std::thread::spawn(move || {
                    let result =
                        thread_handle.start_publishing(&thread_app, &thread_preset, thread_sink);
                    if let Ok(info) = &result {
                        let abandoning = thread_app
                            .state::<Publisher>()
                            .update(|s| s.phase == "stopping");
                        if abandoning {
                            let _ = thread_handle.stop(&info.recording_id);
                        }
                    }
                    let _ = tx.send(result.map(|info| info.recording_id));
                });
            }

            // Interruptible wait for the connect outcome.
            let mut started: Option<String> = None;
            loop {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(Ok(recording_id)) => {
                        started = Some(recording_id);
                        break;
                    }
                    Ok(Err(err)) => {
                        let reason = classify_publish_error(&err);
                        tracing::warn!(code = %err.code(), reason, "broadcast publish failed");
                        last_reason = Some(reason);
                        // Structured terminal decision (audit findings
                        // 2+3): the error's own retryable flag governs —
                        // classification above only LABELS the reason.
                        // Non-retryable errors (bad key, invalid
                        // endpoint, unsupported profile) will not fix
                        // themselves; retrying them forever looks alive
                        // in the UI while burning the connection.
                        if !err.retryable() || policy.exhausted() {
                            state.update(|s| s.reason = Some(reason));
                            break 'publish;
                        }
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if stopping() {
                            break 'publish;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break 'publish,
                }
            }

            let Some(recording_id) = started else {
                // Publish failed (retryable): backoff, then retry (B1),
                // unless the consecutive-failure budget is spent.
                if stopping() || source_changed() || policy.exhausted() {
                    break;
                }
                state.update(|s| {
                    if s.phase != "stopping" {
                        s.phase = "reconnecting";
                    }
                    s.reason = last_reason;
                });
                let wait = policy.backoff();
                policy.note_failure();
                if sleep_interruptible(wait, &stopping) {
                    break;
                }
                continue;
            };

            state.update(|s| {
                if s.phase != "stopping" {
                    s.phase = "live";
                }
                s.reason = None;
            });
            last_reason = None;
            let live_since = Instant::now();
            while !stopping()
                && handle.snapshot().is_some_and(|(_, _, ended)| !ended)
                && !source_changed()
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = handle.stop(&recording_id);
            policy.note_sustained_live(live_since.elapsed());
            if stopping() || source_changed() || policy.exhausted() {
                break;
            }
            state.update(|s| {
                if s.phase != "stopping" {
                    s.phase = "reconnecting";
                }
            });
            let wait = policy.backoff();
            policy.note_failure();
            if sleep_interruptible(wait, &stopping) {
                break;
            }
        }
        let failed = !stopping();
        let final_state = state.update(|s| {
            s.phase = if failed { "failed" } else { "idle" };
            s.reason = if failed { last_reason } else { None };
            s.clone()
        });
        let _ = app.emit(topic::STREAM_ENDED, final_state);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destinations_require_a_network_stream() {
        assert!(destination("file:///tmp/out", "test").is_err());
        assert!(destination("rtmp://user:password@localhost/live", "test").is_err());
        assert_eq!(
            destination("rtmp://127.0.0.1:1935/live/", "test").unwrap(),
            "rtmp://127.0.0.1:1935/live/test"
        );
    }

    #[test]
    fn destination_preserves_query_and_raw_key_slashes() {
        // Audit B8: ingest URLs may carry query tokens; keys with `/`
        // stay raw path separators (providers reject %2F).
        assert_eq!(
            destination("rtmps://ingest.example/live?token=abc", "k/ey").unwrap(),
            "rtmps://ingest.example/live/k/ey?token=abc"
        );
        assert!(destination("rtmp://host/live#frag", "k").is_err());
        assert!(destination("rtmp://host/live", "k?x=1").is_err());
    }

    #[test]
    fn publish_errors_classify_into_typed_reasons() {
        let auth = CoreError::portal("portal.denied", false, "401 Unauthorized");
        assert_eq!(classify_publish_error(&auth), "stream.auth");
        let dns = CoreError::pipewire("pipewire.stream_lost", true, "failed to resolve host");
        assert_eq!(classify_publish_error(&dns), "stream.dns");
        let tls = CoreError::encoder(
            "encoder.init_failed",
            false,
            "TLS certificate verify failed",
        );
        assert_eq!(classify_publish_error(&tls), "stream.tls");
        let refused = CoreError::disk("disk.write_failed", true, "connection refused by peer");
        assert_eq!(classify_publish_error(&refused), "stream.refused");
    }

    #[test]
    fn retry_policy_backs_off_and_resets_after_sustained_live() {
        let mut policy = RetryPolicy::default();
        let seq: Vec<u64> = (0..7)
            .map(|_| {
                let w = policy.backoff().as_secs();
                policy.note_failure();
                w
            })
            .collect();
        assert_eq!(seq, vec![1, 2, 4, 8, 16, 30, 30]);
        // Short live blip does not reset…
        policy.note_sustained_live(Duration::from_secs(10));
        assert_eq!(policy.backoff().as_secs(), 30);
        // …sustained live does.
        policy.note_sustained_live(Duration::from_secs(61));
        assert_eq!(policy.backoff().as_secs(), 1);
        // Audit finding 2: ten consecutive failures exhaust the budget;
        // a sustained-live reset restores it.
        let mut policy = RetryPolicy::default();
        for _ in 0..9 {
            policy.note_failure();
        }
        assert!(!policy.exhausted());
        policy.note_failure();
        assert!(policy.exhausted());
        policy.note_sustained_live(Duration::from_secs(61));
        assert!(!policy.exhausted());
    }
}
