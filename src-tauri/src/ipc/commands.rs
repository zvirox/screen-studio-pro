use base64::Engine;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use tauri::{Manager, State};

use crate::capture::CaptureHandle;
use crate::library::LibraryHandle;
use crate::settings::SettingsStore;
use crate::util::error::{CoreError, IpcError};
/* #[tauri::command] handlers — thin per ARCHITECTURE §2: validate → delegate.
0.6 brought the handshake + capability probe; 0.7 adds `settings_get/set`
(API §2.6) over the TOML store. Command names are the `cmd://` verbs of
API.md §2 minus the prefix. */

/// The pinned IPC contract version — API §5.1: versioned as a whole; the
/// webview carries the same constant in `types/ipc.ts` and gates boot on it.
pub const IPC_CONTRACT_VERSION: &str = "1.18.0";

/// `cmd://ipc_hello` — minimal handshake returning the contract version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub ipc_contract: &'static str,
}

#[tauri::command]
pub fn ipc_hello() -> Hello {
    Hello {
        ipc_contract: IPC_CONTRACT_VERSION,
    }
}

/// API §4.1: automatic hiding is guarded against stale HUD creation.
#[tauri::command]
pub async fn window_hide(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    recording_id: Option<String>,
) -> Result<Value, IpcError> {
    if window.label() != "main" {
        return Err(CoreError::ipc(
            "ipc.bad_state",
            false,
            "Only the main window can hide itself.",
        )
        .into());
    }
    let host = crate::tray::host_available().await;
    crate::app_state::run(
        app,
        crate::app_state::Action::Hide { recording_id, host },
        false,
    )
    .await
    .map_err(Into::into)
}

/* ---------- system_capabilities (API §2.5) ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderBackend {
    Vaapi,
    Nvenc,
    X264,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderCapability {
    pub backend: EncoderBackend,
    pub is_hardware: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalStatus {
    pub screencast: bool,
    pub global_shortcuts: &'static str,
    pub compositor: String,
    /// M2: whether the compositor's portal offers window capture (SourceType::Window).
    /// Set conservatively at cold start; the UI hides the Window chip when false.
    pub window_capture: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub app: &'static str,
    pub ipc_contract: &'static str,
}

/// A0.2 (API v1.18.0): per-backend codec *library* presence. Distinct
/// from `encoders[].available` (the app's usable-backend truth): a codec
/// listed here exists in the linked FFmpeg, whether or not its backend
/// init path is wired. Consumers combine both.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecSet {
    pub h264: bool,
    pub hevc: bool,
    pub av1: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecMap {
    pub vaapi: CodecSet,
    pub nvenc: CodecSet,
    pub software: CodecSet,
}

/// A0.2: libavformat URL-protocol registration (streaming gates, A6).
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolMap {
    pub rtmp: bool,
    pub rtmps: bool,
    pub srt: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub encoders: Vec<EncoderCapability>,
    pub portal: PortalStatus,
    pub version: VersionInfo,
    pub codecs: CodecMap,
    pub protocols: ProtocolMap,
    pub virtual_camera: bool,
    pub echo_cancel_module: bool,
    pub input_access: bool,
    pub secret_service: bool,
}

/// A0.2 probe seam: encoder-by-name presence in the linked libavcodec.
/// Count-only builds have no FFmpeg — every probe reads false (the
/// documented API behaviour), never a fabricated true.
#[cfg(feature = "encode")]
fn encoder_present(name: &str) -> bool {
    ffmpeg_next::encoder::find_by_name(name).is_some()
}

#[cfg(not(feature = "encode"))]
fn encoder_present(_name: &str) -> bool {
    false
}

#[cfg(feature = "encode")]
fn protocol_present(name: &str) -> bool {
    // avio_find_protocol_name resolves a URL's registered protocol or
    // returns null; a synthetic loopback URL keeps this side-effect free.
    let url = format!("{name}://127.0.0.1/probe");
    let Ok(c_url) = std::ffi::CString::new(url) else {
        return false;
    };
    // SAFETY: c_url outlives the call; the returned pointer is only
    // null-checked, never dereferenced.
    unsafe { !ffmpeg_next::ffi::avio_find_protocol_name(c_url.as_ptr()).is_null() }
}

#[cfg(not(feature = "encode"))]
fn protocol_present(_name: &str) -> bool {
    false
}

/// A0.2 feature probes (filesystem truth, no side effects beyond the
/// open-and-drop input check, which consumes no events).
fn probe_virtual_camera() -> bool {
    std::path::Path::new("/sys/module/v4l2_loopback").exists()
}

fn probe_echo_cancel_module() -> bool {
    [
        "/usr/lib/pipewire-0.3/libpipewire-module-echo-cancel.so",
        "/usr/lib64/pipewire-0.3/libpipewire-module-echo-cancel.so",
        "/usr/lib/x86_64-linux-gnu/pipewire-0.3/libpipewire-module-echo-cancel.so",
        "/usr/local/lib/pipewire-0.3/libpipewire-module-echo-cancel.so",
    ]
    .iter()
    .any(|path| std::path::Path::new(path).exists())
}

fn probe_input_access() -> bool {
    let Ok(entries) = std::fs::read_dir("/dev/input") else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.file_name().to_string_lossy().starts_with("event")
            && std::fs::File::open(entry.path()).is_ok()
    })
}

fn probe_secret_service() -> bool {
    // gnome-keyring ships org.freedesktop.secrets.service; KDE's
    // ksecretd registers the same name via its compat service file
    // (live-verified 2026-12-14: NameHasOwner org.freedesktop.secrets).
    [
        "/usr/share/dbus-1/services/org.freedesktop.secrets.service",
        "/usr/share/dbus-1/services/org.kde.secretservicecompat.service",
    ]
    .iter()
    .any(|path| std::path::Path::new(path).exists())
}

// Cold-start probe (API §2.5). Real encoder detection for 3.3.
// VAAPI: check DRM render nodes. NVENC: probe libavcodec for h264_nvenc.
// x264: always available as the final fallback.
fn probe_capabilities() -> Capabilities {
    // VAAPI: check for DRM render nodes (prefer renderD128, fallback to any renderD*).
    let vaapi = std::path::Path::new("/dev/dri/renderD128").exists()
        || std::fs::read_dir("/dev/dri")
            .ok()
            .map(|mut dir| {
                dir.find(|e| {
                    e.as_ref()
                        .map(|e| e.file_name().to_string_lossy().starts_with("renderD"))
                        .unwrap_or(false)
                })
                .is_some()
            })
            .unwrap_or(false);

    // NVENC: probe libavcodec for h264_nvenc codec availability.
    // This is a cheap check — just codec existence, not full init.
    // Returns false for MVP — NVENC detection not yet implemented.
    let nvenc = false;

    // x264 is always available as the final fallback.
    let x264 = true;

    // Compose encoder list with hardware preference order: NVENC → VAAPI → x264
    let encoders = vec![
        EncoderCapability {
            backend: EncoderBackend::Nvenc,
            is_hardware: true,
            available: nvenc,
        },
        EncoderCapability {
            backend: EncoderBackend::Vaapi,
            is_hardware: true,
            available: vaapi,
        },
        EncoderCapability {
            backend: EncoderBackend::X264,
            is_hardware: false,
            available: x264,
        },
    ];

    let compositor = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();

    Capabilities {
        encoders,
        portal: PortalStatus {
            screencast: true,
            global_shortcuts: "partial",
            compositor: compositor.clone(),
            window_capture: compositor.contains("kde") || compositor.contains("plasma"),
        },
        version: VersionInfo {
            app: env!("CARGO_PKG_VERSION"),
            ipc_contract: IPC_CONTRACT_VERSION,
        },
        // A0.2: pure library-presence probes (see CodecSet doc); device
        // usability stays in `encoders[].available` above.
        codecs: CodecMap {
            vaapi: CodecSet {
                h264: encoder_present("h264_vaapi"),
                hevc: encoder_present("hevc_vaapi"),
                av1: encoder_present("av1_vaapi"),
            },
            nvenc: CodecSet {
                h264: encoder_present("h264_nvenc"),
                hevc: encoder_present("hevc_nvenc"),
                av1: encoder_present("av1_nvenc"),
            },
            software: CodecSet {
                h264: encoder_present("libx264"),
                hevc: encoder_present("libx265"),
                av1: encoder_present("libsvtav1"),
            },
        },
        protocols: ProtocolMap {
            rtmp: protocol_present("rtmp"),
            rtmps: protocol_present("rtmps"),
            srt: protocol_present("srt"),
        },
        virtual_camera: probe_virtual_camera(),
        echo_cancel_module: probe_echo_cancel_module(),
        input_access: probe_input_access(),
        secret_service: probe_secret_service(),
    }
}

/// `cmd://system_capabilities` — drives the encoder chip (§6.1) and the
/// frontend's boot gate (API §5.1).
#[tauri::command]
pub fn system_capabilities() -> Capabilities {
    probe_capabilities()
}

/* ---------- autoconfig_recommend (API §2.6, 12.3) ---------- */

