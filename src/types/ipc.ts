/* Contract mirror of API.md v1.18.0 — the webview half of ARCHITECTURE §2's
   `types/ipc.ts` ↔ `src-tauri/ipc/` pairing (TESTING §1 P1: #1 breakage risk).
   JSON-projection law (API §5.2): Rust truth is a superset — consumers must
   tolerate unknown/additional fields; this file pins the webview's subset.
   No `any` in this file (ARCHITECTURE §5.2): the contract is typed both ways.

   `ipcContract` pins the whole contract (API §5.1); the Rust twin is
   `ipc/commands.rs::IPC_CONTRACT_VERSION`. Bump both, and API.md, together. */
export const IPC_CONTRACT_VERSION = "1.18.0";

/* ---------- §1 Standard Error Format ---------- */

export type ErrorKind = "portal" | "encoder" | "pipewire" | "capture" | "disk" | "settings" | "ipc";

/** Serialized shape of every command failure and `*`/error event payload. */
export interface IpcError {
  kind: ErrorKind;
  code: string;
  retryable: boolean;
  /** Human copy only (DESIGN §7.9) — raw backend errors stay in the log. */
  userMessage: string;
  details: Record<string, unknown> | null;
}

/* ---------- §2.5 system_capabilities / ipc_hello ---------- */

/** API §4.1 — native actions report to the main window. */
export interface ShellErrorEvt {
  error: IpcError;
  recordingActive: boolean;
}

export type EncoderBackend = "vaapi" | "nvenc" | "x264";

export interface EncoderCapability {
  backend: EncoderBackend;
  isHardware: boolean;
  available: boolean;
}

export interface PortalStatus {
  screencast: boolean;
  /** Literal set narrows via a contract MINOR bump when M12 probes it. */
  globalShortcuts: string;
  compositor: string;
  /** M2: whether the compositor's portal offers window capture (SourceType::Window). */
  windowCapture: boolean;
}

export interface VersionInfo {
  app: string;
  ipcContract: string;
}

/** A0.2 (API v1.18.0): per-backend codec library presence. */
export interface CodecSet {
  h264: boolean;
  hevc: boolean;
  av1: boolean;
}

export interface CodecMap {
  vaapi: CodecSet;
  nvenc: CodecSet;
  software: CodecSet;
}

/** A0.2: libavformat URL-protocol registration. */
export interface ProtocolMap {
  rtmp: boolean;
  rtmps: boolean;
  srt: boolean;
}

export interface Capabilities {
  encoders: EncoderCapability[];
  portal: PortalStatus;
  version: VersionInfo;
  /** A0.2: codec library presence per backend (distinct from `encoders[].available`). */
  codecs: CodecMap;
  /** A0.2: registered streaming protocols. */
  protocols: ProtocolMap;
  /** A0.2: v4l2loopback kernel module loaded. */
  virtualCamera: boolean;
  /** A0.2: PipeWire echo-cancel module installed. */
  echoCancelModule: boolean;
  /** A0.2: a /dev/input/event* node opens read-only for this user. */
  inputAccess: boolean;
  /** A0.2: an org.freedesktop.secrets provider is installed. */
  secretService: boolean;
}

/** 12.3: first-run auto-configuration recommendation (Rust `AutoConfigRecommendation`). */
export interface AutoConfigRecommendation {
  encoder: string;
  presetId: PresetId;
  reason: string;
}

/* ---------- §2.5 Quality presets (task 3.4, M11) ---------- */

export type PresetId = "youtube" | "discord" | "lossless" | "smallest";

export interface Preset {
  id: PresetId;
  label: string;
  /** Plain-language description per PRD §7.5 (no encoder jargon). */
  description: string;
  fps: number;
  /** Zero = native resolution (no cap). */
  height: number;
  container: string;
}

export interface PresetsListReply {
  presets: Preset[];
}

export interface Hello {
  ipcContract: string;
}

/* ---------- §2.6 Settings (TOML sections; PRD §7.5 groups) ---------- */

export type SettingsSection = "capture" | "audio" | "files" | "shortcuts" | "remote";

