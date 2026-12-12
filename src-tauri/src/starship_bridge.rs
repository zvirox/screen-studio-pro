//! Starship Control plugin bridge for ScreenStudio Pro (SSP).
//!
//! Publishes a real manifest at `$XDG_DATA_HOME/starship/plugins/ssp.json`
//! and serves JSON-RPC over `$XDG_RUNTIME_DIR/starship/bridges/ssp.sock`.
//! Every tool calls the same single `AppState` lifecycle the tray and Tauri
//! IPC use — no fabricated session ids, paths, durations, or zoom state.

use serde_json::Value;
use serde_json::json;
use starship_plugin::{AppManifest, BridgeServer, PluginBridge, PluginTool, bridge_dir};
use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::Mutex;
use tauri::Manager;

use crate::ipc::events::topic;
use crate::util::error::CoreError;

const APP_ID: &str = "ssp";
const BINARY_PATH: &str = "/usr/bin/screen-studio-pro";
const SOL_SOCKET: i32 = 1;
const SO_PEERCRED: i32 = 17;

#[repr(C)]
struct PeerCred {
    pid: i32,
    uid: u32,
    gid: u32,
}

unsafe extern "C" {
    fn getsockopt(fd: i32, level: i32, optname: i32, optval: *mut c_void, optlen: *mut u32) -> i32;
}

/// Managed bridge state: the server stays alive for the app's lifetime and
/// drops its socket on clean exit.
pub struct BridgeHandle {
    bridge: Arc<PluginBridge>,
    server: Mutex<Option<BridgeServer>>,
}

fn ssp_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn manifest() -> AppManifest {
    AppManifest {
        schema_version: "1.0".to_owned(),
        app_id: APP_ID.to_owned(),
        name: "ScreenStudio Pro".to_owned(),
        version: ssp_version(),
        binary_path: BINARY_PATH.to_owned(),
        launch_args: Vec::new(),
        // Headless stdio MCP (`--mcp`) serves status tools without a GUI
        // session; UDS remains the full-fidelity live surface (API §7).
        mcp_cli_args: vec!["--mcp".to_owned()],
        socket_path: Some(bridge_dir().join("ssp.sock").to_string_lossy().to_string()),
        capabilities: json!({
            "screenRecording": cfg!(feature = "encode"),
            "displayCapture": true,
            "telemetryExport": cfg!(feature = "encode"),
            "tools": true,
            "checkpoints": false,
            "autoZoom": false,
            "cursorTracking": false,
        }),
    }
}

