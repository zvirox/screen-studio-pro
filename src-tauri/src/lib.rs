mod app_state;
#[cfg(feature = "encode")]
mod broadcast;
mod capture;
#[cfg(feature = "encode")]
mod encode;
mod ipc;
mod library;
mod pipeline;
pub mod remote;
mod settings;
mod shortcuts;
pub mod starship_bridge;
mod tray;
mod util;

use tauri::Manager;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/* Tracing bootstrapping — ARCHITECTURE §5.3 defines the whole env surface:
SSP_LOG_LEVEL (default info) and SSP_LOG_FILE (default: daily-rotated log
in the XDG state dir). Both layers (stdout + file) share the filter; raw
error chains live here, never in the UI (DESIGN §7.9). */

/// Level from `SSP_LOG_LEVEL` (§5.3: trace/debug/info/warn/error); anything
/// unparseable falls back to info. A plain LevelFilter — the env var carries
/// bare levels only, no directive syntax.
fn log_level() -> tracing::Level {
    match std::env::var("SSP_LOG_LEVEL").as_deref() {
        Ok("trace") => tracing::Level::TRACE,
        Ok("debug") => tracing::Level::DEBUG,
        Ok("warn") => tracing::Level::WARN,
        Ok("error") => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    }
}

/// Fallible file writer: the exact `SSP_LOG_FILE` path (no rotation) or a
/// daily-rotated log in the XDG state dir. `Err` = unusable path — callers
/// continue stdout-only, never panic the boot.
fn build_file_appender() -> Result<tracing_appender::rolling::RollingFileAppender, std::io::Error> {
    use tracing_appender::rolling::{Builder, Rotation};
    let mut builder = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("screen-studio-pro.log");
    let mut dir = util::paths::state_dir();
    if let Some(file) = std::env::var_os("SSP_LOG_FILE") {
        let path = std::path::PathBuf::from(file);
        let file_name = path
            .file_name()
            .map(std::ffi::OsStr::to_owned)
            .ok_or_else(|| std::io::Error::other("SSP_LOG_FILE is not a file path"))?;
        dir = path
            .parent()
            .unwrap_or(std::path::Path::new("/"))
            .to_owned();
        builder = builder
            .rotation(Rotation::NEVER)
            .filename_prefix(file_name.to_string_lossy().as_ref());
    }
    builder
        .build(dir)
        .map_err(|err| std::io::Error::other(err.to_string()))
}

/// Init once; the non-blocking worker guard must outlive the app, so it is
/// intentionally leaked (app-wide lifetime, one-time cost).
fn init_tracing() {
    let level = log_level();
    let stdout_layer = tracing_subscriber::fmt::layer().with_writer(std::io::stdout);

    let file_layer = match build_file_appender() {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            std::boxed::Box::leak(Box::new(guard));
            Some(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(writer),
            )
        }
        Err(err) => {
            eprintln!(
                "warning: log file unusable ({}); continuing with stdout logging only",
                err
            );
            None
        }
    };

    tracing_subscriber::registry()
        .with(tracing_subscriber::filter::LevelFilter::from_level(level))
        .with(stdout_layer)
        .with(file_layer)
        .init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(setup);

    // The recording commands need the encode feature (ffmpeg dev libs,
    // default-on since 1.3): register the contract surface per build.
    // cfg attributes cannot sit inside a method chain, so the handler
    // list is selected here instead.
    //
    // WARNING (beta.6 boot failure): Tauri's invoke_handler ASSIGNS the
    // handler — a second call REPLACES the first, never merges. Library
    // commands must stay in this same list; chaining
    // with_library_commands here (aa6a988) unregistered everything else
    // and the installed app's boot gate got "no answer".
    #[cfg(feature = "encode")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        ipc::commands::ipc_hello,
        ipc::commands::window_hide,
        ipc::commands::system_capabilities,
        ipc::commands::system_health,
        starship_bridge::companion_history,
        ipc::commands::autoconfig_recommend,
        ipc::commands::replay_save,
        broadcast::stream_start,
        broadcast::stream_stop,
        broadcast::stream_status,
        ipc::commands::settings_get,
        ipc::commands::settings_set,
        ipc::commands::modules_list,
        ipc::commands::module_params_set,
        ipc::commands::shortcuts_apply,
        ipc::commands::prefs_get,
        ipc::commands::prefs_set,
        ipc::commands::audio_list_devices,
        ipc::commands::audio_set_channel,
        ipc::commands::camera_list_devices,
        ipc::commands::camera_open,
        ipc::commands::camera_close,
        ipc::commands::camera_preview,
        ipc::commands::source_select,
        ipc::commands::source_release,
        ipc::commands::source_preview,
        ipc::commands::source_region_set,
        ipc::commands::source_region_clear,
        ipc::commands::presets_list,
        ipc::commands::recording_start,
        ipc::commands::recording_pause,
        ipc::commands::recording_resume,
        ipc::commands::recording_flag,
        ipc::commands::recording_add_chapter,
        ipc::commands::recording_stop,
        ipc::commands::library_list,
        ipc::commands::library_get,
        ipc::commands::library_delete,
    ]);
    #[cfg(not(feature = "encode"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        ipc::commands::ipc_hello,
        ipc::commands::window_hide,
        ipc::commands::system_capabilities,
        ipc::commands::system_health,
        starship_bridge::companion_history,
        ipc::commands::autoconfig_recommend,
        ipc::commands::settings_get,
        ipc::commands::settings_set,
        ipc::commands::shortcuts_apply,
        ipc::commands::prefs_get,
        ipc::commands::prefs_set,
        ipc::commands::audio_list_devices,
        ipc::commands::audio_set_channel,
        ipc::commands::source_select,
        ipc::commands::source_release,
        ipc::commands::source_preview,
    ]);

    builder
        .on_window_event(|window, event| {
            if window.label() == "main"
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                tray::close_to_tray(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event
                && !app
                    .state::<app_state::AppState>()
                    .exit_allowed
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                api.prevent_exit();
                app_state::dispatch(app, app_state::Action::Quit);
            }
        });
}