export interface CaptureSettings {
  /** M10: 30 or 60 only. */
  frameRate: number;
  /** "auto" | "vaapi" | "nvenc" | "x264". */
  encoder: string;
  /** M11 preset id (API §2.5). */
  qualityPreset: string;
  /** 4.3/4.4: when true, the open camera's PiP is composited into the
      encoded video at its UI position (bottom-right, margin 24,
      size 240, circle — the 4.2 defaults). Default false. */
  cameraSelfInsert: boolean;
  /** 11.1: output audio track assignment. Empty = the default single
      stereo mix (mic + desktop folded to track 0). Each entry maps a
      source ("mic" | "desktop") to a container track index. */
  audioTracks: AudioChannelMap[];
  /** 13.2: arm the instant-replay buffer during takes (default false). */
  replayEnabled: boolean;
  /** 13.3: also produce a 9:16 vertical output (default false). */
  dualOutput: boolean;
}

/** 11.1: one source→track assignment (Rust `AudioChannelMap`). */
export interface AudioChannelMap {
  sourceId: string;
  trackIndex: number;
}

export interface AudioSettings {
  /** null = system default source (M4 lists devices). */
  micDeviceId: string | null;
  desktopAudio: boolean;
  echoCancel: boolean;
  /** 11.2: RNNoise voice isolation on the mic (default true). */
  noiseSuppression: boolean;
  /** 11.3: sidechain ducking + feedback limiter (default true). */
  ducking: boolean;
  /* 2.1: per-channel enable/mute/level (API §2.2 audio_set_channel).
     Rust mirror — src-tauri/src/settings/mod.rs `Audio` (camelCase). */
  micEnabled: boolean;
  micMuted: boolean;
  /** 0–100 (API §2.2). */
  micLevel: number;
  /** null = the system default sink. */
  desktopDeviceId: string | null;
  desktopMuted: boolean;
  desktopLevel: number;
}

export interface FilesSettings {
  dir: string;
  /** strftime-style, expanded by the muxer (task 1.3). */
  namingPattern: string;
  /** "mkv" | "mp4" | "webm" (DATABASE §2.1 CHECK). */
  container: string;
  /** 9.3: gapless auto-split (disabled by default). Additive/optional so
      older snapshots still typecheck (JSON-projection law, API §5.2). */
  autoSplitEnabled?: boolean;
  autoSplitDurationMin?: number;
  autoSplitSizeMb?: number;
}

export interface ShortcutsSettings {
  quickRecord: string;
  pause: string;
  stop: string;
}

export interface Settings {
  capture: CaptureSettings;
  audio: AudioSettings;
  files: FilesSettings;
  shortcuts: ShortcutsSettings;
  /** 14.1: dynamic module registry (each dir scanned for *.so). */
  modules: ModuleEntry[];
  /** 14.2: opt-in loopback-only companion WebSocket server (API §8). */
  remote: RemoteSettings;
}

/** 14.2: companion control settings; no UI toggle while DESIGN is locked. */
export interface RemoteSettings {
  enabled: boolean;
  port: number;
}

/** 14.1: one dynamic-module source directory (Rust `ModuleEntry`). */
export interface ModuleEntry {
  dir: string;
  enabled: boolean;
  /** 14.1: persisted dynamic-property overrides (param name → number | bool). */
  params?: Record<string, number | boolean>;
  /** Audit Phase 3: SHA-256 trust pins (file name → hex), recorded on enable. */
  pins?: Record<string, string>;
  /** Audit Phase 3 (view-only): trust/load refusal reason for this dir. */
  error?: string | null;
  /** Audit Phase 3 (view-only): files with current hashes + trust state. */
  files?: ModuleFileView[];
}

/** Audit Phase 3: one trusted-directory `.so` (Rust `ModuleFileView`). */
export interface ModuleFileView {
  name: string;
  sha256: string;
  trusted: boolean;
}

/** 14.1: one dynamic property of a loaded module (Rust `ModuleParamView`). */
export interface ModuleParamView {
  name: string;
  kind: "float" | "int" | "bool";
  min: number;
  max: number;
  default: number;
  value: number | boolean;
}

