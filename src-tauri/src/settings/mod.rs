mod defaults;

pub use defaults::default_settings;

use crate::util::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/* Settings store — PRD §7.5 groups (Capture/Audio/Files/Shortcuts; About is
static UI), ARCHITECTURE §4.1 owner law ("Tauri store, mirrored TOML on
disk": Rust caches, every write persists), API §2.6 command semantics
(get by section, set as section-scoped partial merge) and §1 error codes
(schema errors vs value errors below). TOML mirrors the wire field names
(camelCase) so hand-editing matches the contract — one naming mind. */

/// The section ids of API §2.6 — external shape, also the TOML table names.
pub const SECTIONS: [&str; 5] = ["capture", "audio", "files", "shortcuts", "remote"];

/* ---------- schema (deny_unknown_fields = schema_mismatch on the wire) ---------- */

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Settings {
    pub capture: Capture,
    pub audio: Audio,
    pub files: Files,
    pub shortcuts: Shortcuts,
    /// 14.1: dynamic module registry (each `dir` is scanned for `*.so`).
    pub modules: Vec<ModuleEntry>,
    /// 14.2: opt-in loopback-only companion WebSocket server (API §8).
    pub remote: Remote,
}

/// 14.2: loopback companion control. Off by default; binding a privileged
/// or already-used port is logged, never fatal to the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Remote {
    pub enabled: bool,
    pub port: u16,
}

/// 14.1: one dynamic-module source directory (settings `[modules]]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleEntry {
    pub dir: String,
    pub enabled: bool,
    /// 14.1: persisted dynamic-property overrides for this directory's
    /// modules (param name → number | bool). Additive: older TOML snapshots
    /// load with an empty map (JSON-projection law, API §5.2), and the
    /// properties UI seeds each control from the module default when absent.
    #[serde(default)]
    pub params: std::collections::BTreeMap<String, serde_json::Value>,
    /// Audit Phase 3 (S2): SHA-256 pins (file name → hex digest) recorded
    /// when this entry is enabled through settings. The loader refuses any
    /// `.so` without a matching pin (fail-closed): change the file and it
    /// stops loading until re-trusted. Empty = nothing trusted yet.
    #[serde(default)]
    pub pins: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Capture {
    /// M10: framerate is a 30/60 choice, not a free number.
    pub frame_rate: u16,
    /// M8: "auto" = the encoder chain decides (NVENC→VAAPI→x264).
    pub encoder: String,
    /// M11 preset ids (API §2.5 presets_list).
    pub quality_preset: String,
    /// 4.3: when true, the open camera's PiP is composited into the
    /// encoded video at its UI position (bottom-right, margin 24,
    /// size 240, circle — the 4.2 defaults). Default off; the Camera
    /// settings pane (4.4) adds the toggle.
    pub camera_self_insert: bool,
    /// 11.1: output audio track assignment. Empty = the default single
    /// stereo mix (mic + desktop folded to track 0, plan 2.1). Each entry
    /// maps a source to a container track index; two entries with the same
    /// `track_index` are folded together, different indices become separate
    /// AAC streams. `source_id` is `"mic"` or `"desktop"`.
    pub audio_tracks: Vec<AudioChannelMap>,
    /// 13.2: arm the instant-replay buffer during takes (default off, so the
    /// capture hot path is unchanged until the user enables it).
    pub replay_enabled: bool,
    /// 13.3: also produce a 9:16 vertical output from the same canvas
    /// (default off; a second encoder + muxer + worker are spawned).
    pub dual_output: bool,
}