/// The `.setup` body — app-managed singletons (ARCHITECTURE §4.1).
fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(app_state::AppState::default());
    #[cfg(feature = "encode")]
    app.manage(broadcast::Publisher::default());
    // ARCHITECTURE §4.1: settings cached in Rust at boot. A corrupt
    // or unwritable TOML must not kill the boot — fall back to
    // in-memory defaults; the Settings UI (M10) surfaces recovery.
    let dir = util::paths::config_dir();
    let store = match settings::SettingsStore::load_or_create(&dir) {
        Ok(store) => store,
        Err(err) => {
            tracing::error!(code = %err.code(), "settings load failed; using in-memory defaults");
            settings::SettingsStore::from_defaults(&dir)
        }
    };
    app.manage(std::sync::Mutex::new(store));
    // DATABASE §1: the library index lives beside the app data dir.
    app.manage(library::LibraryHandle::open(&util::paths::data_dir()));
    // §2.1: the single active portal session lives in managed state.
    app.manage(capture::CaptureHandle::new());
    // §2.7: the global-shortcut portal session lives here for the app's
    // lifetime (rebound by shortcuts_apply), never in a command scope.
    app.manage(shortcuts::ShortcutService::default());
    // §2.2 (4.1): the single open camera — independent of the portal slot.
    #[cfg(feature = "encode")]
    app.manage(capture::CameraHandle::new());
    // §2.3: the single active recording session (task 1.3).
    #[cfg(feature = "encode")]
    app.manage(pipeline::session::RecordingHandle::new());
    // §3 (4.1): the V4L2 hotplug watcher — device/changed, camera half.
    #[cfg(feature = "encode")]
    capture::camera_v4l2::spawn_hotplug_watcher(app.handle().clone());
    if let Err(err) = tray::setup(app) {
        // Hiding re-checks tray availability and returns typed human copy.
        tracing::warn!(error = %err, "tray unavailable; keeping window controls reachable");
    }
    // PLAN 8: publish the Starship manifest and bind the UDS bridge. A
    // failure is non-fatal — the local Tauri surface remains fully usable.
    if let Err(err) = starship_bridge::start(app.handle()) {
        tracing::warn!(code = %err.code(), "Starship bridge unavailable; local UI unchanged");
    }
    // PLAN 14.2: optional loopback companion bridge. Disabled by default;
    // a bind failure is logged and never blocks the local UI.
    if let Err(err) = remote::start(app.handle()) {
        tracing::warn!(code = %err.code(), "Companion bridge unavailable; local UI unchanged");
    }
    Ok(())
}

#[cfg(test)]
mod capability_guard_tests {
    /* Window chrome law (DESIGN §5.8): the app renders its own titlebar
    (custom CSD, native decorations off) — the drag region works through
    `core:window:allow-start-dragging`, and the minimize button through
    `core:window:allow-minimize`. Neither is part of `core:default`, so
    the manifest must name them explicitly; missing entries surface only
    as runtime `not allowed` rejections (found in the 1.5 visual pass). */
    use serde_json::Value;

