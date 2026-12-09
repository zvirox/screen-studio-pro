//! Global-shortcut portal service (API §2.7, audit G1/B3).
//!
//! The portal `Session` must outlive `shortcuts_apply`: dropping it at
//! function return closed the session and the bindings died with it.
//! This service owns the proxy + session + listener task in managed
//! state, closes/rebinds on re-apply, and routes `Activated` signals
//! through the same `app_state::dispatch` path as the tray — no second
//! lifecycle, no raw backend text in user-facing messages (causes are
//! logged with `tracing` only, AGENTS §4.9).

use std::sync::Mutex;

use ashpd::desktop::Session;
use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;

use crate::util::error::CoreError;

struct Owned {
    // The session owns its D-Bus connection clone; the creating proxy is
    // not needed after bind (the listener task opens its own).
    session: Session<GlobalShortcuts>,
    task: tauri::async_runtime::JoinHandle<()>,
}

/// Managed shortcut service (one instance, registered in `setup`).
#[derive(Default)]
pub struct ShortcutService {
    inner: Mutex<Option<Owned>>,
}

fn portal_error(context: &str) -> impl FnOnce(ashpd::Error) -> CoreError {
    move |err| {
        tracing::warn!(error = %err, "{context}");
        CoreError::portal(
            "portal.unavailable",
            false,
            "Global shortcuts are not available on this system right now.",
        )
    }
}

/// What a shortcut activation means against the current take. Pure so the
/// mapping is unit-testable without a portal.
// Used by the encode dispatch path below and by unit tests; in
// count-only builds the mapping is dead code by design.
#[cfg_attr(not(feature = "encode"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HotkeyAction {
    Start,
    Resume(String),
    TogglePause,
    Stop,
}

#[cfg_attr(not(feature = "encode"), allow(dead_code))]
pub(crate) fn activation_action(
    shortcut_id: &str,
    recording_id: Option<&str>,
    paused: bool,
    ended: bool,
) -> Option<HotkeyAction> {
    let live = recording_id.is_some() && !ended;
    match shortcut_id {
        "toggle_record" => match (recording_id, paused, live) {
            (Some(id), true, true) => Some(HotkeyAction::Resume(id.to_string())),
            (_, _, true) => Some(HotkeyAction::Stop),
            _ => Some(HotkeyAction::Start),
        },
        "pause" if live => Some(HotkeyAction::TogglePause),
        "stop" if live => Some(HotkeyAction::Stop),
        _ => None,
    }
}

async fn on_activated(app: tauri::AppHandle, shortcut_id: &str) {
    #[cfg(feature = "encode")]
    {
        let snapshot = crate::app_state::bridge_snapshot(&app);
        let Some(action) = activation_action(
            shortcut_id,
            snapshot.recording_id.as_deref(),
            snapshot.paused,
            snapshot.ended,
        ) else {
            return;
        };
        use crate::app_state::Action;
        let action = match action {
            HotkeyAction::Start => Action::Start {
                source_id: None,
                output_dir: None,
                region_rect: None,
                camera_id: None,
            },
            HotkeyAction::Resume(id) => Action::Resume(id),
            HotkeyAction::TogglePause => Action::TogglePause,
            HotkeyAction::Stop => Action::Stop(None),
        };
        tracing::info!(shortcut_id, "global shortcut activated");
        crate::app_state::dispatch(&app, action);
    }
    #[cfg(not(feature = "encode"))]
    {
        let _ = (app, shortcut_id);
        tracing::debug!("global shortcut ignored in count-only build");
    }
}

impl ShortcutService {
    /// (Re)bind the portal session. Returns `{ granted, denied }` wire ids.
    /// Any previous session is closed first (rebind-on-apply law).
    pub async fn bind(
        &self,
        app: tauri::AppHandle,
        bindings: Vec<(String, String)>,
    ) -> Result<Vec<String>, CoreError> {
        let previous = self.inner.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(old) = previous {
            old.task.abort();
            let _ = old.session.close().await;
        }

        let proxy = GlobalShortcuts::new()
            .await
            .map_err(portal_error("global shortcuts portal connect"))?;
        let session = proxy
            .create_session(Default::default())
            .await
            .map_err(portal_error("global shortcuts session creation"))?;

        let requested: Vec<NewShortcut> = bindings
            .iter()
            .map(|(action, combo)| {
                NewShortcut::new(action.as_str(), action.as_str()).preferred_trigger(combo.as_str())
            })
            .collect();
        let request = proxy
            .bind_shortcuts(&session, &requested, None, BindShortcutsOptions::default())
            .await
            .map_err(portal_error("global shortcuts bind request"))?;
        let granted: Vec<String> = request
            .response()
            .map_err(portal_error("global shortcuts bind response"))?
            .shortcuts()
            .iter()
            .map(|s| s.id().to_string())
            .collect();

        if granted.is_empty() {
            let _ = session.close().await;
            return Ok(granted);
        }

        let listen_app = app.clone();
        let task = tauri::async_runtime::spawn(async move {
            // Fresh proxy for the listener (GlobalShortcuts is not Clone);
            // Activated is an interface signal, visible on any proxy.
            let listen_proxy = match GlobalShortcuts::new().await {
                Ok(p) => p,
                Err(err) => {
                    tracing::warn!(error = %err, "global shortcuts listener proxy failed");
                    return;
                }
            };
            let mut stream = match listen_proxy.receive_activated().await {
                Ok(stream) => stream,
                Err(err) => {
                    tracing::warn!(error = %err, "global shortcuts activation stream failed");
                    return;
                }
            };
            while let Some(activated) = stream.next().await {
                on_activated(listen_app.clone(), activated.shortcut_id()).await;
            }
        });

        *self.inner.lock().unwrap_or_else(|p| p.into_inner()) = Some(Owned { session, task });
        Ok(granted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_mapping_covers_toggle_pause_stop() {
        // Idle: toggle starts; pause/stop are no-ops.
        assert_eq!(
            activation_action("toggle_record", None, false, false),
            Some(HotkeyAction::Start)
        );
        assert_eq!(activation_action("pause", None, false, false), None);
        assert_eq!(activation_action("stop", None, false, false), None);
        // Live take: toggle stops, pause toggles pause, stop stops.
        assert_eq!(
            activation_action("toggle_record", Some("rec_1"), false, false),
            Some(HotkeyAction::Stop)
        );
        assert_eq!(
            activation_action("pause", Some("rec_1"), false, false),
            Some(HotkeyAction::TogglePause)
        );
        assert_eq!(
            activation_action("stop", Some("rec_1"), false, false),
            Some(HotkeyAction::Stop)
        );
        // Paused take: toggle resumes.
        assert_eq!(
            activation_action("toggle_record", Some("rec_1"), true, false),
            Some(HotkeyAction::Resume("rec_1".into()))
        );
        // Ended take behaves as idle for toggle; unknown ids are ignored.
        assert_eq!(
            activation_action("toggle_record", Some("rec_1"), false, true),
            Some(HotkeyAction::Start)
        );
        assert_eq!(
            activation_action("bogus", Some("rec_1"), false, false),
            None
        );
    }
}