/// 11.1: one source→track assignment (API §2.2 `audio_tracks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioChannelMap {
    /// `"mic"` or `"desktop"`.
    pub source_id: String,
    /// Container track index (0-based). Video is stream 0; audio tracks
    /// are 1..=N in the muxer.
    pub track_index: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Audio {
    /// None = PipeWire default source (M4 resolves the device).
    pub mic_device_id: Option<String>,
    pub desktop_audio: bool,
    /// Echo-cancel toggle (PRD §7.5 Audio group).
    pub echo_cancel: bool,
    /// 11.2: RNNoise voice isolation on the mic (default on).
    pub noise_suppression: bool,
    /// 11.3: sidechain ducking (desktop dips under the mic) + feedback
    /// limiter (default on).
    pub ducking: bool,
    /* 2.1: per-channel enable/mute/level (API §2.2 `audio_set_channel`).
    Fields are Option-free booleans/levels so the TOML stays hand-editable;
    `#[serde(default)]` below keeps pre-2.1 files valid — the missing keys
    fall back to "first four fields as they were, new ones at defaults". */
    pub mic_enabled: bool,
    pub mic_muted: bool,
    pub mic_level: u8,
    /// None = the default sink (M4: desktop capture follows the system
    /// default sink unless the user pinned a device here).
    pub desktop_device_id: Option<String>,
    pub desktop_muted: bool,
    pub desktop_level: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Files {
    pub dir: String,
    /// strftime-style pattern, e.g. the API §2.6 example
    /// "screen-%Y-%m-%d-%H%M" (expanded by the muxer, task 1.3).
    pub naming_pattern: String,
    /// DATABASE §2.1 container CHECK: mkv | mp4 | webm.
    pub container: String,
    /// 9.3: auto-split takes into gapless segments. Disabled by default;
    /// thresholds come from here (the session resolves them at start).
    pub auto_split_enabled: bool,
    /// Duration threshold in minutes (1..240).
    pub auto_split_duration_min: u16,
    /// Size threshold in MB (64..16384).
    pub auto_split_size_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Shortcuts {
    /// Portal combos; quick_record default is the API §2.7 example.
    pub quick_record: String,
    pub pause: String,
    pub stop: String,
}

/* ---------- validation ("Zod-equivalent", ARCHITECTURE tree §2) ---------- */

/// Semantic value law — well-typed but out of contract → settings.invalid_value.
pub fn validate(settings: &Settings) -> Result<(), CoreError> {
    let invalid = |msg: &str| CoreError::settings("settings.invalid_value", true, msg);
    let c = &settings.capture;
    if ![30, 60].contains(&c.frame_rate) {
        return Err(invalid("Frame rate must be 30 or 60."));
    }
    if !matches!(c.encoder.as_str(), "auto" | "vaapi" | "nvenc" | "x264") {
        return Err(invalid("Unknown encoder. Pick auto, vaapi, nvenc or x264."));
    }
    if !matches!(
        c.quality_preset.as_str(),
        "youtube" | "discord" | "lossless" | "smallest"
    ) {
        return Err(invalid("Unknown quality preset."));
    }
    if settings
        .audio
        .mic_device_id
        .as_ref()
        .is_some_and(|device| device.is_empty())
    {
        return Err(invalid(
            "Microphone device can't be empty; clear it to use the system default.",
        ));
    }
    if settings
        .audio
        .desktop_device_id
        .as_ref()
        .is_some_and(|device| device.is_empty())
    {
        return Err(invalid(
            "Desktop audio device can't be empty; clear it to use the system default.",
        ));
    }
    for (kind, level) in [
        ("Mic", settings.audio.mic_level),
        ("Desktop", settings.audio.desktop_level),
    ] {
        if level > 100 {
            return Err(invalid(&format!("{kind} audio level must be 0–100.")));
        }
    }
    let f = &settings.files;
    if !Path::new(&f.dir).is_absolute() {
        return Err(invalid("The save directory must be an absolute path."));
    }
    if f.naming_pattern.is_empty() || f.naming_pattern.contains('/') {
        return Err(invalid(
            "The file naming pattern can't be empty or contain slashes.",
        ));
    }
    if !matches!(f.container.as_str(), "mkv" | "mp4" | "webm") {
        return Err(invalid("Container must be mkv, mp4 or webm."));
    }
    // 9.3: bounds are enforced here (the same settings value law as frame
    // rate / levels), so a hand-edited TOML with a silly threshold is a typed
    // settings.invalid_value — never a split-every-frame runaway.
    if !(1..=240).contains(&f.auto_split_duration_min) {
        return Err(invalid("Auto-split duration must be 1–240 minutes."));
    }
    if !(64..=16_384).contains(&f.auto_split_size_mb) {
        return Err(invalid("Auto-split size must be 64–16384 MB."));
    }
    // 14.2: the companion server is opt-in and never binds a privileged port.
    if !(1024..=65535).contains(&settings.remote.port) {
        return Err(invalid("Companion port must be 1024–65535."));
    }
    for combo in [
        &settings.shortcuts.quick_record,
        &settings.shortcuts.pause,
        &settings.shortcuts.stop,
    ] {
        if combo.trim().is_empty() {
            return Err(invalid("Shortcuts can't be empty."));
        }
    }
    Ok(())
}

/* ---------- store ---------- */

/// Rust-side cache with the TOML mirror on disk (ARCHITECTURE §4.1).
/// File mode 0600: no secrets inside, but recording metadata is private
/// (same posture as DATABASE §7 for the library DB).
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    cache: Settings,
}

impl SettingsStore {
    /// Load from `dir/settings.toml`; first run writes the defaults file so
    /// there's something to hand-edit (PRD G3: defaults alone must already
    /// be record-ready with zero ceremony).
    pub fn load_or_create(dir: &Path) -> Result<Self, CoreError> {
        let path = dir.join("settings.toml");
        if !path.exists() {
            let store = Self {
                path,
                cache: default_settings(),
            };
            store.persist()?;
            return Ok(store);
        }
        let raw = std::fs::read_to_string(&path).map_err(disk_unwritable)?;
        let cache: Settings = toml::from_str(&raw).map_err(|_| {
            CoreError::settings(
                "settings.schema_mismatch",
                false,
                "The settings file doesn't match the app's schema. Fix or delete settings.toml to restore defaults.",
            )
        })?;
        validate(&cache)?;
        Ok(Self { path, cache })
    }

    pub fn get(&self) -> &Settings {
        &self.cache
    }

    /// 14.1 `module_params_set`: merge dynamic-property overrides onto the
    /// matching `[modules]` entry (matched by `dir`), re-validate, persist.
    /// `modules` is a top-level registry, not a settings section, so it has
    /// its own command rather than riding `settings_set`. A `dir` that is not
    /// in the registry is a typed `settings.invalid_value` (the properties UI
    /// only writes to listed dirs). Returns the full merged settings.
    #[cfg(feature = "encode")]
    pub fn set_module_params(
        &mut self,
        dir: &str,
        params: &std::collections::BTreeMap<String, Value>,
    ) -> Result<Value, CoreError> {
        let entry = self
            .cache
            .modules
            .iter_mut()
            .find(|e| e.dir == dir)
            .ok_or_else(|| {
                CoreError::settings(
                    "settings.invalid_value",
                    false,
                    "That module directory is not in the registry.",
                )
            })?;
        for (name, value) in params {
            entry.params.insert(name.clone(), value.clone());
        }
        validate(&self.cache)?;
        self.persist()?;
        Ok(serde_json::to_value(&self.cache).expect("Settings is plain JSON data"))
    }

    /// Boot fallback when the TOML can't be read or parsed (lib.rs setup):
    /// defaults in memory, nothing persisted — the Settings UI (M10) offers
    /// the recovery path. Never panics the boot.
    pub fn from_defaults(dir: &Path) -> Self {
        Self {
            path: dir.join("settings.toml"),
            cache: default_settings(),
        }
    }

    /// API §2.6 `settings_set`: merge `{ section: { …fields } }` into the
    /// cached sections, re-validate, persist. Returns full merged settings.
    pub fn apply_patch(&mut self, patch: &Value) -> Result<Value, CoreError> {
        let object = patch.as_object().ok_or_else(|| {
            CoreError::settings(
                "settings.schema_mismatch",
                false,
                "Settings changes must be sent as an object of sections.",
            )
        })?;
        for section in object.keys() {
            if !SECTIONS.contains(&section.as_str()) {
                return Err(CoreError::settings(
                    "settings.schema_mismatch",
                    false,
                    "Unknown settings section.",
                ));
            }
        }

        // Overlay each patch's fields onto that section, then one typed
        // deserialize re-derives the exact schema (deny_unknown_fields).
        // Plain-data invariant: Settings only holds JSON-native types.
        let mut candidate: Value =
            serde_json::to_value(&self.cache).expect("Settings is plain JSON data");
        for (section, fields) in object {
            let Some(fields_obj) = fields.as_object() else {
                return Err(CoreError::settings(
                    "settings.schema_mismatch",
                    false,
                    "Each settings section must be an object.",
                ));
            };
            let section_value = candidate
                .get_mut(section)
                .expect("section exists after the SECTIONS check");
            let Some(section_obj) = section_value.as_object_mut() else {
                return Err(CoreError::settings(
                    "settings.schema_mismatch",
                    false,
                    "Each settings section must be an object.",
                ));
            };
            for (field, value) in fields_obj {
                section_obj.insert(field.clone(), value.clone());
            }
        }

        let mut updated: Settings = serde_json::from_value(candidate).map_err(schema_mismatch)?;
        validate(&updated)?;
        // Audit Phase 3 (S2): enabling a module directory IS the trust
        // step — record SHA-256 pins for its trusted `.so` files now.
        // Hashing only (no dlopen here); failures leave pins empty and
        // the loader stays fail-closed for that directory.
        record_module_pins(&mut updated);
        self.cache = updated;
        self.persist()?;
        Ok(serde_json::to_value(&self.cache).expect("Settings is plain JSON data"))
    }

    /// API §2.2 `audio_set_channel`: merge optional per-channel fields
    /// onto the audio section, re-validate, persist, return full settings.
    /// The channel string is contract vocabulary ("mic" | "desktop");
    /// everything else is optional and only provided fields change.
    /// Device-id EXISTENCE is validated by the caller (the ipc layer
    /// enumerates live devices; `pipewire.audio_device_gone` there).
    /// Pre-wiring: consumed by the ipc handler in Phase F.
    #[cfg_attr(not(test), allow(dead_code))]
    #[allow(clippy::too_many_arguments)]
    pub fn apply_audio_channel(
        &mut self,
        channel: &str,
        enabled: Option<bool>,
        muted: Option<bool>,
        // JSON null (Some(Value::Null)) clears back to the system default;
        // a bare absence (None) changes nothing. serde keeps the two apart.
        device_id: Option<Value>,
        level: Option<u8>,
    ) -> Result<Value, CoreError> {
        if !matches!(channel, "mic" | "desktop") {
            return Err(CoreError::settings(
                "settings.invalid_value",
                false,
                "Unknown audio channel. Use mic or desktop.",
            ));
        }
        if level.is_some_and(|level| level > 100) {
            return Err(CoreError::settings(
                "settings.invalid_value",
                false,
                "Audio level must be between 0 and 100.",
            ));
        }
        let mut updated = self.cache.clone();
        let audio = &mut updated.audio;
        let (ch_enabled, ch_device, ch_muted, ch_level) = if channel == "mic" {
            (
                &mut audio.mic_enabled,
                &mut audio.mic_device_id,
                &mut audio.mic_muted,
                &mut audio.mic_level,
            )
        } else {
            (
                &mut audio.desktop_audio,
                &mut audio.desktop_device_id,
                &mut audio.desktop_muted,
                &mut audio.desktop_level,
            )
        };
        if let Some(enabled) = enabled {
            *ch_enabled = enabled;
        }
        if let Some(muted) = muted {
            *ch_muted = muted;
        }
        if let Some(level) = level {
            *ch_level = level;
        }
        match device_id {
            Some(Value::Null) => *ch_device = None,
            Some(value) => {
                let Some(raw) = value.as_str() else {
                    return Err(CoreError::settings(
                        "settings.invalid_value",
                        false,
                        "deviceId must be a string or null.",
                    ));
                };
                *ch_device = Some(raw.to_owned());
            }
            None => {}
        }
        validate(&updated)?;
        self.cache = updated;
        self.persist()?;
        Ok(serde_json::to_value(&self.cache).expect("Settings is plain JSON data"))
    }

    fn persist(&self) -> Result<(), CoreError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(disk_unwritable)?;
        }
        let raw = toml::to_string_pretty(&self.cache).map_err(|_| {
            CoreError::disk("disk.write_failed", true, "Settings could not be written.")
        })?;
        // Atomic replace (audit finding 5): write a temp sibling then
        // rename over — a crash mid-write can no longer truncate the
        // live settings.toml into a silent defaults fallback.
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, raw).map_err(disk_unwritable)?;
        set_owner_only(&tmp);
        std::fs::rename(&tmp, &self.path).map_err(disk_unwritable)?;
        Ok(())
    }
}