pub(crate) fn tool_definitions() -> Vec<PluginTool> {
    // `mut` is only needed when the encode feature adds the recording tools.
    #[allow(unused_mut)]
    let mut tools = vec![PluginTool {
        name: "ssp.capture.status".to_owned(),
        description: "Reports the live source and recording state.".to_owned(),
        risk_tier: 0,
        parameters: json!({ "type": "object", "properties": {} }),
        resource_profile: None,
    }];

    #[cfg(feature = "encode")]
    tools.extend([
        PluginTool {
            name: "ssp.capture.start_recording".to_owned(),
            description: "Opens the portal source picker and starts a real recording take."
                .to_owned(),
            risk_tier: 2,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.capture.stop_recording".to_owned(),
            description: "Finalizes the active take and returns its real path and duration."
                .to_owned(),
            risk_tier: 2,
            parameters: json!({
                "type": "object",
                "properties": { "recordingId": { "type": "string" } }
            }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.capture.pause_recording".to_owned(),
            description: "Pauses the active take.".to_owned(),
            risk_tier: 2,
            parameters: json!({
                "type": "object",
                "properties": { "recordingId": { "type": "string" } }
            }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.capture.resume_recording".to_owned(),
            description: "Resumes a paused take.".to_owned(),
            risk_tier: 2,
            parameters: json!({
                "type": "object",
                "properties": { "recordingId": { "type": "string" } }
            }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.capture.flag".to_owned(),
            description: "Adds a chapter marker at the take's current position.".to_owned(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": { "label": { "type": "string" } }
            }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.stream.status".to_owned(),
            description: "Reports the live broadcast publisher state.".to_owned(),
            risk_tier: 0,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.stream.start".to_owned(),
            description: "Starts a session-only RTMP/RTMPS broadcast to the given endpoint."
                .to_owned(),
            risk_tier: 2,
            parameters: json!({
                "type": "object",
                "properties": {
                    "endpoint": { "type": "string" },
                    "key": { "type": "string" },
                    "preset": { "type": "string" },
                    "kbps": { "type": "number" }
                },
                "required": ["endpoint", "key", "preset", "kbps"]
            }),
            resource_profile: None,
        },
        PluginTool {
            name: "ssp.stream.stop".to_owned(),
            description: "Stops the active broadcast.".to_owned(),
            risk_tier: 2,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
    ]);
    tools
}

fn bridge_error(err: CoreError) -> String {
    json!({
        "code": err.code(),
        "retryable": err.retryable(),
        "message": err.user_message(),
    })
    .to_string()
}

#[cfg(feature = "encode")]
fn required_id(params: &Value, app: &tauri::AppHandle) -> Result<String, CoreError> {
    if let Some(id) = params.get("recordingId").and_then(Value::as_str) {
        return Ok(id.to_owned());
    }
    crate::app_state::bridge_snapshot(app)
        .recording_id
        .ok_or_else(|| CoreError::ipc("ipc.bad_state", false, "No recording is running."))
}

#[derive(Clone, serde::Serialize)]
struct Task {
    id: u64,
    tool: String,
    received: u64,
    status: &'static str,
    result: String,
}
static TASKS: Mutex<std::collections::VecDeque<Task>> =
    Mutex::new(std::collections::VecDeque::new());
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[tauri::command]
pub fn companion_history(app: tauri::AppHandle) -> Value {
    let tasks = TASKS.lock().unwrap_or_else(|e| e.into_inner());
    json!({"listening":app.try_state::<BridgeHandle>().is_some(),"tasks":*tasks})
}

/// The ONE external tool dispatcher (API §7/§8). Both the UDS bridge and
/// the optional loopback WS surface call it, so neither can diverge from
/// the tray/IPC lifecycle. Async so WS clients never `block_on` inside a
/// Tokio task; the synchronous UDS closures wrap it in `block_on`.
#[cfg_attr(not(feature = "encode"), allow(unused_variables))]
pub async fn invoke_tool(
    name: &str,
    params: &Value,
    app: &tauri::AppHandle,
) -> Result<Value, CoreError> {
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let received = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    {
        let mut tasks = TASKS.lock().unwrap_or_else(|e| e.into_inner());
        tasks.push_front(Task {
            id,
            tool: name.chars().take(96).collect(),
            received,
            status: "running",
            result: String::new(),
        });
        tasks.truncate(100);
    }
    let _ = tauri::Emitter::emit(app, topic::COMPANION_HISTORY_CHANGED, id);
    let result = dispatch_tool(name, params, app).await;
    if let Some(task) = TASKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter_mut()
        .find(|t| t.id == id)
    {
        match &result {
            Ok(_) => {
                task.status = "completed";
                task.result = "Command completed".into();
            }
            Err(e) => {
                task.status = "failed";
                task.result = e.code().into();
            }
        }
    }
    let _ = tauri::Emitter::emit(app, topic::COMPANION_HISTORY_CHANGED, id);
    result
}

#[cfg_attr(not(feature = "encode"), allow(unused_variables))]
async fn dispatch_tool(
    name: &str,
    params: &Value,
    app: &tauri::AppHandle,
) -> Result<Value, CoreError> {
    match name {
        "ssp.capture.status" => {
            let snapshot = crate::app_state::bridge_snapshot(app);
            Ok(json!({
                "sourceReady": snapshot.source_ready,
                "recordingId": snapshot.recording_id,
                "paused": snapshot.paused,
                "ended": snapshot.ended,
                "pendingSave": snapshot.pending,
            }))
        }
        #[cfg(feature = "encode")]
        "ssp.capture.start_recording" => {
            // Reuse an already-live preview/select session instead of
            // re-selecting: the single-session slot (§2.1) would answer
            // portal.busy, while app_state::Start binds to the active
            // source by id below (live finding 2026-12-10).
            let selected = match app.state::<crate::capture::CaptureHandle>().active_info() {
                Some(active) => serde_json::json!({ "sourceId": active.source_id }),
                None => crate::ipc::commands::select_source("monitor", None, app.clone()).await?,
            };
            let source_id = selected
                .get("sourceId")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    CoreError::capture(
                        "capture.invalid_kind",
                        false,
                        "The portal did not return a source id.",
                    )
                })?
                .to_owned();
            let mut reply = crate::app_state::run(
                app.clone(),
                crate::app_state::Action::Start {
                    source_id: Some(source_id.clone()),
                    output_dir: None,
                    region_rect: None,
                    camera_id: None,
                },
                false,
            )
            .await?;
            if let Some(map) = reply.as_object_mut() {
                map.insert("source".to_owned(), json!({
                    "id": source_id,
                    "label": selected.get("label").cloned().unwrap_or(Value::Null),
                    "capabilities": selected.get("capabilities").cloned().unwrap_or(Value::Null),
                }));
            }
            Ok(reply)
        }
        #[cfg(feature = "encode")]
        "ssp.capture.stop_recording" => {
            let id = params
                .get("recordingId")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            crate::app_state::run(app.clone(), crate::app_state::Action::Stop(id), false).await
        }
        #[cfg(feature = "encode")]
        "ssp.capture.pause_recording" => {
            let id = required_id(params, app)?;
            crate::app_state::run(app.clone(), crate::app_state::Action::Pause(id), false).await
        }
        #[cfg(feature = "encode")]
        "ssp.capture.resume_recording" => {
            let id = required_id(params, app)?;
            crate::app_state::run(app.clone(), crate::app_state::Action::Resume(id), false).await
        }
        #[cfg(feature = "encode")]
        "ssp.capture.flag" => {
            let id = required_id(params, app)?;
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            crate::ipc::commands::flag_recording(id, label, app.clone()).await
        }
        #[cfg(feature = "encode")]
        "ssp.stream.status" => {
            let status = crate::broadcast::stream_status(app.clone());
            Ok(serde_json::to_value(&status).unwrap_or(Value::Null))
        }
        #[cfg(feature = "encode")]
        "ssp.stream.start" => {
            // API §7/§8 (v1.16.0): the key transits only this authenticated
            // surface; it is never persisted or logged (task history keeps
            // tool names only). Validation lives in broadcast::start.
            let text = |name: &str| {
                params
                    .get(name)
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            };
            let kbps = params
                .get("kbps")
                .and_then(Value::as_u64)
                .and_then(|k| u32::try_from(k).ok());
            let (Some(endpoint), Some(key), Some(preset), Some(kbps)) =
                (text("endpoint"), text("key"), text("preset"), kbps)
            else {
                return Err(crate::app_state::bad_state(
                    "Broadcast start needs endpoint, key, preset and kbps.",
                ));
            };
            crate::broadcast::start(app.clone(), endpoint, key, preset, kbps).await?;
            let status = crate::broadcast::stream_status(app.clone());
            Ok(serde_json::to_value(&status).unwrap_or(Value::Null))
        }
        #[cfg(feature = "encode")]
        "ssp.stream.stop" => {
            crate::broadcast::stream_stop(app.clone());
            let status = crate::broadcast::stream_status(app.clone());
            Ok(serde_json::to_value(&status).unwrap_or(Value::Null))
        }
        _ => Err(CoreError::ipc(
            "ipc.unknown_command",
            false,
            "Unknown automation tool.",
        )),
    }
}

fn build_bridge(app: tauri::AppHandle) -> PluginBridge {
    let mut bridge = PluginBridge::new(manifest());

    {
        let app = app.clone();
        bridge.register_tool(
            tool_definitions()
                .first()
                .expect("status tool is always present")
                .clone(),
            move |params, _reporter| {
                tauri::async_runtime::block_on(invoke_tool("ssp.capture.status", &params, &app))
                    .map_err(bridge_error)
            },
        );
    }

    #[cfg(feature = "encode")]
    {
        let app = app.clone();
        let tools = tool_definitions();
        for tool in tools.into_iter().skip(1) {
            let app = app.clone();
            match tool.name.as_str() {
                "ssp.capture.start_recording" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool(
                        "ssp.capture.start_recording",
                        &params,
                        &app,
                    ))
                    .map_err(bridge_error)
                }),
                "ssp.capture.stop_recording" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool(
                        "ssp.capture.stop_recording",
                        &params,
                        &app,
                    ))
                    .map_err(bridge_error)
                }),
                "ssp.capture.pause_recording" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool(
                        "ssp.capture.pause_recording",
                        &params,
                        &app,
                    ))
                    .map_err(bridge_error)
                }),
                "ssp.capture.resume_recording" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool(
                        "ssp.capture.resume_recording",
                        &params,
                        &app,
                    ))
                    .map_err(bridge_error)
                }),
                "ssp.capture.flag" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool("ssp.capture.flag", &params, &app))
                        .map_err(bridge_error)
                }),
                "ssp.stream.status" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool("ssp.stream.status", &params, &app))
                        .map_err(bridge_error)
                }),
                "ssp.stream.start" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool("ssp.stream.start", &params, &app))
                        .map_err(bridge_error)
                }),
                "ssp.stream.stop" => bridge.register_tool(tool, move |params, _| {
                    tauri::async_runtime::block_on(invoke_tool("ssp.stream.stop", &params, &app))
                        .map_err(bridge_error)
                }),
                _ => {}
            }
        }
    }

    bridge
}