/** 14.1: one enabled module directory with its resolved params (Rust `ModuleView`). */
export interface ModuleView {
  dir: string;
  enabled: boolean;
  params: ModuleParamView[];
  /** Audit Phase 3: trust refusal / metadata-load timeout reason, else null. */
  error: string | null;
  /** Audit Phase 3: directory files with current SHA-256 + trust state. */
  files: ModuleFileView[];
}

/** Partial-merge payload for settings_set — any subset of sections. */
export type SettingsPatch = {
  [S in SettingsSection]?: Partial<Settings[S]>;
};

/* ---------- §2.6 Preferences (ui_prefs; DATABASE §2.2 namespaces) ---------- */

/** Wire value of a pref — the decoded JSON value (string|number|boolean). */
export type PrefValue = string | number | boolean;

export interface PrefEntry {
  key: string;
  value: PrefValue;
}

export interface PrefsGetReply {
  key: string;
  value: PrefValue | null;
}

export interface PrefsAllReply {
  prefs: PrefEntry[];
}

/* ---------- §2.2 Audio devices (task 2.1) ---------- */

/** One enumerated audio device row (API §2.2). `isDefault` mirrors the
    system default at listing time; sink rows have no default flag
    (deviation recorded in the PLAN ledger). */
export interface AudioDevice {
  id: string;
  label: string;
  isDefault: boolean;
}

/** `cmd://audio_list_devices` reply — a snapshot; re-list after
    plugging/unplugging (API §2.2 flag ⚠). */
export interface AudioListDevicesReply {
  mics: AudioDevice[];
  desktop: AudioDevice[];
}

/** `cmd://audio_set_channel` body (API §2.2): every field past `channel`
    is optional; `deviceId: null` clears back to the system default. */
export interface AudioSetChannelInput {
  channel: "mic" | "desktop";
  enabled?: boolean;
  muted?: boolean;
  deviceId?: string | null;
  /** 0–100 (API §2.2). */
  level?: number;
}

/* ---------- §2.3 Recording session ---------- */

/** Wire element of the `audio` array (API §2.3). */
export interface AudioChannelSpec {
  channel: "mic" | "desktop";
  deviceId: string | null;
}

/** Full §2.3 body shape — fields the 1.3 core does not honor yet are
    sent as their neutral values so the wire shape is contract-complete. */
export interface RecordingStartInput {
  sourceId: string;
  /** Region crop rect (M3); null = uncropped monitor capture. */
  regionRect: { x: number; y: number; w: number; h: number } | null;
  audio: AudioChannelSpec[];
  cameraId: string | null;
  presetId: string | null;
  outputDir: string | null;
}

/** §2.3 `recording_start` 200 reply. */
export interface RecordingStartReply {
  recordingId: string;
  status: "recording";
  encoder: {
    backend: EncoderBackend;
    isHardware: boolean;
  };
  startedAt: string;
}

/** The `recording` object of the §2.3 `recording_stop` reply. Task 1.3
    scope: `id` (library row) and `thumbPath` join when the DB upsert
    (PLAN 1.6) lands — consumer must tolerate their absence (§5.2). */
export interface RecordingStopInfo {
  id?: number;
  path: string;
  container: "mkv" | "mp4" | "webm";
  durationMs: number;
  sizeBytes: number;
  thumbPath?: string;
  status: "ready";
}

/** §2.3 `recording_stop` 200 reply. 9.3 adds additive segment/count facts. */
export interface RecordingStopReply {
  recording: RecordingStopInfo;
  segmentJson?: string | null;
  chapterCount?: number;
}

/** §2.3 `recording_flag` / `recording_add_chapter` 200 reply (9.3 alias). */
export interface RecordingFlagReply {
  chapter: Chapter;
  chapterCount?: number;
}

/** §2.3 `recording_pause`/`recording_resume` 200 reply — the new phase. */
export interface RecordingPhaseReply {
  status: RecordingPhase;
}