/// Audit Phase 3 (S2): enabling a module directory IS the trust step —
/// record SHA-256 pins for its trusted `.so` files. Hashing only (no
/// dlopen); failures leave pins empty and the loader stays fail-closed.
/// No-op in count-only builds (the module host needs `encode`).
#[cfg(feature = "encode")]
fn record_module_pins(updated: &mut Settings) {
    for entry in updated.modules.iter_mut() {
        if entry.enabled
            && entry.pins.is_empty()
            && let Ok(pins) =
                crate::capture::module::fingerprint_dir(std::path::Path::new(&entry.dir))
        {
            entry.pins = pins;
        }
    }
}

#[cfg(not(feature = "encode"))]
fn record_module_pins(_updated: &mut Settings) {}

/// Wrong JSON shape in a patch (API §1: schema problems, not value problems).
fn schema_mismatch(_: serde_json::Error) -> CoreError {
    CoreError::settings(
        "settings.schema_mismatch",
        false,
        "That settings change doesn't match the expected shape.",
    )
}

fn disk_unwritable(_: std::io::Error) -> CoreError {
    CoreError::disk(
        "disk.path_unwritable",
        false,
        "ScreenStudio Pro can't write its settings file. Check the folder's permissions.",
    )
}

#[cfg(unix)]
fn set_owner_only(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store(dir: &Path) -> SettingsStore {
        SettingsStore::load_or_create(dir).expect("store")
    }

    #[test]
    fn first_run_writes_defaults_then_loads_identically() {
        let tmp = tempfile::tempdir().unwrap();
        let first = store(tmp.path());
        assert_eq!(first.get(), &default_settings());
        // "Restart": a fresh store over the same dir reads the same values.
        let second = store(tmp.path());
        assert_eq!(second.get(), &default_settings());
    }

    #[test]
    fn hand_edited_toml_is_picked_up_on_load() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("settings.toml"),
            "[capture]\nframeRate = 30\nencoder = \"x264\"\nqualityPreset = \"lossless\"\n[files]\ndir = \"/tmp/rec\"\nnamingPattern = \"demo-%H%M\"\ncontainer = \"mkv\"\n",
        )
        .unwrap();
        let loaded = store(tmp.path());
        assert_eq!(loaded.get().capture.frame_rate, 30);
        assert_eq!(loaded.get().files.container, "mkv");
        assert!(loaded.get().audio.desktop_audio); // unlisted keys keep defaults
    }

    #[test]
    fn partial_merge_touches_only_patched_fields_and_merges_sections() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        let merged = s
            .apply_patch(&json!({
                "capture": { "frameRate": 30 },
                "files": { "container": "mkv" }
            }))
            .unwrap();
        assert_eq!(merged["capture"]["frameRate"], 30);
        assert_eq!(merged["capture"]["qualityPreset"], "youtube"); // untouched
        assert_eq!(merged["files"]["container"], "mkv");
        assert_eq!(merged["files"]["dir"], default_settings().files.dir);
        // Persisted for the next boot:
        let reloaded = store(tmp.path());
        assert_eq!(reloaded.get().capture.frame_rate, 30);
        assert_eq!(reloaded.get().files.container, "mkv");
    }

    #[test]
    fn invalid_value_gets_the_typed_code() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        let err = s
            .apply_patch(&json!({ "capture": { "frameRate": 90 } }))
            .unwrap_err();
        assert_eq!(err.code(), "settings.invalid_value");
        assert!(err.retryable());
    }

    /* ---- 2.1: audio_set_channel ---- */

    #[cfg(feature = "encode")]
    #[test]
    fn set_module_params_merges_overrides_and_persists() {
        let tmp = tempfile::tempdir().unwrap();
        // Seed a registry entry directly in the cache, then persist via the
        // dedicated command path (modules is not a settings section).
        let mut s = store(tmp.path());
        s.cache.modules = vec![ModuleEntry {
            dir: "/plugins".into(),
            enabled: true,
            params: Default::default(),
            pins: Default::default(),
        }];
        let mut params = std::collections::BTreeMap::new();
        params.insert("gain".to_string(), serde_json::json!(0.5));
        let merged = s.set_module_params("/plugins", &params).unwrap();
        assert_eq!(merged["modules"][0]["params"]["gain"], 0.5);
        // Persisted: a fresh load sees the override.
        let reloaded = store(tmp.path());
        assert_eq!(
            reloaded.get().modules[0].params.get("gain"),
            Some(&serde_json::json!(0.5))
        );
        // Unknown dir is a typed invalid_value.
        assert_eq!(
            s.set_module_params("/missing", &Default::default())
                .unwrap_err()
                .code(),
            "settings.invalid_value"
        );
    }

    #[test]
    fn pre_21_settings_files_still_load() {
        // A pre-2.1 TOML (no per-channel fields) must parse to the new
        // schema with defaults filled in — never a schema_mismatch boot.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("settings.toml"),
            "[audio]\nmicDeviceId = \"mic_blue-snowball-0\"\ndesktopAudio = true\n",
        )
        .unwrap();
        let loaded = store(tmp.path());
        let audio = &loaded.get().audio;
        assert_eq!(audio.mic_device_id.as_deref(), Some("mic_blue-snowball-0"));
        assert!(audio.mic_enabled);
        assert!(!audio.mic_muted);
        assert_eq!(audio.mic_level, 100);
        assert!(audio.desktop_device_id.is_none());
    }

    #[test]
    fn audio_set_channel_updates_only_given_fields_and_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        let merged = s
            .apply_audio_channel("mic", Some(false), Some(true), None, Some(40))
            .unwrap();
        assert_eq!(merged["audio"]["micEnabled"], false);
        assert_eq!(merged["audio"]["micMuted"], true);
        assert_eq!(merged["audio"]["micLevel"], 40);
        // Untouched fields keep their values (desktop is a different column set):
        assert_eq!(merged["audio"]["desktopAudio"], true);
        let reloaded = store(tmp.path());
        let audio = &reloaded.get().audio;
        assert!(!audio.mic_enabled && audio.mic_muted && audio.mic_level == 40);
        // desktop channel writes its own column set:
        let mut s = reloaded;
        let merged = s
            .apply_audio_channel("desktop", None, None, Some(json!(null)), None)
            .unwrap();
        assert_eq!(merged["audio"]["desktopDeviceId"], Value::Null);
        assert_eq!(merged["audio"]["desktopAudio"], true); // enabled unchanged
    }

    #[test]
    fn audio_set_channel_rejects_unknown_channel_and_out_of_range_level() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        let snapshot = s.get().clone();
        assert_eq!(
            s.apply_audio_channel("camera", None, None, None, None)
                .unwrap_err()
                .code(),
            "settings.invalid_value"
        );
        assert_eq!(
            s.apply_audio_channel("mic", None, None, None, Some(101))
                .unwrap_err()
                .code(),
            "settings.invalid_value"
        );
        // A rejected change must not have reached the cache (or disk):
        assert_eq!(*s.get(), snapshot);
    }

    #[test]
    fn unknown_section_and_unknown_field_are_schema_mismatch() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        assert_eq!(
            s.apply_patch(&json!({ "scenes": {} })).unwrap_err().code(),
            "settings.schema_mismatch" // V2 seam rejection
        );
        assert_eq!(
            s.apply_patch(&json!({ "capture": { "bitrate": 9000 } }))
                .unwrap_err()
                .code(),
            "settings.schema_mismatch"
        );
    }

    #[test]
    fn corrupt_toml_is_schema_mismatch_with_recovery_copy() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("settings.toml"), "capture = [not valid").unwrap();
        let err = SettingsStore::load_or_create(tmp.path()).unwrap_err();
        assert_eq!(err.code(), "settings.schema_mismatch");
        // from_defaults is the boot fallback for exactly this case:
        assert_eq!(
            SettingsStore::from_defaults(tmp.path()).get(),
            &default_settings()
        );
    }

    #[test]
    fn pre_93_settings_files_load_with_auto_split_defaults() {
        // Pre-9.3 TOML (no auto-split keys) must still parse — the container
        // level #[serde(default)] fills the new fields from default_settings().
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("settings.toml"),
            "[files]\ndir = \"/tmp/rec\"\nnamingPattern = \"demo-%H%M\"\ncontainer = \"mkv\"\n",
        )
        .unwrap();
        let loaded = store(tmp.path());
        let files = &loaded.get().files;
        assert!(!files.auto_split_enabled);
        assert_eq!(files.auto_split_duration_min, 30);
        assert_eq!(files.auto_split_size_mb, 4096);
    }

    #[test]
    fn auto_split_thresholds_are_validated() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = store(tmp.path());
        assert_eq!(
            s.apply_patch(&json!({ "files": { "autoSplitDurationMin": 0 } }))
                .unwrap_err()
                .code(),
            "settings.invalid_value"
        );
        assert_eq!(
            s.apply_patch(&json!({ "files": { "autoSplitSizeMb": 63 } }))
                .unwrap_err()
                .code(),
            "settings.invalid_value"
        );
        let merged = s
            .apply_patch(&json!({
                "files": {
                    "autoSplitEnabled": true,
                    "autoSplitDurationMin": 5,
                    "autoSplitSizeMb": 512
                }
            }))
            .unwrap();
        assert_eq!(merged["files"]["autoSplitEnabled"], true);
        assert_eq!(merged["files"]["autoSplitDurationMin"], 5);
        assert_eq!(merged["files"]["autoSplitSizeMb"], 512);
        assert!(merged["files"]["autoSplitDurationMin"].as_u64().unwrap() <= 240);
    }

    #[test]
    fn created_file_is_owner_only_0600() {
        // Assumes a non-root test runner (dev machine + CI are non-root);
        // root ignores permission bits, which would make this assert moot.
        let tmp = tempfile::tempdir().unwrap();
        store(tmp.path());
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(tmp.path().join("settings.toml"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