pub(crate) fn current_uid() -> Option<u32> {
    std::fs::metadata("/proc/self")
        .ok()
        .map(|metadata| metadata.uid())
}

pub(crate) fn uid_allowed(peer_uid: u32, owner_uid: u32) -> bool {
    peer_uid == owner_uid
}

fn peer_uid(stream: &UnixStream) -> Option<u32> {
    peer_uid_fd(stream.as_raw_fd())
}

/// Same `SO_PEERCRED` law for any accepted socket (API §7 UDS, §8 loopback
/// TCP). Exposed crate-wide so the WS server applies the identical policy.
pub(crate) fn peer_uid_fd(fd: i32) -> Option<u32> {
    let mut cred = PeerCred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = size_of::<PeerCred>() as u32;
    let rc = unsafe {
        getsockopt(
            fd,
            SOL_SOCKET,
            SO_PEERCRED,
            std::ptr::from_mut(&mut cred).cast::<c_void>(),
            &mut len,
        )
    };
    (rc == 0 && len == size_of::<PeerCred>() as u32).then_some(cred.uid)
}

fn peer_allowed(stream: &UnixStream) -> bool {
    match (peer_uid(stream), current_uid()) {
        (Some(peer), Some(owner)) => uid_allowed(peer, owner),
        _ => false,
    }
}