    #[cfg(feature = "encode")]
    #[test]
    fn boot_and_library_commands_coexist_over_ipc() {
        // Regression guard for the beta.6 boot failure: a second
        // invoke_handler call replaced the first, so library_* worked
        // but system_capabilities (the boot gate) got no answer. Both
        // must answer when registered in ONE handler list.
        use tauri::webview::InvokeRequest;

        fn invoke(
            webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
            cmd: &str,
            body: Value,
        ) -> Value {
            tauri::test::get_ipc_response(
                webview,
                InvokeRequest {
                    cmd: cmd.into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: "tauri://localhost".parse().expect("test URL"),
                    body: tauri::ipc::InvokeBody::Json(body),
                    headers: Default::default(),
                    invoke_key: tauri::test::INVOKE_KEY.to_string(),
                },
            )
            .unwrap_or_else(|_| panic!("{cmd} must be registered and return a response"))
            .deserialize::<Value>()
            .expect("response returns JSON")
        }

        let data_dir = tempfile::tempdir().expect("temporary library directory");
        let app = tauri::test::mock_builder()
            .manage(crate::library::LibraryHandle::open(data_dir.path()))
            .invoke_handler(tauri::generate_handler![
                crate::ipc::commands::system_capabilities,
                crate::ipc::commands::library_list,
            ])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("test app builds");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("test webview builds");

        let caps = invoke(&webview, "system_capabilities", serde_json::json!({}));
        assert_eq!(
            caps["version"]["ipcContract"],
            crate::ipc::commands::IPC_CONTRACT_VERSION
        );

        let payload = invoke(
            &webview,
            "library_list",
            serde_json::json!({
                "limit": 50,
                "offset": 0,
                "filter": {},
                "sort": { "field": "created_at", "direction": "desc" },
            }),
        );
        assert_eq!(payload["total"], 0);
        assert_eq!(payload["items"], serde_json::json!([]));
    }

    // Source guard: production run() must register library commands in
    // its single invoke_handler list and must never chain a second
    // invoke_handler (a second call replaces the first — the beta.6
    // boot bug). The Wry-typed commands cannot run under MockRuntime,
    // so the wiring itself is guarded textually here and behaviorally
    // by the coexistence test above.
    #[test]
    fn production_handler_is_a_single_registration() {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"),
        )
        .expect("lib.rs readable");
        let run_body = &source[source.find("pub fn run()").expect("run() present")
            ..source.find("fn setup(").expect("setup present")];
        assert!(
            !run_body.contains("with_library_commands(builder)"),
            "run() must not chain a second invoke_handler via with_library_commands"
        );
        for cmd in ["library_list", "library_get", "library_delete"] {
            assert!(
                run_body.contains(cmd),
                "run() handler list must register {cmd} inline"
            );
        }
    }

    fn default_capability() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities/main.json");
        serde_json::from_str(
            &std::fs::read_to_string(path).expect("capabilities/main.json readable"),
        )
        .expect("capabilities/main.json is valid JSON")
    }

    #[test]
    fn chrome_window_permissions_are_granted() {
        let caps = default_capability();
        let perms = caps["permissions"].as_array().expect("permissions array");
        for needed in [
            "core:window:allow-start-dragging",
            "core:window:allow-minimize",
        ] {
            assert!(
                perms.iter().any(|p| p.as_str() == Some(needed)),
                "capability manifest must grant `{needed}` — the CSD titlebar or tray-minimize breaks without it"
            );
        }
        // The main window scope is the only window this build has.
        assert_eq!(caps["windows"][0].as_str(), Some("main"));
    }

    #[test]
    fn reveal_item_in_dir_is_granted() {
        let caps = default_capability();
        let perms = caps["permissions"].as_array().expect("permissions array");
        // §5.6 (1.7): the Saved toast's Reveal action calls
        // `revealItemInDir` from the opener plugin; `opener:default`
        // covers open but NOT the reveal-in-file-manager command, so the
        // manifest must name it — a missing entry surfaces only as a
        // runtime `not allowed` rejection of the toast action.
        assert!(
            perms
                .iter()
                .any(|p| p.as_str() == Some("opener:allow-reveal-item-in-dir")),
            "capability manifest must grant `opener:allow-reveal-item-in-dir` — the Saved toast's Reveal action breaks without it"
        );
    }

    /// Audit S4: the always-on-top HUD must not inherit main-window grants
    /// (webview creation, dialog open, window destroy) — it only drags.
    #[test]
    fn hud_capabilities_are_minimal() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities/hud.json");
        let caps: Value = serde_json::from_str(
            &std::fs::read_to_string(path).expect("capabilities/hud.json readable"),
        )
        .expect("capabilities/hud.json is valid JSON");
        assert_eq!(caps["windows"][0].as_str(), Some("hud"));
        let perms = caps["permissions"].as_array().expect("permissions array");
        let has = |p: &str| perms.iter().any(|v| v.as_str() == Some(p));
        assert!(
            has("core:window:allow-start-dragging"),
            "HUD drag must stay granted"
        );
        for forbidden in [
            "core:webview:allow-create-webview-window",
            "dialog:allow-open",
            "core:window:allow-destroy",
            "core:window:allow-close",
            "opener:default",
        ] {
            assert!(!has(forbidden), "HUD must not hold `{forbidden}`");
        }
    }
}