/* ---------- §3 Events (payload shapes only — lib/events.ts subscribes) ---------- */

export type RecordingPhase = "recording" | "paused";

export interface RecordingStartedEvt {
  recordingId: string;
  encoder: string;
  startedAt: string;
}

export interface RecordingTickEvt {
  recordingId: string;
  elapsedMs: number;
  state: RecordingPhase;
}

export interface MeterChannel {
  envelope?: [number, number][];
  rms: number;
  peak: number;
}

export interface RecordingMetersEvt {
  mic: MeterChannel;
  desktop: MeterChannel;
}

export interface RecordingStatsEvt {
  fps: number;
  droppedFrames: number;
  bitrateKbps: number;
  encodeTimeMs: number;
  /** 11.4: gated integrated loudness (LUFS), null until a block gates. */
  lufs: number | null;
  /** 11.4: 4× oversampled true-peak (linear). */
  truePeak: number;
  /** 12.1: dominant drop cause over the window. */
  dropClass: "none" | "capture" | "encoder";
  /** 12.1: the dominant cause's share of the window's drops (0..1). */
  dropRatio: number;
  /** 12.2: mean encode-stage latency over the window (µs). */
  encodeLatencyUs: number;
  /** v1.12.0: process resident set at emit time (bytes), null when unavailable. */
  rssBytes: number | null;
}

export interface Chapter {
  offsetMs: number;
  label: string;
}

export interface RecordingFlaggedEvt {
  recordingId: string;
  chapter: Chapter;
  /** 9.3 additive: marker count after this flag. */
  chapterCount: number;
}

/** 9.3: one gapless auto-split boundary (API §3 topic `recording/split`). */
export interface RecordingSplitEvt {
  recordingId: string;
  /** 1-based index of the NEW segment. */
  segmentIndex: number;
  path: string;
  durationMs: number;
  sizeBytes: number;
}

/** `recording/error` — the payload IS the §1 standard error shape. */
export type RecordingErrorEvt = IpcError;

/** DATABASE §2.1 `recordings` projection; the JSON value columns
    (`audioJson`, `chapterJson`) travel as strings and decode at use sites.
    Since task 1.6 the stop path upserts the index row first — `id` is the
    real row id, and `library/updated` rides after the upsert commits. */