/// Start the manifest publisher and UDS listener. Failures are typed and
/// boot continues: the Tauri UI remains fully usable without Starship.
pub fn start(app: &tauri::AppHandle) -> Result<(), CoreError> {
    let bridge = Arc::new(build_bridge(app.clone()));
    let server = bridge.serve_socket().map_err(|err| {
        CoreError::ipc(
            "ipc.task_failed",
            true,
            "Starship bridge could not start; local recording still works.",
        )
        .with_details(json!({ "cause": err.to_string() }))
    })?;
    let listener = server.listener().try_clone().map_err(|err| {
        CoreError::ipc(
            "ipc.task_failed",
            true,
            "Starship bridge listener could not be cloned.",
        )
        .with_details(json!({ "cause": err.to_string() }))
    })?;

    let bridge_thread = Arc::clone(&bridge);
    std::thread::Builder::new()
        .name("ssp-starship-bridge".to_owned())
        .spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        if !peer_allowed(&stream) {
                            tracing::warn!("rejected Starship bridge client: uid mismatch");
                            continue;
                        }
                        let bridge = Arc::clone(&bridge_thread);
                        std::thread::spawn(move || {
                            if let Err(err) = bridge.handle_client(stream) {
                                tracing::warn!(error = %err, "Starship bridge client ended");
                            }
                        });
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "Starship bridge accept failed");
                        break;
                    }
                }
            }
        })
        .map_err(|err| {
            CoreError::ipc(
                "ipc.task_failed",
                true,
                "Starship bridge worker could not start.",
            )
            .with_details(json!({ "cause": err.to_string() }))
        })?;

    app.manage(BridgeHandle {
        bridge,
        server: Mutex::new(Some(server)),
    });
    Ok(())
}