/// The wire shape of a 12.3 auto-configuration recommendation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoConfigRecommendation {
    pub encoder: String,
    pub preset_id: String,
    pub reason: String,
}

/// `cmd://autoconfig_recommend` — the first-run wizard's default pick:
/// this machine's best encoder + a quality preset (PLAN 12.3).
#[tauri::command]
pub fn autoconfig_recommend() -> AutoConfigRecommendation {
    // Encoder probes are encode-only; a count-only build has no hardware
    // encoders, so it recommends the CPU default.
    let (vaapi, nvenc) = {
        #[cfg(feature = "encode")]
        {
            (
                crate::encode::vaapi_available().is_some(),
                crate::encode::nvenc_available(),
            )
        }
        #[cfg(not(feature = "encode"))]
        {
            (false, false)
        }
    };
    let capability = crate::pipeline::autoconfig::recommend(vaapi, nvenc);
    // 12.3: prefer the measured-fastest encoder when the empirical
    // benchmark produced samples; the capability pick stays the fallback
    // (and still decides the preset tier).
    #[cfg(feature = "encode")]
    if let Some(fastest) = crate::pipeline::autoconfig::pick_fastest(
        &crate::pipeline::autoconfig::benchmark_encoders(),
    ) {
        return AutoConfigRecommendation {
            encoder: fastest,
            preset_id: capability.preset_id,
            reason: "Measured fastest encoder (first-run benchmark)".into(),
        };
    }
    AutoConfigRecommendation {
        encoder: capability.encoder,
        preset_id: capability.preset_id,
        reason: capability.reason,
    }
}

/* ---------- replay_save (API §2.3, 13.2) ---------- */

/// `cmd://replay_save` — drain the instant-replay buffer and mux a video-only
/// highlight clip into `dir`; returns the clip path.
#[cfg(feature = "encode")]
#[tauri::command]
pub fn replay_save(dir: String, app: tauri::AppHandle) -> Result<Value, IpcError> {
    let handle = app.state::<crate::pipeline::session::RecordingHandle>();
    let dir = if dir.trim().is_empty() {
        crate::util::paths::videos_dir()
    } else {
        std::path::PathBuf::from(&dir)
    };
    let path = handle.replay_save(&dir).map_err(|err| err.to_ipc())?;
    Ok(Value::String(path.to_string_lossy().into_owned()))
}

/* ---------- presets_list (API §2.5, M11) ---------- */

// Presets resolve into the encode path (pipeline::presets is encode-gated),
// so the command only exists in encode builds — same law as recording_*.
#[cfg(feature = "encode")]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub fps: u32,
    pub height: u32,
    pub container: &'static str,
}

/// `cmd://presets_list` — the four static quality presets (API §2.5).
#[cfg(feature = "encode")]
#[tauri::command]
pub fn presets_list() -> Value {
    let presets: Vec<PresetEntry> = crate::pipeline::presets::list()
        .iter()
        .map(|p| PresetEntry {
            id: p.id,
            label: p.label,
            description: p.description,
            fps: p.fps,
            height: p.height,
            container: p.container,
        })
        .collect();
    serde_json::json!({ "presets": serde_json::to_value(presets).expect("static presets are plain JSON data") })
}

