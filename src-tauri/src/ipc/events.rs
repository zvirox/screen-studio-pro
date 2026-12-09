// Payload types are contract mirror until task 1.4's emitters construct them.
#![allow(dead_code)]

use serde::Serialize;

use crate::util::error::IpcError;

/* Typed event payloads — the streaming half of the API.md §3 surface.
Topics are the `evt://` targets (the `evt://` prefix is documentation
addressing; Tauri event names are the bare `domain/verb` string).
Cadence/coalescing law is ARCHITECTURE §6: throttling happens IN Rust
at the emit site per topic — payloads here are the wire shapes only.
Task 1.4 adds the throttled emitters that produce them. */

/// API.md event topics, as constants so producers can't typo a topic.
pub mod topic {
    pub const SHELL_ERROR: &str = "shell/error";
    pub const RECORDING_STARTED: &str = "recording/started";
    pub const RECORDING_TICK: &str = "recording/tick";
    pub const RECORDING_METERS: &str = "recording/meters";
    pub const RECORDING_STATS: &str = "recording/stats";
    pub const RECORDING_FLAGGED: &str = "recording/flagged";
    /// 9.3: a gapless auto-split boundary (on user-configured thresholds).
    pub const RECORDING_SPLIT: &str = "recording/split";
    pub const RECORDING_ERROR: &str = "recording/error";
    pub const RECORDING_FINISHED: &str = "recording/finished";
    pub const LIBRARY_UPDATED: &str = "library/updated";
    pub const SOURCE_LOST: &str = "source/lost";
    pub const DEVICE_CHANGED: &str = "device/changed";
    /// v1.14.0: broadcast publisher exit (Status payload, API §8).
    pub const STREAM_ENDED: &str = "stream/ended";
    /// v1.14.0: companion task started/finished (task id string payload).
    pub const COMPANION_HISTORY_CHANGED: &str = "companion/history-changed";
}

/// Emit one typed payload on a topic. Throttle wrappers join in task 1.4 —
/// until then nothing should call this on a hot path.
pub fn emit<T: Serialize + Clone>(
    app: &tauri::AppHandle,
    topic: &str,
    payload: T,
) -> Result<(), tauri::Error> {
    use tauri::Emitter;
    app.emit(topic, payload)
}

/* ---------- payload types ---------- */

/// API §4.1 native actions lack command replies; their failures carry the
/// authoritative post-action session liveness to the main window only.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellError {
    pub error: IpcError,
    pub recording_active: bool,
}

/// Recording phase carried by `recording/tick` (1 Hz, §3 rate law).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingPhase {
    Recording,
    Paused,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStarted {
    pub recording_id: String,
    pub encoder: String,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingTick {
    pub recording_id: String,
    pub elapsed_ms: u64,
    pub state: RecordingPhase,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Meter {
    pub envelope: [[f32; 2]; 16],
    pub rms: f32,
    pub peak: f32,
}

/// `recording/meters` — ≤30 Hz, coalesced in Rust (§3 / ARCHITECTURE §6).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingMeters {
    pub mic: Meter,
    pub desktop: Meter,
}

/// 12.1: the wire string for a drop class.
fn drop_class_str(class: crate::pipeline::drops::DropClass) -> &'static str {
    use crate::pipeline::drops::DropClass;
    match class {
        DropClass::None => "none",
        DropClass::Capture => "capture",
        DropClass::Encoder => "encoder",
    }
}

/// `recording/stats` — 0.5 Hz.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStats {
    pub fps: f64,
    pub dropped_frames: u64,
    pub bitrate_kbps: u64,
    pub encode_time_ms: f64,
    /// 11.4: gated integrated loudness (LUFS), None until a block gates.
    pub lufs: Option<f32>,
    /// 11.4: 4× oversampled true-peak (linear).
    pub true_peak: f32,
    /// 12.1: dominant drop cause — "none" | "capture" | "encoder".
    pub drop_class: String,
    /// 12.1: the dominant cause's share of the window's drops (0..1).
    pub drop_ratio: f32,
    /// 12.2: mean encode-stage latency over the window (µs).
    pub encode_latency_us: u64,
    /// v1.12.0: process resident set at emit time (bytes), null when
    /// unavailable. Additive — older consumers ignore it.
    pub rss_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub offset_ms: u64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingFlagged {
    pub recording_id: String,
    pub chapter: Chapter,
    /// 9.3: additive — the marker count on the take after this flag.
    pub chapter_count: usize,
}

/// `recording/split` — one gapless boundary; the payload describes the
/// SEGMENT THAT JUST CLOSED plus the path the child opened next.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSplit {
    pub recording_id: String,
    /// 1-based index of the NEW segment (the closed one was index - 1).
    pub segment_index: u32,
    pub path: String,
    pub duration_ms: u64,
    pub size_bytes: u64,
}