/// Remove the published manifest and release the socket on clean exit.
pub fn shutdown(app: &tauri::AppHandle) {
    let Some(handle) = app.try_state::<BridgeHandle>() else {
        return;
    };
    drop(
        handle
            .server
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take(),
    );
    if let Err(err) = handle.bridge.unpublish_manifest() {
        tracing::warn!(error = %err, "Starship manifest cleanup failed");
    }
}

// ── Headless stdio MCP (`--mcp`, API §7) ─────────────────────────────────
//
// Starship Control's contract probe (and other MCP hosts) speak to the
// binary over stdio with no GUI session. This loop mirrors the ATP
// headless pattern: newline-delimited JSON-RPC 2.0 on stdout, diagnostics
// on stderr only. Only the read-only status tools answer with values —
// honestly reporting that no capture/broadcast session exists headless —
// every GUI-backed tool fails with a typed JSON-RPC error instead of
// inventing a result. The UDS bridge above remains the full surface.

fn mcp_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn mcp_err(id: Value, code: i64, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Pure request → response mapping for the headless loop (unit-tested).
/// Returns `None` for notifications (requests without an `id`).
pub fn mcp_stdio_response(request: &Value) -> Option<Value> {
    let id = request.get("id")?;
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => Some(mcp_ok(
            id.clone(),
            json!({
                "capabilities": { "tools": { "listChanged": false } },
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "ScreenStudio Pro", "version": ssp_version() },
            }),
        )),
        "starship/hello" => Some(mcp_ok(
            id.clone(),
            json!({
                "appId": APP_ID,
                "name": "ScreenStudio Pro",
                "version": ssp_version(),
                "tools": tool_definitions(),
            }),
        )),
        "tools/list" => Some(mcp_ok(id.clone(), json!({ "tools": tool_definitions() }))),
        "ping" => Some(mcp_ok(id.clone(), json!({}))),
        "tools/call" => {
            let name = request
                .get("params")
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match headless_tool_call(name) {
                Ok(result) => Some(mcp_ok(id.clone(), result)),
                Err(message) => Some(mcp_err(id.clone(), -32001, message)),
            }
        }
        other => Some(mcp_err(
            id.clone(),
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

fn headless_tool_call(name: &str) -> Result<Value, String> {
    match name {
        // Same field shape as the GUI dispatch reply, honestly empty:
        // headless there is no selected source and no take can exist.
        "ssp.capture.status" => Ok(json!({
            "sourceReady": false,
            "recordingId": null,
            "paused": false,
            "ended": false,
            "pendingSave": false,
            "headless": true,
        })),
        #[cfg(feature = "encode")]
        "ssp.stream.status" => Ok(json!({
            "phase": "idle",
            "elapsedMs": 0,
            "bitrateKbps": 0,
            "droppedFrames": 0,
            "reason": null,
            "headless": true,
        })),
        _ if tool_definitions().iter().any(|tool| tool.name == name) => Err(format!(
            "Tool '{name}' requires the running GUI app; \
             headless --mcp serves status tools only. \
             Launch ScreenStudio Pro without --mcp to use it."
        )),
        other => Err(format!("Unknown tool: {other}")),
    }
}

/// Runs the headless stdio loop until stdin closes. Publishes the manifest
/// first (same file the GUI bridge writes) so discovery finds this binary.
pub fn run_stdio_mcp() {
    if let Err(err) = starship_plugin::write_manifest(&manifest()) {
        eprintln!("[SSP-MCP] manifest publish failed: {err}");
    }
    eprintln!("[SSP-MCP] Headless stdio loop initialized. Ready for JSON-RPC 2.0 messages.");

    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            eprintln!("[SSP-MCP] stdin read error; exiting");
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(request) => mcp_stdio_response(&request),
            Err(err) => Some(mcp_err(Value::Null, -32700, format!("Parse error: {err}"))),
        };
        if let Some(response) = response
            && let Ok(mut bytes) = serde_json::to_vec(&response)
        {
            bytes.push(b'\n');
            if stdout.write_all(&bytes).is_err() || stdout.flush().is_err() {
                break;
            }
        }
    }
    eprintln!("[SSP-MCP] stdin closed; exiting");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_honest_about_version_binary_and_capabilities() {
        let value = manifest();
        assert_eq!(value.app_id, APP_ID);
        assert_eq!(value.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(value.binary_path, BINARY_PATH);
        assert_eq!(value.mcp_cli_args, vec!["--mcp".to_owned()]);
        assert!(
            value
                .socket_path
                .as_deref()
                .is_some_and(|p| p.ends_with("ssp.sock"))
        );
        let caps = value.capabilities;
        assert_eq!(caps["autoZoom"], false);
        assert_eq!(caps["cursorTracking"], false);
        assert_eq!(caps["checkpoints"], false);
    }

    #[test]
    fn tool_list_contains_only_implemented_surface() {
        let tools = tool_definitions();
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert!(names.contains(&"ssp.capture.status"));
        assert!(!names.iter().any(|name| name.contains("zoom")));
        assert!(!names.iter().any(|name| name.contains("checkpoint")));
        #[cfg(feature = "encode")]
        {
            assert!(names.contains(&"ssp.capture.start_recording"));
            assert!(names.contains(&"ssp.capture.stop_recording"));
            assert!(names.contains(&"ssp.capture.flag"));
            // API v1.16.0: broadcast tools mirror the stream_* IPC commands.
            assert!(names.contains(&"ssp.stream.status"));
            assert!(names.contains(&"ssp.stream.start"));
            assert!(names.contains(&"ssp.stream.stop"));
            let start = tools
                .iter()
                .find(|tool| tool.name == "ssp.stream.start")
                .expect("stream start tool present");
            let required = start.parameters["required"]
                .as_array()
                .expect("start declares required params");
            for field in ["endpoint", "key", "preset", "kbps"] {
                assert!(
                    required.iter().any(|r| r.as_str() == Some(field)),
                    "ssp.stream.start requires {field}"
                );
            }
        }
    }

    #[test]
    fn peer_uid_predicate_accepts_only_the_owner() {
        assert!(uid_allowed(1000, 1000));
        assert!(!uid_allowed(1001, 1000));
    }

    #[test]
    fn headless_stdio_answers_hello_list_and_status() {
        let hello = mcp_stdio_response(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "starship/hello", "params": {}
        }))
        .expect("hello response");
        assert_eq!(hello["result"]["appId"], "ssp");
        assert!(
            hello["result"]["tools"]
                .as_array()
                .is_some_and(|t| !t.is_empty())
        );

        let list = mcp_stdio_response(&json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}
        }))
        .expect("list response");
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"ssp.capture.status"));

        let status = mcp_stdio_response(&json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "ssp.capture.status", "arguments": {} }
        }))
        .expect("status response");
        assert_eq!(status["result"]["headless"], true);
        assert_eq!(status["result"]["recordingId"], Value::Null);
    }

    #[test]
    fn headless_stdio_rejects_gui_tools_and_unknowns() {
        // GUI-backed tools fail honestly instead of inventing results.
        #[cfg(feature = "encode")]
        {
            let gui = mcp_stdio_response(&json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": { "name": "ssp.capture.start_recording", "arguments": {} }
            }))
            .expect("gui tool response");
            assert_eq!(gui["error"]["code"], -32001);
        }
        let unknown = mcp_stdio_response(&json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": { "name": "ssp.nope", "arguments": {} }
        }))
        .expect("unknown tool response");
        assert_eq!(unknown["error"]["code"], -32001);

        let bad_method = mcp_stdio_response(&json!({
            "jsonrpc": "2.0", "id": 6, "method": "bogus/method", "params": {}
        }))
        .expect("bad method response");
        assert_eq!(bad_method["error"]["code"], -32601);

        // Notifications (no id) get no response.
        assert!(
            mcp_stdio_response(&json!({
                "jsonrpc": "2.0", "method": "notifications/initialized", "params": {}
            }))
            .is_none()
        );
    }
}