/// `cmd://settings_get` — returns one TOML section as JSON (API §2.6).
#[tauri::command]
pub fn settings_get(
    section: String,
    store: State<'_, Mutex<SettingsStore>>,
) -> Result<Value, IpcError> {
    // Lock poisoning means a thread panicked holding the store — recover the
    // inner value; the cache is plain data and still consistent.
    let store = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let settings = store.get();
    match section.as_str() {
        "capture" => {
            Ok(serde_json::to_value(&settings.capture).expect("Settings is plain JSON data"))
        }
        "audio" => Ok(serde_json::to_value(&settings.audio).expect("Settings is plain JSON data")),
        "files" => Ok(serde_json::to_value(&settings.files).expect("Settings is plain JSON data")),
        "shortcuts" => {
            Ok(serde_json::to_value(&settings.shortcuts).expect("Settings is plain JSON data"))
        }
        _ => Err(CoreError::settings(
            "settings.schema_mismatch",
            false,
            "Unknown settings section.",
        )
        .into()),
    }
}

/// `cmd://settings_set` — section-scoped partial merge (API §2.6); returns
/// the full merged settings.
#[tauri::command]
pub fn settings_set(
    patch: Value,
    store: State<'_, Mutex<SettingsStore>>,
) -> Result<Value, IpcError> {
    let mut store = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    store.apply_patch(&patch).map_err(|err| err.to_ipc())
}

/// `cmd://modules_list` — dynamic-module properties for the settings UI
/// (API §2.6, 14.1). Loads each ENABLED registry directory, reads every
/// module's `ParamSpec` descriptors, and seeds each value from the persisted
/// `[modules].params` override (falling back to the module default). Load
/// failures are non-fatal: a bad module is skipped, never an error reply.
#[cfg(feature = "encode")]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleParamView {
    name: String,
    /// `"float" | "int" | "bool"` — the frontend maps this to a control.
    kind: &'static str,
    min: f32,
    max: f32,
    default: f32,
    value: Value,
}

#[cfg(feature = "encode")]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleFileView {
    name: String,
    sha256: String,
    trusted: bool,
}

#[cfg(feature = "encode")]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleView {
    dir: String,
    enabled: bool,
    params: Vec<ModuleParamView>,
    /// Audit Phase 3: trust refusal / load-timeout reason for this dir
    /// (null when the directory loaded cleanly). Additive field.
    error: Option<String>,
    /// Audit Phase 3: trusted-directory `.so` files with their current
    /// SHA-256 and whether a recorded pin matches. Additive field.
    files: Vec<ModuleFileView>,
}

/// Audit B4: timeout for loading module metadata off the IPC thread. A
/// hanging `dlopen`/`init` in a worker thread cannot be killed, but the
/// reply must not block the UI forever — on timeout the directory
/// reports an error and no params.
#[cfg(feature = "encode")]
const MODULE_METADATA_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(feature = "encode")]
#[tauri::command]
pub fn modules_list(store: State<'_, Mutex<SettingsStore>>) -> Result<Value, IpcError> {
    let store = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    modules_view(store.get()).map_err(|err| err.to_ipc())
}

/// Load one directory's parameter specs on a worker thread with a
/// timeout (audit B4). Returns (specs, error).
#[cfg(feature = "encode")]
fn load_module_specs(
    dir: &std::path::Path,
    pins: &std::collections::BTreeMap<String, String>,
) -> (Vec<crate::capture::module::ParamSpec>, Option<String>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = dir.to_path_buf();
    let pins = pins.clone();
    std::thread::spawn(move || {
        let specs: Vec<crate::capture::module::ParamSpec> =
            crate::capture::module::load_dir(&dir, &pins)
                .iter()
                .flat_map(|h| h.params())
                .collect();
        let _ = tx.send(specs);
    });
    match rx.recv_timeout(MODULE_METADATA_TIMEOUT) {
        Ok(specs) => (specs, None),
        Err(_) => (Vec::new(), Some("module metadata load timed out".into())),
    }
}

/// Pure builder for [`modules_list`] (split out so it is unit-testable without
/// a Tauri `State`). Trust-inspects each enabled directory (audit S2 —
/// hashing only, no dlopen for the file list), then loads parameter
/// specs off-thread with a timeout (audit B4) and seeds values from the
/// persisted overrides. Load failures are non-fatal per directory: the
/// reply carries `error` instead of failing the whole list.
#[cfg(feature = "encode")]
pub(crate) fn modules_view(settings: &crate::settings::Settings) -> Result<Value, CoreError> {
    let mut out: Vec<ModuleView> = Vec::new();
    for entry in settings.modules.iter().filter(|e| e.enabled) {
        let dir = std::path::Path::new(&entry.dir);
        let (files, error) = match crate::capture::module::fingerprint_dir(dir) {
            Ok(map) => {
                let view_files: Vec<ModuleFileView> = map
                    .iter()
                    .map(|(name, hash)| ModuleFileView {
                        name: name.clone(),
                        sha256: hash.clone(),
                        trusted: entry.pins.get(name) == Some(hash),
                    })
                    .collect();
                (view_files, None)
            }
            Err(reason) => (Vec::new(), Some(reason)),
        };
        let mut params: Vec<ModuleParamView> = Vec::new();
        let mut error = error;
        if error.is_none() {
            let (specs, load_error) = load_module_specs(dir, &entry.pins);
            error = load_error;
            for spec in specs {
                let kind = match spec.kind {
                    crate::capture::module::ParamKind::Int => "int",
                    crate::capture::module::ParamKind::Bool => "bool",
                    crate::capture::module::ParamKind::Float => "float",
                };
                let value = entry
                    .params
                    .get(&spec.name)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!(spec.default));
                params.push(ModuleParamView {
                    name: spec.name,
                    kind,
                    min: spec.min,
                    max: spec.max,
                    default: spec.default,
                    value,
                });
            }
        }
        out.push(ModuleView {
            dir: entry.dir.clone(),
            enabled: entry.enabled,
            params,
            error,
            files,
        });
    }
    serde_json::to_value(out).map_err(|err| {
        CoreError::settings("settings.schema_mismatch", false, format!("modules: {err}"))
    })
}

/// `cmd://module_params_set` — persist dynamic-property overrides for one
/// registered module directory (API §2.6, 14.1). Body `{ dir, params }`;
/// returns the full merged settings. `modules` is a top-level registry, not a
/// settings section, so it has its own command (see `settings_set`).
#[cfg(feature = "encode")]
#[tauri::command]
pub fn module_params_set(
    dir: String,
    params: Value,
    store: State<'_, Mutex<SettingsStore>>,
) -> Result<Value, IpcError> {
    let map: std::collections::BTreeMap<String, Value> =
        serde_json::from_value(params).map_err(|_| {
            CoreError::settings(
                "settings.invalid_value",
                false,
                "params must be an object of name → number | bool.",
            )
        })?;
    let mut store = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    store
        .set_module_params(&dir, &map)
        .map_err(|err| err.to_ipc())
}

