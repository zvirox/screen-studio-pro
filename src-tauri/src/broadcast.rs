use crate::{
    app_state::{bad_state, reserve_broadcast},
    ipc::events::TauriEventSink,
    pipeline::{
        session::RecordingHandle,
        stats::{EventSink, SessionEvent},
    },
    util::error::{CoreError, IpcError},
};
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    phase: &'static str,
    elapsed_ms: u64,
    bitrate_kbps: Option<u64>,
    dropped_frames: Option<u64>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            phase: "idle",
            elapsed_ms: 0,
            bitrate_kbps: None,
            dropped_frames: None,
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
    let mut url = tauri::Url::parse(endpoint).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "rtmp" | "rtmps")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || endpoint.len() > 2048
        || key.is_empty()
        || key.len() > 1024
        || key.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    url.path_segments_mut()
        .map_err(|_| invalid())?
        .pop_if_empty()
        .push(key);
    Ok(url.into())
}

#[tauri::command]
pub async fn stream_start(
    app: tauri::AppHandle,
    endpoint: String,
    key: String,
    preset: String,
    kbps: u32,
) -> Result<(), IpcError> {
    let url = destination(&endpoint, &key)?;
    if !(500..=20000).contains(&kbps)
        || !crate::pipeline::presets::list()
            .iter()
            .any(|p| p.id == preset)
    {
        return Err(bad_state("Choose a supported stream profile and bitrate.").into());
    }
    let source = app
        .state::<crate::capture::CaptureHandle>()
        .active_id()
        .ok_or_else(|| bad_state("Select a capture source first."))?;
    reserve_broadcast(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Publisher>();
        let stopping = || state.update(|s| s.phase == "stopping");
        for attempt in 0..3 {
            if stopping() {
                break;
            }
            if attempt > 0 {
                state.update(|s| {
                    if s.phase != "stopping" {
                        s.phase = "reconnecting"
                    }
                });
                for _ in 0..10 {
                    if stopping() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            if stopping()
                || app
                    .state::<crate::capture::CaptureHandle>()
                    .active_id()
                    .as_ref()
                    != Some(&source)
            {
                break;
            }
            let handle = RecordingHandle::publisher(url.clone(), kbps);
            let sink = Arc::new(StreamEvents(app.clone()));
            if let Ok(info) = handle.start_publishing(&app, &preset, sink) {
                state.update(|s| {
                    if s.phase != "stopping" {
                        s.phase = "live"
                    }
                });
                while !stopping()
                    && handle.snapshot().is_some_and(|(_, _, ended)| !ended)
                    && app
                        .state::<crate::capture::CaptureHandle>()
                        .active_id()
                        .as_ref()
                        == Some(&source)
                {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = handle.stop(&info.recording_id);
            }
        }
        let final_state = state.update(|s| {
            s.phase = if s.phase == "stopping" {
                "idle"
            } else {
                "failed"
            };
            s.clone()
        });
        let _ = app.emit("stream-ended", final_state);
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
}