export interface LibraryRecording {
  id: number;
  path: string;
  fileName: string;
  kind: string;
  container: string;
  status: string;
  durationMs: number;
  width: number | null;
  height: number | null;
  fps: number | null;
  sizeBytes: number;
  encoder: string;
  isHwEncoder: boolean;
  audioJson: string | null;
  chapterJson: string | null;
  /** 9.3: ordered gapless segments of this one logical take. Additive —
      older producers/fixtures may omit it (API §5.2 projection law). */
  segmentJson?: string | null;
  thumbPath: string | null;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** `recording/finished` — once per session, after the trailer was written. */
export interface RecordingFinishedEvt {
  recordingId: string;
  recording: LibraryRecording;
}

export interface LibraryUpdatedEvt {
  id: number;
  deleted: boolean;
}

/** Task 5.2 — filter for `library_list` (API §2.4). */
export interface LibraryListFilter {
  status?: string;
  kind?: string;
  search?: string;
}

/** Task 5.2 — sort for `library_list` (API §2.4). */
export interface LibraryListSort {
  field: string;
  direction: string;
}

/** Task 5.2 — one row of the library grid (API §2.4 `library_list` item). */
export interface LibraryListItem {
  id: number;
  path: string;
  fileName: string;
  kind: string;
  container: string;
  status: string;
  durationMs: number;
  width: number | null;
  height: number | null;
  fps: number | null;
  sizeBytes: number;
  encoder: string;
  isHwEncoder: boolean;
  audioJson: string | null;
  chapterJson: string | null;
  /** 9.3: ordered gapless segments of this one logical take. Additive —
      older producers/fixtures may omit it (API §5.2 projection law). */
  segmentJson?: string | null;
  thumbPath: string | null;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** Task 5.2 — `library_list` reply (API §2.4). */
export interface LibraryListReply {
  total: number;
  items: LibraryListItem[];
  page: { limit: number; offset: number };
}

/** Task 5.2 — `library_get` reply (API §2.4). */
export interface LibraryGetReply {
  id: number;
  path: string;
  fileName: string;
  kind: string;
  container: string;
  status: string;
  durationMs: number;
  width: number | null;
  height: number | null;
  fps: number | null;
  sizeBytes: number;
  encoder: string;
  isHwEncoder: boolean;
  audioJson: string | null;
  chapterJson: string | null;
  /** 9.3: ordered gapless segments of this one logical take. Additive —
      older producers/fixtures may omit it (API §5.2 projection law). */
  segmentJson?: string | null;
  thumbPath: string | null;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** Task 5.2 — `library_delete` reply (API §2.4). */
export type LibraryDeleteMode = "trash" | "library";

export interface LibraryDeleteReply {
  ok: boolean;
  /** Audit Phase 4: bytes moved to trash (0 for library-only deletes). */
  freedBytes?: number;
  /** Audit Phase 4: true when media files were moved to trash. */
  trashed?: boolean;
}

export interface SourceLostEvt {
  sourceId: string;
  reason: string;
}

export interface DeviceChangedEvt {
  audio: boolean;
  camera: boolean;
}

/** M3: region crop rect in source coordinates. */
export interface RegionRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/* ---------- §2.1 Sources ---------- */

export type SourceKind = "monitor" | "window" | "region";

export interface SourceCapabilities {
  fps: number;
  width: number;
  height: number;
  cursor: boolean;
  /** Region overlay is pipeline cropping (M3) — offered atop a session. */
  region: boolean;
}

export interface SourcePreview {
  /** §2.1/§6: previews are stills only, never a frame channel. */
  mode: string;
  fps: number;
}

export interface SourceSelected {
  sourceId: string;
  kind: SourceKind;
  label: string;
  capabilities: SourceCapabilities;
  preview: SourcePreview;
}

/** `cmd://source_preview` 200 reply (API §2.1, task 3.5) — an encoded
    still, the ARCHITECTURE §6 exception: media crosses IPC only as
    ≤8fps JPEG stills via this COMMAND (events never carry bytes). */
export interface SourcePreviewStill {
  jpegBase64: string;
  width: number;
  height: number;
  /** Wall-clock ms of the tapped frame — polls discard stale stamps. */
  capturedAtMs: number;
}

/* ---------- Camera viewer (API §2.2, task 4.1) ---------- */

/** `cmd://camera_list_devices` 200 reply — sysfs-enumerated capture
    nodes, grouped per camera (UVC metadata nodes never surface). */
export interface CameraDeviceInfo {
  /** `v4l2_/dev/videoN` — pass verbatim to `cameraOpen`. */
  id: string;
  label: string;
  isDefault: boolean;
}

export interface CameraListDevicesReply {
  devices: CameraDeviceInfo[];
}

/** `cmd://camera_open` 200 reply — the stills handle + negotiated dims. */
export interface CameraOpenReply {
  cameraId: string;
  width: number;
  height: number;
}

/** `cmd://camera_preview` 200 reply — the same §2.1 still shape as
    `source_preview`, served from the camera's own stills mailbox. */
export type CameraPreviewReply = SourcePreviewStill;

export interface HostHealth {
  at: number;
  cpu: [number, number] | null;
  ramUsed: number | null;
  ramTotal: number | null;
  path: string;
  disk: [number, number] | null;
  temperatures: { name: string; value: number }[];
  gpus: { name: string; value: number }[];
}
export interface CompanionHistory {
  listening: boolean;
  tasks: { id: number; tool: string; received: number; status: string; result: string }[];
}

export interface BroadcastStatus {
  phase: "idle" | "connecting" | "live" | "reconnecting" | "stopping" | "failed";
  elapsedMs: number;
  bitrateKbps: number | null;
  droppedFrames: number | null;
  /** Audit B2: typed publish-failure reason (stream.auth/dns/tls/refused/connect_failed), null unless failed. */
  reason: string | null;
}