/// `cmd://prefs_get` — one key, or all with an empty key (API §2.6).
#[tauri::command]
pub fn prefs_get(key: String, library: State<'_, LibraryHandle>) -> Result<Value, IpcError> {
    library.prefs_get(&key).map_err(|err| err.to_ipc())
}

/// `cmd://prefs_set` — validated upsert into `ui_prefs` (API §2.6);
/// rate law (≤60 Hz batching) is the frontend's duty.
#[tauri::command]
pub fn prefs_set(
    key: String,
    value: Value,
    library: State<'_, LibraryHandle>,
) -> Result<Value, IpcError> {
    library.prefs_set(&key, &value).map_err(|err| err.to_ipc())
}

/// Core source selection shared by Tauri IPC and the Starship UDS bridge.
/// The portal picker owns the actual target; `target` stays a trace-only hint
/// per API §2.1, so no caller can claim a monitor it did not approve.
pub async fn select_source(
    kind: &str,
    target: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, CoreError> {
    let parsed = crate::capture::SourceKind::parse(kind).ok_or_else(capture_invalid_kind)?;
    if let Some(hint) = &target {
        tracing::debug!(hint = %hint, "target hint deferred to portal picker");
    }

    let source_id = crate::capture::new_source_id();
    let lost_id = source_id.clone();
    let app_for_lost = app.clone();
    let on_lost = move |reason: &str| {
        tracing::error!(source = %lost_id, reason, "capture source lost");
        crate::app_state::dispatch(&app_for_lost, crate::app_state::Action::Refresh);
        let _ = super::events::emit(
            &app_for_lost,
            super::events::topic::SOURCE_LOST,
            super::events::SourceLost {
                source_id: lost_id.clone(),
                reason: reason.to_string(),
            },
        );
    };

    let capture_state = app.state::<CaptureHandle>();
    capture_state.begin()?;
    // A0.3 headless gate: SSP_SYNTHETIC_SOURCE=1 (synthetic-source builds
    // only) substitutes the deterministic source for the portal picker —
    // ARCHITECTURE §5.3. The slot/begin/commit law is identical.
    #[cfg(feature = "synthetic-source")]
    if crate::capture::synthetic::env_enabled() {
        let session = crate::capture::synthetic::SyntheticSource::start(source_id);
        let mut selected = session.selected_reply();
        if parsed == crate::capture::SourceKind::Region {
            selected.kind = "region";
            selected.label = format!(
                "Region ({}×{})",
                selected.capabilities.width, selected.capabilities.height
            );
        }
        let reply = serde_json::to_value(&selected).expect("§2.1 reply is plain JSON");
        capture_state.commit(Box::new(session));
        crate::app_state::dispatch(&app, crate::app_state::Action::Refresh);
        return Ok(reply);
    }
    let portal_kind = if parsed == crate::capture::SourceKind::Region {
        crate::capture::SourceKind::Monitor
    } else {
        parsed
    };
    let result = match portal_kind {
        crate::capture::SourceKind::Monitor => {
            crate::capture::portal::select_monitor(source_id, on_lost).await
        }
        crate::capture::SourceKind::Window => {
            crate::capture::portal::select_window(source_id, on_lost).await
        }
        _ => Err(capture_invalid_kind()),
    };
    match result {
        Ok((session, mut reply)) => {
            if parsed == crate::capture::SourceKind::Region {
                reply.kind = "region";
                reply.label = format!(
                    "Region ({}×{})",
                    reply.capabilities.width, reply.capabilities.height
                );
            }
            let reply = serde_json::to_value(&reply).expect("§2.1 reply is plain JSON");
            capture_state.commit(Box::new(session));
            crate::app_state::dispatch(&app, crate::app_state::Action::Refresh);
            Ok(reply)
        }
        Err(err) => {
            capture_state.abort();
            Err(err)
        }
    }
}

/// `cmd://source_select` (API §2.1) — thin Tauri wrapper over the shared
/// portal selection law used by the Starship bridge too.
#[tauri::command]
pub async fn source_select(
    kind: String,
    target: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, IpcError> {
    select_source(&kind, target, app)
        .await
        .map_err(|err| err.to_ipc())
}

/// `cmd://source_release` (API §2.1) — end the portal session / free the
/// PipeWire stream. Idempotent on an unknown/absent id; `portal.busy` only
/// for a still-starting or different active session (the recording-active
/// check joins with task 1.4's session guard).
#[tauri::command]
pub async fn source_release(source_id: String, app: tauri::AppHandle) -> Result<Value, IpcError> {
    crate::app_state::run(app, crate::app_state::Action::Release(source_id), false)
        .await
        .map_err(Into::into)
}

/// `cmd://source_region_set` (API §2.1) — set/adjust the crop rect for
/// region mode (M3). The rect is in the source's native coordinate space
/// (the monitor's geometry). Arrow-key adjustable per DESIGN §7.4.
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn source_region_set(
    source_id: String,
    rect: RegionRectInput,
    capture_state: State<'_, CaptureHandle>,
) -> Result<Value, IpcError> {
    if !capture_state.is_active_source(&source_id) {
        return Err(CoreError::capture(
            "capture.region_invalid",
            false,
            "No active capture session for that source id.",
        )
        .into());
    }
    if rect.w == 0 || rect.h == 0 {
        return Err(CoreError::capture(
            "capture.region_invalid",
            false,
            "Region width and height must be positive.",
        )
        .into());
    }
    let geometry = capture_state
        .active_geometry_if_matches(&source_id)
        .ok_or_else(|| {
            CoreError::capture(
                "capture.region_invalid",
                false,
                "Source geometry not available.",
            )
        })?;
    if rect.x + rect.w > geometry.0 || rect.y + rect.h > geometry.1 {
        return Err(CoreError::capture(
            "capture.region_invalid",
            false,
            "Region rect exceeds source bounds.",
        )
        .into());
    }
    capture_state.set_region_rect(Some(crate::capture::RegionRect {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
    }));
    Ok(serde_json::json!({ "ok": true }))
}

#[cfg(feature = "encode")]
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionRectInput {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

/// `cmd://source_region_clear` (API §2.1) — clear the region crop rect,
/// returning to full-source capture.
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn source_region_clear(
    source_id: String,
    capture_state: State<'_, CaptureHandle>,
) -> Result<Value, IpcError> {
    if !capture_state.is_active_source(&source_id) {
        return Err(CoreError::capture(
            "capture.region_invalid",
            false,
            "No active capture session for that source id.",
        )
        .into());
    }
    capture_state.set_region_rect(None);
    Ok(serde_json::json!({ "ok": true }))
}

fn capture_invalid_kind() -> CoreError {
    CoreError::capture(
        "capture.invalid_kind",
        false,
        "That source kind isn't available in this build. Monitor capture is ready; window and region capture arrive in a later update.",
    )
}

/// `cmd://source_preview` (API §2.1, task 3.5) — the latest preview still
/// for a live source. Thin wrapper over `preview_still_reply` so the
/// reply logic stays testable without a Tauri runtime.
#[tauri::command]
pub fn source_preview(
    source_id: String,
    capture_state: State<'_, CaptureHandle>,
) -> Result<Value, IpcError> {
    preview_still_reply(&source_id, &capture_state).map_err(|err| err.to_ipc())
}

fn preview_still_reply(source_id: &str, capture: &CaptureHandle) -> Result<Value, CoreError> {
    let mailbox = capture
        .preview_mailbox_if_matches(source_id)
        .ok_or_else(preview_not_ready)?;
    let (frame, captured_at_ms) = mailbox.latest().ok_or_else(preview_not_ready)?;
    let still = crate::capture::preview::encode_still(&frame)?;
    Ok(serde_json::json!({
        "jpegBase64": base64::engine::general_purpose::STANDARD.encode(&still.jpeg),
        "width": still.width,
        "height": still.height,
        "capturedAtMs": captured_at_ms,
    }))
}

fn preview_not_ready() -> CoreError {
    // Retryable: the webview's next ≤8fps poll may find a frame. Poll
    // failures never toast (API §2.1) — the education slot stays until
    // the first still lands.
    CoreError::ipc(
        "ipc.bad_state",
        true,
        "No preview is available for that source yet.",
    )
}

/* ---------- camera viewer (API §2.2, task 4.1) ---------- */

/// `cmd://camera_list_devices` — the sysfs-enumerated capture nodes,
/// grouped per camera (the UVC metadata node never surfaces).
#[cfg(feature = "encode")]
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraDeviceEntry {
    pub id: String,
    pub label: String,
    pub is_default: bool,
}

#[cfg(feature = "encode")]
#[tauri::command]
pub fn camera_list_devices() -> Value {
    let devices: Vec<CameraDeviceEntry> = crate::capture::list_devices()
        .into_iter()
        .map(|d| CameraDeviceEntry {
            id: d.id,
            label: d.label,
            is_default: d.is_default,
        })
        .collect();
    serde_json::json!({ "devices": serde_json::to_value(devices).expect("plain JSON data") })
}

/// `cmd://camera_open` (API §2.2) — open the V4L2 device and return the
/// preview handle once the reader decoded its first frame.
#[cfg(feature = "encode")]
#[tauri::command]
pub fn camera_open(
    device_id: String,
    camera_state: State<'_, crate::capture::CameraHandle>,
) -> Result<Value, IpcError> {
    let (camera_id, width, height) = camera_state.open(&device_id).map_err(|err| err.to_ipc())?;
    Ok(serde_json::json!({
        "cameraId": camera_id,
        "width": width,
        "height": height,
    }))
}

/// `cmd://camera_close` (API §2.2) — idempotent: no open camera or an
/// unknown id still succeeds.
#[cfg(feature = "encode")]
#[tauri::command]
pub fn camera_close(
    camera_id: String,
    camera_state: State<'_, crate::capture::CameraHandle>,
) -> Result<Value, IpcError> {
    camera_state.close(Some(&camera_id));
    Ok(serde_json::json!({ "ok": true }))
}

/// `cmd://camera_preview` (API §2.2, task 4.1) — the latest camera still:
/// the SAME §2.1 reply shape as `source_preview` (JPEG ≤640px + stamp),
/// served from the camera's own mailbox. Not-ready polls are retryable
/// `ipc.bad_state` and never toast (the 3.5 polling law).
#[cfg(feature = "encode")]
#[tauri::command]
pub fn camera_preview(
    camera_id: String,
    camera_state: State<'_, crate::capture::CameraHandle>,
) -> Result<Value, IpcError> {
    let mailbox = camera_state
        .mailbox_if_matches(&camera_id)
        .ok_or_else(preview_not_ready)?;
    let (frame, captured_at_ms) = mailbox.latest().ok_or_else(preview_not_ready)?;
    let still = crate::capture::preview::encode_still(&frame)?;
    Ok(serde_json::json!({
        "jpegBase64": base64::engine::general_purpose::STANDARD.encode(&still.jpeg),
        "width": still.width,
        "height": still.height,
        "capturedAtMs": captured_at_ms,
    }))
}

/* ---------- audio devices (API §2.2, task 2.1) ---------- */

/// `cmd://audio_list_devices` — PipeWire mics + sink outputs with
/// defaults marked. Flag ⚠ (API §2.2): devices are system state — the
/// reply is a snapshot; callers re-list after plugging/unplugging.
/// Enumeration failures are typed `pipewire.audio_enum_failed` (§1).
#[tauri::command]
pub fn audio_list_devices() -> Result<Value, IpcError> {
    let mics = crate::capture::audio::list_mics().map_err(|err| err.to_ipc())?;
    let desktop = crate::capture::audio::list_desktop_outputs().map_err(|err| err.to_ipc())?;
    Ok(serde_json::json!({ "mics": mics, "desktop": desktop }))
}

/// `cmd://audio_set_channel` (API §2.2) — enable/mute a channel, pick a
/// device, set level (0–100); persisted through the settings store (⚠:
/// settings_set path, not a DB row). A concrete `deviceId` is validated
/// against the LIVE system before persisting: a miss is
/// `pipewire.audio_device_gone`, an enumeration failure is
/// `pipewire.audio_enum_failed`. JSON `null` = clear back to the system
/// default (nothing to validate — the store treats it the same way).
#[tauri::command]
pub fn audio_set_channel(
    channel: String,
    enabled: Option<bool>,
    muted: Option<bool>,
    device_id: Option<Value>,
    level: Option<u8>,
    store: State<'_, Mutex<SettingsStore>>,
) -> Result<Value, IpcError> {
    if let Some(id) = device_id.as_ref().and_then(Value::as_str) {
        let exists = match channel.as_str() {
            "mic" => crate::capture::audio::mic_exists(id).map_err(|err| err.to_ipc())?,
            "desktop" => crate::capture::audio::sink_exists(id).map_err(|err| err.to_ipc())?,
            // Unknown channels fail in the store with settings.invalid_value.
            _ => true,
        };
        if !exists {
            return Err(CoreError::pipewire(
                "pipewire.audio_device_gone",
                false,
                "That audio device is not available. Pick another in Settings.",
            )
            .into());
        }
    }
    let mut guard = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .apply_audio_channel(&channel, enabled, muted, device_id, level)
        .map_err(|err| err.to_ipc())?;
    Ok(serde_json::json!({ "ok": true }))
}

/* ---------- recording session (API §2.3, task 1.3) ---------- */

/// `cmd://recording_start` (API §2.3) — wire source→bus→encode→mux for
/// the active monitor source. Thin by tree law: state checks here, the
/// whole pipeline dance lives in pipeline/session.rs. Task 1.3 scope
/// (API §2.3 note): video-only monitor recording; the other body fields
/// are contract-shaped but not honored until their PLAN tasks land.
#[cfg(feature = "encode")]
// The parameter list IS the API §2.3 body (6 wire fields) plus the two
// Tauri managed states — the contract fixes the shape, so the lint is
// acknowledged here rather than reshaping the command.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn recording_start(
    source_id: String,
    region_rect: Option<crate::capture::RegionRect>,
    audio: Option<Vec<Value>>,
    camera_id: Option<String>,
    preset_id: Option<String>,
    output_dir: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, IpcError> {
    let _ = (audio, preset_id); // 1.3 scope note — camera_id is honoured by 4.3
    crate::app_state::run(
        app,
        crate::app_state::Action::Start {
            source_id: Some(source_id),
            output_dir,
            region_rect,
            camera_id,
        },
        false,
    )
    .await
    .map_err(Into::into)
}

/// `cmd://recording_pause` / `cmd://recording_resume` (API §2.3) — state
/// transitions on the live take; the reply carries the new phase verbatim
/// and the tick stream flips to `paused` at the next 1 Hz beat (API §3).
/// Contract errors: `ipc.bad_state` (not recording / not paused) — the
/// session-level matrix (session.rs) owns the law; these stay thin
/// (validate → delegate, ARCHITECTURE §2).
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn recording_pause(
    recording_id: String,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Value, IpcError> {
    crate::app_state::run(
        app,
        crate::app_state::Action::Pause(recording_id),
        window.label() == "hud",
    )
    .await
    .map_err(Into::into)
}

#[cfg(feature = "encode")]
#[tauri::command]
pub async fn recording_resume(
    recording_id: String,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Value, IpcError> {
    crate::app_state::run(
        app,
        crate::app_state::Action::Resume(recording_id),
        window.label() == "hud",
    )
    .await
    .map_err(Into::into)
}

/// Shared flag law for Tauri IPC and the Starship UDS bridge.
#[cfg(feature = "encode")]
pub async fn flag_recording(
    recording_id: String,
    label: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, CoreError> {
    let chapter = app
        .state::<crate::pipeline::session::RecordingHandle>()
        .flag(&recording_id, label.clone())?;
    let label = chapter.label.clone();
    // 9.3: additive count — the HUD keeps using `chapter`; new consumers
    // can read `chapterCount` without a breaking shape change.
    let chapter_count = app
        .state::<crate::pipeline::session::RecordingHandle>()
        .chapter_count();
    super::events::emit(
        &app,
        super::events::topic::RECORDING_FLAGGED,
        super::events::RecordingFlagged {
            recording_id: recording_id.clone(),
            chapter: super::events::Chapter {
                offset_ms: chapter.offset_ms,
                label: chapter.label,
            },
            chapter_count,
        },
    )
    .map_err(|_| {
        CoreError::ipc(
            "ipc.bad_state",
            false,
            "The recording flag could not be recorded.",
        )
    })?;
    Ok(serde_json::json!({
        "chapter": {
            "offsetMs": chapter.offset_ms,
            "label": label,
        },
        "chapterCount": chapter_count,
    }))
}

/// `cmd://recording_flag` (API §2.3 / flow 7.2) — append a chapter marker
/// at the take's current recording-relative time. The label defaults to
/// `flag-N` (N = 1-based marker count on this take). Emits `recording/flagged`
/// at the same instant the marker lands so the HUD can react immediately.
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn recording_flag(
    recording_id: String,
    label: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, IpcError> {
    flag_recording(recording_id, label, app)
        .await
        .map_err(Into::into)
}

/// `cmd://recording_add_chapter` (API §2.3, Phase 9.3) — an ADDITIVE alias of
/// `recording_flag`. The HUD keeps its existing `recording_flag` wiring; new
/// automation can use the chapter-named verb. Same reply, same event, same
/// authoritative DB `chapter_json` — two names, one law.
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn recording_add_chapter(
    recording_id: String,
    label: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, IpcError> {
    flag_recording(recording_id, label, app)
        .await
        .map_err(Into::into)
}

/// `cmd://shortcuts_apply` (API §2.7) — register global shortcuts via the
/// portal; returns { granted, denied }.
#[tauri::command]
pub async fn shortcuts_apply(
    bindings: Vec<ShortcutBinding>,
    app: tauri::AppHandle,
    store: State<'_, Mutex<SettingsStore>>,
) -> Result<Value, IpcError> {
    // Persist shortcuts to settings store.
    let patch = serde_json::json!({
        "shortcuts": {
            "quickRecord": bindings
                .iter()
                .find(|b| b.action == "toggle_record")
                .map(|b| b.combo.clone())
                .unwrap_or_default(),
            "pause": bindings
                .iter()
                .find(|b| b.action == "pause")
                .map(|b| b.combo.clone())
                .unwrap_or_default(),
            "stop": bindings
                .iter()
                .find(|b| b.action == "stop")
                .map(|b| b.combo.clone())
                .unwrap_or_default(),
        }
    });
    store
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .apply_patch(&patch)
        .map_err(|err| err.to_ipc())?;

    // Audit G1/B3: the portal session lives in ShortcutService (managed
    // state) and its Activated stream routes through app_state::dispatch
    // like the tray. Dropping the session here (the old code) killed the
    // bindings the moment this command returned.
    let granted = app
        .state::<crate::shortcuts::ShortcutService>()
        .bind(
            app.clone(),
            bindings
                .iter()
                .map(|b| (b.action.clone(), b.combo.clone()))
                .collect(),
        )
        .await
        .map_err(|err| err.to_ipc())?;

    let denied: Vec<String> = bindings
        .iter()
        .filter(|b| !granted.contains(&b.action))
        .map(|b| b.action.clone())
        .collect();

    Ok(serde_json::json!({ "granted": granted, "denied": denied }))
}

/// Shortcut binding payload (API §2.7).
#[derive(Debug, Clone, Deserialize)]
pub struct ShortcutBinding {
    pub action: String,
    pub combo: String,
}

/// `cmd://recording_stop` (API §2.3) — flush + trailer + join; the reply's
/// `recording` object carries only the fields that exist before the
/// library row (1.6). Contract errors: `ipc.bad_state`, `disk.*`.
#[cfg(feature = "encode")]
#[tauri::command]
pub async fn recording_stop(
    recording_id: String,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Value, IpcError> {
    crate::app_state::run(
        app,
        crate::app_state::Action::Stop(Some(recording_id)),
        window.label() == "hud",
    )
    .await
    .map_err(Into::into)
}

/// `cmd://library_list` (API §2.4, task 5.2) — paged library grid query.
#[cfg(feature = "encode")]
#[tauri::command]
#[allow(dead_code)]
pub async fn library_list(
    limit: Option<i64>,
    offset: Option<i64>,
    filter: Option<Value>,
    sort: Option<Value>,
    library: State<'_, crate::library::LibraryHandle>,
) -> Result<Value, IpcError> {
    let limit = limit.unwrap_or(50).clamp(1, 100);
    let offset = offset.unwrap_or(0).max(0);

    let f = filter.unwrap_or_else(|| serde_json::json!({}));
    let s =
        sort.unwrap_or_else(|| serde_json::json!({ "field": "created_at", "direction": "desc" }));

    let filter = crate::library::LibraryListFilter {
        status: f
            .get("status")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        kind: f
            .get("kind")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        search: f
            .get("search")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    };
    let sort = crate::library::LibraryListSort {
        field: s
            .get("field")
            .and_then(|v| v.as_str())
            .unwrap_or("created_at")
            .to_string(),
        direction: s
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("desc")
            .to_string(),
    };

    let (items, total) = library.library_list(filter, sort, limit, offset)?;

    Ok(serde_json::json!({
        "total": total,
        "items": items.into_iter().map(|it| serde_json::json!({
            "id": it.id,
            "path": it.path,
            "fileName": it.file_name,
            "kind": it.kind,
            "container": it.container,
            "status": it.status,
            "durationMs": it.duration_ms,
            "width": it.width,
            "height": it.height,
            "fps": it.fps,
            "sizeBytes": it.size_bytes,
            "encoder": it.encoder,
            "isHwEncoder": it.is_hw_encoder == 1,
            "audioJson": it.audio_json,
            "chapterJson": it.chapter_json,
            "segmentJson": it.segment_json,
            "thumbPath": it.thumb_path,
            "deletedAt": it.deleted_at,
            "createdAt": it.created_at,
            "updatedAt": it.updated_at,
        })).collect::<Vec<_>>(),
        "page": { "limit": limit, "offset": offset },
    }))
}

/// `cmd://library_get` (API §2.4, task 5.2) — fetch a single library row.
#[cfg(feature = "encode")]
#[tauri::command]
#[allow(dead_code)]
pub async fn library_get(
    id: i64,
    library: State<'_, crate::library::LibraryHandle>,
) -> Result<Value, IpcError> {
    let row = library.library_get(id)?;
    match row {
        Some(it) => Ok(serde_json::json!({
            "id": it.id,
            "path": it.path,
            "fileName": it.file_name,
            "kind": it.kind,
            "container": it.container,
            "status": it.status,
            "durationMs": it.duration_ms,
            "width": it.width,
            "height": it.height,
            "fps": it.fps,
            "sizeBytes": it.size_bytes,
            "encoder": it.encoder,
            "isHwEncoder": it.is_hw_encoder == 1,
            "audioJson": it.audio_json,
            "chapterJson": it.chapter_json,
            "segmentJson": it.segment_json,
            "thumbPath": it.thumb_path,
            "deletedAt": it.deleted_at,
            "createdAt": it.created_at,
            "updatedAt": it.updated_at,
        })),
        None => Err(CoreError::ipc(
            "library.not_found",
            false,
            "No recording with that id exists.",
        )
        .into()),
    }
}

/// `cmd://library_delete` (API §2.4, task 5.2) — soft-delete a library row.
#[cfg(feature = "encode")]
#[tauri::command]
#[allow(dead_code)]
pub async fn library_delete(
    id: i64,
    mode: Option<String>,
    library: State<'_, crate::library::LibraryHandle>,
) -> Result<Value, IpcError> {
    // Audit Phase 4: "trash" (default in the UI) moves media+segments+
    // thumbnail to the desktop trash, then soft-deletes the row;
    // "library" (omitted = back-compat) only soft-deletes the row.
    match mode.as_deref() {
        None | Some("library") => {
            library.library_delete(id)?;
            Ok(serde_json::json!({ "ok": true, "freedBytes": 0, "trashed": false }))
        }
        Some("trash") => {
            let files = library.deletion_files(id)?;
            let freed = crate::util::trash::trash_paths(&files)?;
            library.library_delete(id)?;
            Ok(serde_json::json!({ "ok": true, "freedBytes": freed, "trashed": true }))
        }
        Some(_) => Err(CoreError::ipc("ipc.bad_state", false, "Unknown delete mode.").to_ipc()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity seed (TESTING §1 P1): the wire names must match API.md §2.5.
    #[test]
    fn hello_carries_the_pinned_contract() {
        let v = serde_json::to_value(ipc_hello()).unwrap();
        assert_eq!(v["ipcContract"], IPC_CONTRACT_VERSION);
    }

    #[test]
    fn capabilities_list_all_three_backends_with_version() {
        let v = serde_json::to_value(probe_capabilities()).unwrap();
        let backends: Vec<&str> = v["encoders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["backend"].as_str().unwrap())
            .collect();
        assert_eq!(backends, ["nvenc", "vaapi", "x264"]);
        assert_eq!(v["version"]["ipcContract"], IPC_CONTRACT_VERSION);
        assert_eq!(v["version"]["app"], env!("CARGO_PKG_VERSION"));
        assert!(v["portal"]["compositor"].is_string());
        assert!(v["encoders"][0]["isHardware"].is_boolean());
        // A0.2 additive probes: shape present, values are host truth
        // (asserted structurally, never against this machine's answers).
        for backend in ["vaapi", "nvenc", "software"] {
            for codec in ["h264", "hevc", "av1"] {
                assert!(
                    v["codecs"][backend][codec].is_boolean(),
                    "codecs.{backend}.{codec} must be a boolean probe"
                );
            }
        }
        for proto in ["rtmp", "rtmps", "srt"] {
            assert!(v["protocols"][proto].is_boolean());
        }
        for flag in [
            "virtualCamera",
            "echoCancelModule",
            "inputAccess",
            "secretService",
        ] {
            assert!(v[flag].is_boolean(), "{flag} must be a boolean probe");
        }
    }

    #[cfg(feature = "encode")]
    #[test]
    fn modules_view_lists_enabled_dirs_and_seeds_values() {
        let mut settings = crate::settings::default_settings();
        // A missing directory loads no modules but still lists the entry.
        settings.modules = vec![crate::settings::ModuleEntry {
            dir: "/nonexistent/libsspmod_x.so".into(),
            enabled: true,
            params: Default::default(),
            pins: Default::default(),
        }];
        let v = modules_view(&settings).expect("modules view");
        let arr = v.as_array().expect("array");
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["dir"], "/nonexistent/libsspmod_x.so");
        assert_eq!(arr[0]["enabled"], true);
        assert!(arr[0]["params"].as_array().unwrap().is_empty());

        // A disabled entry is omitted entirely.
        settings.modules[0].enabled = false;
        assert!(
            modules_view(&settings)
                .unwrap()
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[cfg(feature = "encode")]
    #[test]
    fn presets_list_carries_the_four_m11_presets() {
        let v = presets_list();
        let ids: Vec<&str> = v["presets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["youtube", "discord", "lossless", "smallest"]);
    }

    /* ---------- source_preview (API §2.1, task 3.5) ---------- */

    use crate::capture::preview::PreviewMailbox;
    use base64::Engine;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// LiveSource double carrying a real mailbox — the reply path is
    /// exercised end-to-end minus the portal itself.
    struct PreviewFake {
        id: String,
        live: Arc<AtomicBool>,
        mailbox: Arc<PreviewMailbox>,
    }

    #[async_trait::async_trait]
    impl crate::capture::LiveSource for PreviewFake {
        fn source_id(&self) -> &str {
            &self.id
        }
        fn is_live(&self) -> bool {
            self.live.load(Ordering::Relaxed)
        }
        fn stop_frames(&mut self) {}
        async fn close(&mut self) {}
        fn preview_mailbox(&self) -> Option<Arc<PreviewMailbox>> {
            Some(self.mailbox.clone())
        }
    }

    fn tiny_frame() -> crate::pipeline::Frame {
        crate::pipeline::Frame {
            width: 4,
            height: 4,
            stride: 16,
            layout: crate::pipeline::FrameLayout::Bgrx,
            pts_us: 0,
            data: vec![0u8; 64],
            dmabuf: None,
        }
    }

    fn committed_capture(mailbox: Arc<PreviewMailbox>, live: Arc<AtomicBool>) -> CaptureHandle {
        let capture = CaptureHandle::new();
        capture.begin().unwrap();
        capture.commit(Box::new(PreviewFake {
            id: "src_a".into(),
            live,
            mailbox,
        }));
        capture
    }

    #[test]
    fn preview_reply_carries_the_api_2_1_shape() {
        let mailbox = Arc::new(PreviewMailbox::new());
        mailbox.offer(tiny_frame(), 1234);
        let capture = committed_capture(mailbox, Arc::new(AtomicBool::new(true)));
        let v = preview_still_reply("src_a", &capture).expect("reply");
        assert_eq!(v["capturedAtMs"], 1234);
        assert_eq!(v["width"], 4);
        assert_eq!(v["height"], 4);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(v["jpegBase64"].as_str().unwrap())
            .expect("valid base64");
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "JPEG magic");
    }

    #[test]
    fn preview_reply_is_bad_state_unless_a_live_matching_source_has_a_still() {
        let capture = CaptureHandle::new();
        assert_eq!(
            preview_still_reply("src_a", &capture).unwrap_err().code(),
            "ipc.bad_state",
            "free slot"
        );
        let mailbox = Arc::new(PreviewMailbox::new());
        let live = Arc::new(AtomicBool::new(true));
        let capture = committed_capture(mailbox.clone(), live.clone());
        assert_eq!(
            preview_still_reply("src_b", &capture).unwrap_err().code(),
            "ipc.bad_state",
            "wrong id"
        );
        assert_eq!(
            preview_still_reply("src_a", &capture).unwrap_err().code(),
            "ipc.bad_state",
            "live but no frame captured yet"
        );
        mailbox.offer(tiny_frame(), 1);
        assert!(preview_still_reply("src_a", &capture).is_ok());
        live.store(false, Ordering::Relaxed);
        assert_eq!(
            preview_still_reply("src_a", &capture).unwrap_err().code(),
            "ipc.bad_state",
            "lost source serves no stale stills"
        );
    }
}

#[tauri::command]
pub async fn system_health(
    settings: State<'_, std::sync::Mutex<crate::settings::SettingsStore>>,
) -> Result<Value, IpcError> {
    let dir = settings
        .lock()
        .map_err(|_| CoreError::ipc("ipc.bad_state", true, "Settings are unavailable."))?
        .get()
        .files
        .dir
        .clone();
    let path = if dir.is_empty() {
        crate::util::paths::videos_dir()
    } else {
        std::path::PathBuf::from(dir)
    };
    tauri::async_runtime::spawn_blocking(move || crate::util::health::sample(&path))
        .await
        .map_err(|_| {
            CoreError::ipc(
                "ipc.bad_state",
                true,
                "System measurements are unavailable.",
            )
            .into()
        })
}