/// `recording/error` — the payload IS the API.md §1 standard error shape.
pub type RecordingError = IpcError;

/// The `recording/finished` library-row projection — mirrors DATABASE §2.1
/// `recordings` (the value-object JSON columns stay strings over the wire;
/// the frontend decodes where it consumes them).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRecording {
    pub id: i64,
    pub path: String,
    pub file_name: String,
    pub kind: String,
    pub container: String,
    pub status: String,
    pub duration_ms: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub size_bytes: u64,
    pub encoder: String,
    pub is_hw_encoder: bool,
    pub audio_json: Option<String>,
    pub chapter_json: Option<String>,
    /// 9.3: ordered segment metadata (NULL = a single segment).
    pub segment_json: Option<String>,
    pub thumb_path: Option<String>,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingFinished {
    pub recording_id: String,
    pub recording: LibraryRecording,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryUpdated {
    pub id: i64,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLost {
    pub source_id: String,
    pub reason: String,
}

/// PipeWire/V4L2 hotplug notice — debounced ≤1 Hz (§3 rate law).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceChanged {
    pub audio: bool,
    pub camera: bool,
}

/* ---------- the Tauri-backed sink + the session emitters (task 1.4) ---------- */

/// The Tauri-backed sink: the pipeline's domain events → the API §3
/// wire payloads on the webview bus.
///
/// Layering (ARCHITECTURE §2 tree law): the pipeline knows only
/// [`SessionEvent`](crate::pipeline::stats::SessionEvent); this module
/// owns the wire mapping and the emission.
#[cfg(feature = "encode")]
pub struct TauriEventSink {
    app: tauri::AppHandle,
}

#[cfg(feature = "encode")]
impl TauriEventSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

#[cfg(feature = "encode")]
impl crate::pipeline::stats::EventSink for TauriEventSink {
    fn emit(&self, event: crate::pipeline::stats::SessionEvent) {
        use crate::pipeline::stats::SessionEvent;
        match event {
            SessionEvent::Tick {
                recording_id,
                elapsed_ms,
                paused,
            } => {
                // 2.3: the phase rides the tick — gating from the session's
                // pause state, not inferred from elapsed.
                let _ = emit(
                    &self.app,
                    topic::RECORDING_TICK,
                    RecordingTick {
                        recording_id,
                        elapsed_ms,
                        state: if paused {
                            RecordingPhase::Paused
                        } else {
                            RecordingPhase::Recording
                        },
                    },
                );
            }
            SessionEvent::Stats(snapshot) => {
                let _ = emit(
                    &self.app,
                    topic::RECORDING_STATS,
                    RecordingStats {
                        fps: snapshot.fps,
                        dropped_frames: snapshot.dropped_frames,
                        bitrate_kbps: snapshot.bitrate_kbps,
                        encode_time_ms: snapshot.encode_time_ms,
                        lufs: snapshot.lufs,
                        true_peak: snapshot.true_peak,
                        drop_class: drop_class_str(snapshot.drop_class).to_string(),
                        drop_ratio: snapshot.drop_ratio,
                        encode_latency_us: snapshot.encode_latency_us,
                        rss_bytes: snapshot.rss_bytes,
                    },
                );
            }
            SessionEvent::Meters { mic, desktop } => {
                let _ = emit(
                    &self.app,
                    topic::RECORDING_METERS,
                    RecordingMeters {
                        mic: Meter {
                            rms: mic.rms,
                            peak: mic.peak,
                            envelope: mic.envelope,
                        },
                        desktop: Meter {
                            rms: desktop.rms,
                            peak: desktop.peak,
                            envelope: desktop.envelope,
                        },
                    },
                );
            }
            SessionEvent::Error(err) => {
                let _ = emit(&self.app, topic::RECORDING_ERROR, err);
                crate::tray::restore(&self.app);
                // Never query/join the worker from its own callback.
                crate::app_state::dispatch(&self.app, crate::app_state::Action::Refresh);
            }
        }
    }
}

/// `recording/started` — once per session, right after the session went
/// live (ARCHITECTURE §3.2 step 3).
#[cfg(feature = "encode")]
pub fn recording_started(app: &tauri::AppHandle, info: &crate::pipeline::session::StartInfo) {
    let _ = emit(
        app,
        topic::RECORDING_STARTED,
        RecordingStarted {
            recording_id: info.recording_id.clone(),
            encoder: info.encoder.backend.to_string(),
            started_at: info.started_at.clone(),
        },
    );
}

/// `recording/split` — additive event (API §3), fired by the session's
/// split callback at the moment the parent asks `ssp-mux` for a new path.
#[cfg(feature = "encode")]
pub fn recording_split(app: &tauri::AppHandle, info: &crate::pipeline::session::SplitInfo) {
    let _ = emit(
        app,
        topic::RECORDING_SPLIT,
        RecordingSplit {
            recording_id: info.recording_id.clone(),
            segment_index: info.segment_index,
            path: info.path.clone(),
            duration_ms: info.duration_ms,
            size_bytes: info.size_bytes,
        },
    );
}

/// `recording/finished` — once per session, after the trailer was
/// written (ARCHITECTURE §3.2 step 6).
#[cfg(feature = "encode")]
pub fn recording_finished(
    app: &tauri::AppHandle,
    recording_id: &str,
    outcome: &crate::pipeline::session::StopOutcome,
    id: i64,
    thumb_path: Option<String>,
    segment_json: Option<String>,
) {
    let _ = emit(
        app,
        topic::RECORDING_FINISHED,
        RecordingFinished {
            recording_id: recording_id.to_string(),
            recording: library_recording(outcome, id, thumb_path, segment_json),
        },
    );
}

/// `library/updated` — on every row change (API §3). The stop path emits
/// it right after the row upsert committed; deletes (trash) reuse it
/// with `deleted: true` (M14).
pub fn library_updated(app: &tauri::AppHandle, id: i64) {
    let _ = emit(
        app,
        topic::LIBRARY_UPDATED,
        LibraryUpdated { id, deleted: false },
    );
}

/// The library-index write form of a finalized take (task 1.6) — one
/// mapping so the store stays decoupled from pipeline types (§6 role
/// split stays at the connection level, not a type dependency).
#[cfg(feature = "encode")]
impl From<&crate::pipeline::session::StopOutcome> for crate::library::FinalizedRecording {
    fn from(outcome: &crate::pipeline::session::StopOutcome) -> Self {
        Self {
            path: outcome.path.display().to_string(),
            container: outcome
                .path
                .extension()
                .map(|ext| ext.to_string_lossy().into_owned())
                .unwrap_or_else(|| "mkv".to_string()),
            duration_ms: outcome.duration_ms,
            width: outcome.width,
            height: outcome.height,
            fps: outcome.fps,
            size_bytes: outcome.size_bytes,
            encoder: outcome.encoder.backend.to_string(),
            is_hw_encoder: outcome.encoder.is_hardware,
            created_at: outcome.started_at.clone(),
            updated_at: outcome.finished_at.clone(),
            audio_json: outcome.audio_json.clone(),
            chapter_json: outcome.chapter_json.clone(),
            // 9.3: the IPC layer fills this from TakeMeta before the upsert.
            segment_json: None,
            thumb_path: None, // 5.1 fills this in after thumbnail extraction
        }
    }
}

/// The `recording/finished` library-row projection (DATABASE §2.1) —
/// the shape mirrors one index row, with the upsert's row id in `id`
/// (task 1.6). The shape is complete so consumers can be written
/// against the final contract (API §5.2: the Rust truth is a superset
/// of what the webview must tolerate).
#[cfg(feature = "encode")]
pub fn library_recording(
    outcome: &crate::pipeline::session::StopOutcome,
    id: i64,
    thumb_path: Option<String>,
    segment_json: Option<String>,
) -> LibraryRecording {
    LibraryRecording {
        // The row id from the task-1.6 upsert (0 only if the index write
        // failed and the take was reported with a typed disk error).
        id,
        path: outcome.path.display().to_string(),
        file_name: outcome
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        // DATABASE §2.1 `kind` CHECK: recording | screenshot | stream-marker.
        kind: "recording".to_string(),
        container: outcome
            .path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mkv".to_string()),
        status: "ready".to_string(),
        duration_ms: outcome.duration_ms,
        width: Some(outcome.width),
        height: Some(outcome.height),
        fps: Some(outcome.fps),
        size_bytes: outcome.size_bytes,
        encoder: outcome.encoder.backend.to_string(),
        is_hw_encoder: outcome.encoder.is_hardware,
        // The JSON value columns: audio rides the take (2.1), chapters
        // (flow 7.2) and thumbnails (5.1) join later.
        audio_json: outcome.audio_json.clone(),
        chapter_json: outcome.chapter_json.clone(),
        segment_json,
        thumb_path,
        deleted_at: None,
        created_at: outcome.started_at.clone(),
        updated_at: outcome.finished_at.clone(),
    }
}

#[cfg(all(test, feature = "encode"))]
mod tests {
    use super::*;
    use crate::pipeline::session::StopOutcome;

    fn outcome() -> StopOutcome {
        StopOutcome {
            path: std::path::PathBuf::from("/home/u/Videos/SSP/first-rec.mkv"),
            duration_ms: 1_540,
            size_bytes: 402_117,
            width: 1920,
            height: 1080,
            fps: 60,
            encoder: crate::encode::EncoderInfo {
                backend: "x264",
                is_hardware: false,
            },
            started_at: "2026-11-02T10:00:00Z".to_string(),
            finished_at: "2026-11-02T10:00:02Z".to_string(),
            audio_json: None,   // 2.1: projection tests stay video-only
            chapter_json: None, // 2.5: chapter projection test added in 2.5
        }
    }

    #[test]
    fn the_finished_projection_carries_the_row_shape() {
        let row = library_recording(&outcome(), 17, None, None);
        assert_eq!(row.id, 17, "the upsert row id rides the finished payload");
        assert_eq!(row.path, "/home/u/Videos/SSP/first-rec.mkv");
        assert_eq!(row.file_name, "first-rec.mkv");
        assert_eq!(row.kind, "recording");
        assert_eq!(row.container, "mkv");
        assert_eq!(row.status, "ready");
        assert_eq!(row.duration_ms, 1_540);
        assert_eq!(row.width, Some(1920));
        assert_eq!(row.height, Some(1080));
        assert_eq!(row.fps, Some(60));
        assert_eq!(row.size_bytes, 402_117);
        assert_eq!(row.encoder, "x264");
        assert!(!row.is_hw_encoder);
        assert!(row.audio_json.is_none());
        assert!(row.chapter_json.is_none());
        assert!(row.segment_json.is_none(), "single segment → NULL");
        assert!(row.thumb_path.is_none());
        assert!(row.deleted_at.is_none());
        assert_eq!(row.created_at, "2026-11-02T10:00:00Z");
        assert_eq!(row.updated_at, "2026-11-02T10:00:02Z");
    }

    /// API §3 wire shapes — the Rust twin of `types/ipc.ts` (TESTING §1 P1:
    /// the mirror is the project's #1 silent breakage risk).
    #[test]
    fn the_finished_payload_matches_the_api_wire_shape() {
        let value = serde_json::to_value(RecordingFinished {
            recording_id: "rec_01hv4".to_string(),
            recording: library_recording(&outcome(), 17, None, None),
        })
        .expect("serialize");
        assert_eq!(value["recordingId"], "rec_01hv4");
        assert_eq!(value["recording"]["fileName"], "first-rec.mkv");
        assert_eq!(value["recording"]["durationMs"], 1_540);
        assert_eq!(value["recording"]["isHwEncoder"], false);
        assert_eq!(value["recording"]["thumbPath"], serde_json::Value::Null);
        assert_eq!(value["recording"]["id"], 17);
    }

    #[test]
    fn the_tick_payload_matches_the_api_wire_shape() {
        let value = serde_json::to_value(RecordingTick {
            recording_id: "rec_01hv4".to_string(),
            elapsed_ms: 2_000,
            state: RecordingPhase::Recording,
        })
        .expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "recordingId": "rec_01hv4",
                "elapsedMs": 2000,
                "state": "recording",
            })
        );
    }

    #[test]
    fn the_stats_payload_matches_the_api_wire_shape() {
        let value = serde_json::to_value(RecordingStats {
            fps: 59.8,
            dropped_frames: 0,
            bitrate_kbps: 12_100,
            encode_time_ms: 5.2,
            lufs: Some(-23.0),
            true_peak: 0.5,
            drop_class: "none".to_string(),
            drop_ratio: 0.0,
            encode_latency_us: 1200,
            rss_bytes: Some(132_120_576),
        })
        .expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "fps": 59.8,
                "droppedFrames": 0,
                "bitrateKbps": 12100,
                "encodeTimeMs": 5.2,
                "lufs": -23.0,
                "truePeak": 0.5,
                "dropClass": "none",
                "dropRatio": 0.0,
                "encodeLatencyUs": 1200,
                "rssBytes": 132120576,
            })
        );
    }

    /// API §3 P1: the additive `recording/split` topic and its camelCase
    /// wire names mirror `types/ipc.ts::RecordingSplitEvt`.
    #[test]
    fn the_split_payload_matches_the_api_wire_shape() {
        assert_eq!(topic::RECORDING_SPLIT, "recording/split");
        let value = serde_json::to_value(RecordingSplit {
            recording_id: "rec_01hv4".into(),
            segment_index: 2,
            path: "/v/second.mkv".into(),
            duration_ms: 1_800_000,
            size_bytes: 40_000,
        })
        .expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "recordingId": "rec_01hv4",
                "segmentIndex": 2,
                "path": "/v/second.mkv",
                "durationMs": 1_800_000,
                "sizeBytes": 40_000,
            })
        );
    }
}
