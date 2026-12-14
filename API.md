# API.md — ScreenStudio Pro IPC Contract

**Version:** 1.18.0 · **Authority chain:** PRD.md (features) → ARCHITECTURE.md (§3/§4 IPC law) → this file (the full surface)

**v1.18.0 (Advanced A0.2 capability probes, MINOR — additive):** `cmd://system_capabilities` gains additive probe fields: `codecs` (per-backend H.264/HEVC/AV1 library presence — `vaapi`/`nvenc`/`software`, distinct from `encoders[].available`, which stays the app's usable-backend truth), `protocols` (`rtmp`/`rtmps`/`srt` libavformat registration), `virtualCamera` (v4l2loopback module loaded), `echoCancelModule` (PipeWire echo-cancel module installed), `inputAccess` (a `/dev/input/event*` node is openable read-only), and `secretService` (an `org.freedesktop.secrets` provider is installed/activatable). No existing command, field, event or error changed shape. Also repairs pin drift: v1.17.0 (stdio `--mcp`) bumped this header without updating the two code pins; all three places now read 1.18.0.

**v1.17.0 (Starship 17.36, MINOR — additive):** the §7 bridge gains a headless stdio mode: `screen-studio-pro --mcp` serves newline-delimited JSON-RPC 2.0 on stdout (diagnostics on stderr only) with no GUI boot — `initialize`, `starship/hello`, `tools/list`, `ping`, `tools/call`. Headless `tools/call` answers only the read-only status tools (`ssp.capture.status`, `ssp.stream.status`) with the GUI reply shape honestly empty (`recordingId: null`, `headless: true`); every GUI-backed tool fails with JSON-RPC `-32001` instead of inventing a result, unknown methods/tools keep `-32601`. The manifest now advertises `mcpCliArgs: ["--mcp"]`. UDS (§7) and WS (§8) surfaces are unchanged.

**v1.16.0 (Phase 16.5, MINOR — additive):** the external bridges (§7 UDS + §8 WS, one shared dispatcher) gain three broadcast tools mirroring the existing `stream_start` / `stream_stop` / `stream_status` IPC commands exactly: `ssp.stream.status`, `ssp.stream.start` (`{endpoint, key, preset, kbps}` — same destination validation, profile/bitrate bounds, active-source requirement and recording⇄broadcast mutual exclusion as the webview path), and `ssp.stream.stop`. The stream key transits only the authenticated local surfaces, is never persisted (M15 session-only law unchanged) and never logged (task history stores tool names; errors carry codes/messages only). No existing tool, command, event, payload field, default or error code changed shape; `stream/ended` event semantics unchanged.

**v1.15.0 (audit Phases 3–5, MINOR — additive):** Phase 5: `capture.frame_truncated` canonicalized (§1) for short/malformed capture buffers (composite paths now refuse typed instead of panicking). Phase 4: `library_delete` gains optional `mode` (`"trash"` moves media/segments/thumbnail to the desktop trash before soft-deleting; omitted keeps the library-only default) plus additive `freedBytes`/`trashed` reply fields (§2.4). Phase 3 module trust: `modules[]` gains `pins` (file name → SHA-256 hex, recorded when an entry is enabled through settings; the loader refuses unpinned or hash-changed `.so` files, fail-closed). `modules_list` entries gain `error` (trust-refusal / metadata-timeout reason or null) and `files` (`[{name, sha256, trusted}]`). Module parameter descriptors are validated host-side (null names, unknown kinds, inverted/non-finite ranges rejected; count capped). No command or existing payload field changed shape.

**v1.14.0 (audit Phases 0–1, MINOR):** Phase 0 topic/code reconciliation (below) plus Phase 1 WS hardening: §8 clients must present the per-run token as their first frame, browsers (any `Origin`) and foreign-`Host` handshakes are rejected 403, at most 4 connections with bounded per-client queues (meter frames drop first). No command or payload field changed shape; the token frame is additive transport auth. event topics `stream-ended` → `stream/ended` and `companion-history-changed` → `companion/history-changed` (ARCH §5.1 domain/verb law; payloads unchanged, and neither topic was subscribable over WS before — both are now in §3 and the §8 topic list). Module runtime failures split from load failures: `module.process_failed` joins `module.load_failed` in §1. No command or payload field changed shape.

**v1.13.0 (DESIGN v7.5)** adds the host health snapshot, companion task history and a native single-destination broadcast.

**v1.12.0 (DESIGN v7.0 stats rail, MINOR — additive):** `evt://recording/stats` gains `rssBytes: number | null` (process resident set sampled at the stats cadence; `null` when `/proc` is unavailable). The DESIGN v7.0 shell (collapsible sidebar, stats rail) is a frontend-layout revision with no other wire change; CPU%/A/V-drift stats fields are deliberately deferred (no fabricated values). No command, event topic, or existing payload field changed shape.

**v1.11.0 (Phase 14.1 properties UI, MINOR — additive):** adds `cmd://modules_list` (§2.6) and `cmd://module_params_set` (§2.6) so the settings UI can read and persist dynamic-module parameters, plus the additive `modules[].params` map (`name → number | bool`, default `{}`). `modules` is a top-level registry, not a settings section, so it has its own commands rather than riding `settings_get/set`. No command, event, payload field, default or error code changed shape; older snapshots load `params` as `{}` (JSON-projection law, §5.2).

**v1.10.1 (Phase 14.1 routing clarification, PATCH):** documents the already-contracted `modules` registry behavior now that source routing is live: enabled directories are loaded once per take and each successfully loaded module processes system-memory or DMA-BUF-backed frames in place on the recording worker before encoding. A load/process failure is logged and does not fail the take; a process failure disables that module for the remaining take. No command, event, payload field, default or error code changed shape.

**v1.10.0 (Phase 14.2, MINOR — additive):** adds a third local surface, the opt-in **loopback-only WebSocket companion bridge** (§8), plus §2.6 settings `remote.enabled` (default `false`) and `remote.port` (1024–65535, default `8765`). UDS (§7) remains the default external surface and its tools/behaviour are unchanged; §8 calls the same tool dispatcher and forwards the same §3 event topics. No Tauri command, event payload, error code or default changed shape. Explicit contract overrule: the former "no WebSocket" wording in the contract-nature paragraph and ARCHITECTURE §2 is replaced by "no HTTP/cloud/WAN listener; optional loopback WebSocket only" (PRD §10.2). The WS trust boundary is the loopback bind: `SO_PEERCRED` is unavailable on AF_INET, so §8 has no uid check (UDS keeps its §7 check).

**v1.9.0 (Phases 12.3–14.1, MINOR — additive):** documentation sync for the surface that already shipped in `v0.1.0-beta.5`. Adds `cmd://autoconfig_recommend` (§2.5) and `cmd://replay_save` (§2.3), plus additive settings fields `capture.audioTracks`, `capture.replayEnabled`, `capture.dualOutput`, `audio.noiseSuppression`, `audio.ducking` and the `modules` registry (§2.6). No command, event, payload field, default or error code changed shape; this bump closes contract drift, it does not add features.

**v1.8.0 (Phase 9.3, MINOR — additive):** adds `recording_add_chapter` (an alias of `recording_flag`), the `recording/split` event, additive `chapterCount` (flag/add-chapter/stop replies), additive `segmentJson` (stop reply, library row projections, library_list/get) and three new `files` settings (`autoSplitEnabled`, `autoSplitDurationMin`, `autoSplitSizeMb`). Native MKV/MP4 chapter tags and auto-split segment files are finalize-time projections of `recordings.chapter_json` / `recordings.segment_json`: the SQLite JSON is the single source of truth. No command, event or payload field was renamed or removed.

**v1.7.0 (Phase 8, MINOR — additive):** adds a second **local-only** surface: the Starship Control UDS JSON-RPC bridge (§7) at `$XDG_RUNTIME_DIR/starship/bridges/ssp.sock`, with a published manifest at `$XDG_DATA_HOME/starship/plugins/ssp.json`. Its tools delegate to the same `AppState` lifecycle as Tauri IPC; no media bytes cross UDS. Every finalized take may also derive a `cet/1.0` sidecar, whose path is returned as the additive `cetPath` field on `recording_stop` (§2.3). Bridge errors use the canonical §1 codes wrapped in a JSON-RPC error string; no existing command or event payload changed shape.

**v1.6.0 (task 4.1, MINOR — additive):** the camera viewer is live —
`cmd://camera_open` / `cmd://camera_close` (§2.2, "live since 4.1"; the
portal-fallback stub stays a V2 seam), plus two additive commands:
`cmd://camera_list_devices` (sysfs enumeration, UVC metadata nodes grouped
away) and `cmd://camera_preview` (the §2.1 still shape, served from the
camera's own ≤8fps stills mailbox — the ARCHITECTURE §6 stills exception
again; polled command, never an event channel). `evt://device/changed`'s
camera half is live (§3): a sysfs hotplug watcher emits at ≤1 Hz debounced.
Errors stay within the canonical set (`capture.camera_unavailable`,
`ipc.bad_state`); no new codes, no existing payload changed shape.

**v1.5.0 (task 3.5, MINOR — additive):** `cmd://source_preview` is now live —
the latest preview still (downscaled JPEG, longest side ≤640px) for a live
source, polled by the webview at ≤8fps (§4). This is the documented stills
exception of ARCHITECTURE §6: encoded stills at the documented cadence, never
a frame channel; event payloads still carry no media bytes (§6 standing
flag 3). `recording/stats` gains its first UI consumer (Record view stats
line, DESIGN §6.1) — payload shape unchanged. Adds `capture.preview_failed`
to the canonical set (§1, add-only). No existing payload changed.

**v1.4.0 (task 3.4, MINOR — additive):** `cmd://presets_list` is now live
(M11). The four static quality presets are surfaced with plain-language
descriptions; the take resolves the selected preset from the
SETTINGS SNAPSHOT at start (config-snapshot law) — height cap, fps
cap, and encoder-x264 options derive from it. The presets list reply
is additive; no existing payload changed shape.

**Contract nature (read first):** ScreenStudio Pro has **no HTTP server, no cloud/WAN listener and no outbound API** — PRD non-goal N6 and ARCHITECTURE §3.3 forbid those. Its surfaces are local only: the **Tauri IPC** (_commands_ request/response and _events_ push) for the webview, the **Starship UDS JSON-RPC bridge** (§7) for external automation, and an **opt-in loopback-only WebSocket companion bridge** (§8, Phase 14.2). Both external bridges carry no media bytes and delegate to the one `AppState`; neither is an HTTP API. UDS enforces a same-uid peer check; the WS surface is protected by its loopback bind only (§8). This file documents all three in REST-style conventions so they can be reviewed the same way: every endpoint has a purpose, payload schema, success shape, and every error code a caller may receive.

**Node conventions:** commands are `snake_case`, addressed as `cmd://<name>`; events are `domain/verb`, addressed as `evt://<topic>`. "Auth" below means _Tauri capability allowlist_ (which webview windows may invoke it) — the app has exactly one implicit role: `app` (local user). There is no auth server, no tokens, no roles beyond that.

---

## 1. Standard Error Format (used everywhere, no exceptions)

Every error response — command failure or `error` event payload — is one shape:

```json
{
  "kind": "portal",
  "code": "portal.denied",
  "retryable": false,
  "userMessage": "Screen capture permission was declined. Click a source to try again.",
  "details": null
}
```

| Field         | Type                                                                  | Rules                                                                                             |
| ------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `kind`        | `portal \| encoder \| pipewire \| capture \| disk \| settings \| ipc` | Error family; maps to `CoreError` variants (ARCHITECTURE §4.2)                                    |
| `code`        | `string`                                                              | Stable, machine-matchable: `resource.path`, lower_snake. Codes are only ever added, never renamed |
| `retryable`   | `boolean`                                                             | Tells the UI whether to offer a Retry action                                                      |
| `userMessage` | `string`                                                              | Human copy, DESIGN §7.9 vocabulary — UI renders **only** this; raw errors stay in the tracing log |
| `details`     | `object \| null`                                                      | Optional structured extras (encoder chain attempted, free bytes, compositor name)                 |

**Canonical error codes (initial set):** `portal.unavailable`, `portal.denied`, `portal.timeout`, `portal.busy` · `encoder.unavailable`, `encoder.init_failed`, `encoder.encode_failed`, `encoder.fallback_applied` · `pipewire.stream_lost`, `pipewire.audio_device_gone`, `pipewire.audio_enum_failed` · `capture.region_invalid`, `capture.camera_unavailable`, `capture.invalid_kind`, `capture.preview_failed`, `capture.frame_truncated` · `disk.no_space`, `disk.write_failed`, `disk.path_unwritable` · `settings.invalid_value`, `settings.schema_mismatch` · `ipc.contract_mismatch`, `ipc.unknown_command`, `ipc.bad_state` · `module.load_failed`, `module.process_failed`. _(Set is add-only; codes exist before their UI surfaces them.)_

_(Additions since v1.0.0: `portal.busy` — §2.1 always intended it ("a session is already active — code added to canonical set §1") but the list above missed it; corrected at task 1.1. `capture.invalid_kind` — added at task 1.1 for window/region kinds before their portal flavours land (M2/M3). Codes are add-only (§1 rule). `capture.no_frames` — added at task 1.5: a stop that encoded zero frames fails loudly instead of finalizing an unreadable header-only container; the partial file is removed, retryable=true (§2.4). **v1.1.0 (task 2.3, MINOR — additive):** `cmd://recording_pause` + `cmd://recording_resume` went live, and `recording/tick`'s `state` carries the real phase (`paused` when the take is paused, previously pinned to `"recording"`). No existing command/event/error changed shape.)_

Error → HTTP-style severity mapping for the UI: `retryable=false` + `disk.*`/`portal.denied` → persistent toast (DESIGN §5.6); all others → inline field/panel error per §5.2 or auto-fallback per §6.1.

**v1.2.0 (task 2.6, MINOR):** adds `window_hide`, `shell/error`, and
`ipc.window_failed`, `ipc.tray_unavailable`, `ipc.task_failed` (all kind `ipc`).
Window/HUD failures keep recording controls reachable. Native tray actions use
the same recording operations as commands; failures restore the main window.
Quit drains the take and commits its library row before exit. Failed index
writes retain the finalized outcome for retry by Stop or Quit and prevent a
new take from replacing it. Existing command/event payloads keep their shapes.

**v1.3.0 (task 3.1, MINOR):** `cmd://source_select` now accepts `kind: "window"`
(M2) alongside `"monitor"` — the portal's `SourceType::Window` picker is used.
Unsupported compositors hide the Window chip; `portal.windowCapture` in
`system_capabilities` reports availability. No existing payload shapes change.

---

## 2. Commands by Resource

Legend: **PRD** = feature ID it serves (M = MVP, V = V2 seam exercised) · **DB** = table it touches (`R` = recordings, `P` = ui_prefs, `—` = no table: TOML settings / in-memory portal state). **Flag column: `✓` = maps to both a PRD feature and a DB table; `⚠` = maps to a PRD feature but no table (expected for pipeline/runtime state); `⚑ FLAG` = would be suspicious if it stay unmapped across releases.**

### 2.1 Sources (capture origin)

#### `cmd://source_select`

- **Method:** command (req/resp) · **PRD:** M1/M2/M3 · **DB:** — · **Flag:** ⚠
- **Purpose:** begin a portal session for a source kind; returns live capability info and preview channel handle. Compositor consent dialog fires on first use per session.
- **Auth/capability:** `app` (allowed from main window only)
- **Request headers:** none (IPC). Request body:

```json
{ "kind": "monitor", "target": "output-1" }
```

`kind ∈ monitor | window | region`; `target` is monitor id / window handle / null (region overlays the chosen monitor).
_(Task 1.1 note: `monitor` is live; `window` is live since M2 (task 3.1); `region` returns `capture.invalid_kind` until M3 portal flavour lands. For `monitor`/`window`, `target` is accepted but deferred — the portal picker owns output choice until the restore-token flow.)_

- **Success 200:**

```json
{
  "sourceId": "src_01HV3…",
  "kind": "monitor",
  "label": "Monitor 1 (2560×1440)",
  "capabilities": { "fps": 60, "width": 2560, "height": 1440, "cursor": true, "region": true },
  "preview": { "mode": "stills_jpeg", "fps": 8 }
}
```

- **Errors:** `400`-class `capture.region_invalid` (rect out of bounds) · `403`-class `portal.denied` · `503`-class `portal.unavailable`, `portal.timeout` · `409`-class implied conflict: `portal.busy` (a session is already active — code added to canonical set §1)

#### `cmd://source_region_set`

- **Method:** command · **PRD:** M3 · **DB:** — · **Flag:** ⚠
- **Purpose:** set/adjust the crop rect for region mode (arrow-key adjustable, DESIGN §7.4).
- Body: `{ "sourceId": "src_01HV3…", "rect": { "x": 120, "y": 80, "w": 1280, "h": 720 } }`
- **Success 200:** `{ "ok": true }` · **Errors:** `capture.region_invalid`

#### `cmd://source_preview`

- **Method:** command · **PRD:** M1–M3 (preview law, ARCHITECTURE §6) · **DB:** — · **Flag:** ⚠
- **Purpose:** return the latest preview still for a live source — a downscaled JPEG (longest side ≤640px, aspect preserved). The documented stills exception to the no-media law: encoded stills at the §4 cadence only, never a frame channel. The Rust mailbox is latest-wins (drop-oldest) and fed at ≤8fps from the capture loop — preview work never competes with the encode bus (ARCHITECTURE §6 backpressure law).
- Body: `{ "sourceId": "src_01HV3…" }` → **200:**

```json
{ "jpegBase64": "/9j/4AAQ…", "width": 640, "height": 360, "capturedAtMs": 1762000000000 }
```

`capturedAtMs` = wall-clock milliseconds when the still's frame was captured; the webview discards replies older than the still it already shows. A poll faster than the mailbox feed returns the previous still unchanged.

- **Errors:** `ipc.bad_state` (no live source with that id, or no frame captured yet — the UI keeps the education placeholder and retries on the next poll; poll failures never toast) · `capture.preview_failed` (still generation failed — retryable, next poll retries)

#### `cmd://source_release`

- **Method:** command · **PRD:** M1–M3 · **DB:** — · **Flag:** ⚠
- **Purpose:** end the portal session / free the PipeWire stream.
- Body: `{ "sourceId": "src_01HV3…" }` · **Success:** `{ "ok": true }` · **Errors:** `portal.busy` (recording active — stop first)

### 2.2 Audio & camera

#### `cmd://audio_list_devices`

- **Method:** command · **PRD:** M4 · **DB:** — · **Flag:** ⚠
- **Purpose:** enumerate PipeWire sinks/sources + cpal microphones with defaults marked.
- Body: `{}` → **200:**

```json
{
  "mics": [{ "id": "mic_blue-snowball", "label": "Blue Snowball", "isDefault": true }],
  "desktop": [{ "id": "sink_0", "label": "Built-in Output", "isDefault": true }]
}
```

**Errors:** `pipewire.audio_enum_failed` (the device list could not be read — PipeWire down, graph unreachable)

#### `cmd://audio_set_channel`

- **Method:** command · **PRD:** M4 · **DB:** — · **Flag:** ⚠ (persisted via `settings_set`, not DB row)
- **Purpose:** enable/mute a channel, pick device, set level (0–100). Level maps through the IEC 60268-18-style square-law fader taper (`gain = (level/100)²`; 50 = −12 dB, 100 = unity).
- Body: `{ "channel": "mic", "enabled": true, "muted": false, "deviceId": "mic_blue-snowball", "level": 80 }`
- **200:** `{ "ok": true }` · **Errors:** `settings.invalid_value` · `pipewire.audio_device_gone` (a concrete `deviceId` checked against the live system before persisting; `deviceId: null` = clear to the system default, no check) · `pipewire.audio_enum_failed`

#### `cmd://camera_open` / `cmd://camera_close` _(live since 4.1)_

- **Method:** command · **PRD:** M5 · **DB:** — · **Flag:** ⚠ runtime only, expected
- **Purpose:** open a V4L2 device for the stills viewer, returning a preview handle; close/free it. One camera at a time (the handle slot is independent of the portal `CaptureHandle` — a camera never contends with `portal.busy`). The portal-camera fallback (ARCHITECTURE) remains a compliant error stub — a V2 seam, nothing beyond it.
- `camera_open` body: `{ "deviceId": "v4l2_/dev/video0" }` (from `camera_list_devices`, verbatim) → **200:** `{ "cameraId": "cam_01HV3…", "width": 640, "height": 360 }`. The reply resolves only once the reader decoded the device's first frame, so a successful open implies a servable still.
- `camera_close` body: `{ "cameraId": "cam_01HV3…" }` → **200:** `{ "ok": true }`. **Idempotent:** no open camera, or an id that doesn't match, still succeeds.
- **Errors:** `capture.camera_unavailable` (open: unknown/absent device, busy slot, device in use by another app, decode failure — retryable where a replug/retry can help; close: never errors)
- **Close semantics:** the reader thread checks its stop flag between packets (~one frame period, ~33 ms) and `camera_close` bounds the wait at 250 ms, detaching a wedged reader instead of parking the UI thread. A device unplugged mid-view ends the reader on its own (libavformat latches demux errors); the next `camera_open` is self-healing — it replaces the dead session without an explicit cleanup command.

#### `cmd://camera_list_devices` _(4.1)_

- **Method:** command · **PRD:** M5 · **DB:** — · **Flag:** ⚠ devices are system state
- **Purpose:** enumerate V4L2 capture nodes as the §2.2 device ids. Pure sysfs scan: `/dev/video*` nodes grouped by parent device, keeping the lowest index per group — the UVC metadata node (kernel ≥4.16, no capture ioctls) never surfaces. A snapshot: re-list on `device/changed` (camera half).
- Body: `{}` → **200:**

```json
{
  "devices": [{ "id": "v4l2_/dev/video0", "label": "HP Wide Vision HD Camera", "isDefault": true }]
}
```

The first sorted device is `isDefault`. No V4L2 devices → an empty `devices` array (not an error).

- **Errors:** none — enumeration failure yields the empty list.

#### `cmd://camera_preview` _(4.1)_

- **Method:** command · **PRD:** M5 (stills law, ARCHITECTURE §6) · **DB:** — · **Flag:** ⚠ stills only at ≤8fps, never a frame channel
- **Purpose:** return the latest still for the open camera — the SAME reply shape and rate law as `source_preview` (§2.1): a downscaled JPEG (longest side ≤640px) + wall-clock stamp, latest-wins mailbox fed at ≤8fps. Polled command only — no camera event ever carries a still.
- Body: `{ "cameraId": "cam_01HV3…" }` → **200:** the §2.1 still shape:

```json
{ "jpegBase64": "/9j/4AAQ…", "width": 640, "height": 360, "capturedAtMs": 1762000000000 }
```

- **Errors:** `ipc.bad_state` (no open camera with that id, or no frame yet — retryable; poll failures never toast) · `capture.preview_failed` (still generation failed — the next poll retries)

### 2.3 Recording session

_(Task 1.3 scope: video-only monitor recording. `regionRect`, `cameraId`, `presetId` are accepted at their §-shapes but not honored until M3/M5/M11. **2.1 audio:** every enabled channel in the SETTINGS snapshot records into one pre-mixed stereo AAC track; a start-time capture failure rejects the start typed, before any media flows, and a device lost mid-take renders ONE non-fatal `pipewire.audio_device_gone` event while the take continues with that channel silent. The request body's `audio` array stays contract-shaped-but-not-honored — the settings snapshot governs the take (config-snapshot law); mid-take settings changes do not reshape a running take. `outputDir` is honored when given, else the default `$XDG_VIDEOS_DIR/SSP`. The stop reply omits the library row `id` and `thumbPath` until the DB upsert (task 1.6); `container` is `"mkv"` — remux to MP4 joins M9. Mid-take faults (mux disk errors, codec failures, a panicked or lost capture stream) surface at `recording_stop` as the §1 error; the event-stream join is task 1.4. **2.3:** pause is a phase of the ONE running take — nothing on disk changes (no separate segment files); frames fed while paused are discarded and the paused wall time is excluded from the encoded timeline (the resumed stream's pts continue where the pause began). Stop-while-paused is legal and finalizes the pre-pause content. **3.4/M11:** the take resolves the SETTINGS SNAPSHOT's `capture.qualityPreset` (the `presetId` body field rides the snapshot's id, contract-shaped-and-not-re-read) — the preset's fps cap, height cap, and x264 options govern the take; the container stays `"mkv"` (remux is M9)._)*

#### `cmd://recording_start`

- **Method:** command · **PRD:** M1–M5, M7–M11 · **DB:** R (INSERT with `status='recording'`, `created_at` set) · **Flag:** ✓
- **Purpose:** wire source→composite→encode→mux, open the MKV, flip AppState, start event feeds.
- Request body:

```json
{
  "sourceId": "src_01HV3…",
  "regionRect": null,
  "audio": [
    { "channel": "mic", "deviceId": "mic_blue-snowball" },
    { "channel": "desktop", "deviceId": "sink_0" }
  ],
  "cameraId": "cam_01HV3…",
  "presetId": "youtube",
  "outputDir": "/home/z/Videos/SSP"
}
```

- **Success 200:**

```json
{
  "recordingId": "rec_01HV4…",
  "status": "recording",
  "encoder": { "backend": "vaapi", "isHardware": true },
  "startedAt": "2026-11-01T14:05:00Z"
}
```

- **Errors:** `encoder.unavailable`+`encoder.init_failed` (with `encoder: "auto"`, the x264 **fallback is applied automatically first** and only errors if that also fails — `details.encoderChain` then lists what was tried. With an EXPLICIT backend from settings or `SSP_FORCE_ENCODER`, an unavailable backend is a typed `encoder.unavailable` with `details.forced` — no silent fallback, so the `encoder` chip always tells the truth about the take) · `portal.denied` (session lapsed) · `disk.no_space`, `disk.path_unwritable` · `pipewire.stream_lost` · `pipewire.audio_device_gone` (an audio channel's device is gone or unusable **at start** — fatal for the take, which never starts) · `409`-class `ipc.bad_state` (a recording is already active, or `sourceId` is not the active source)

_Phase 7.4 clarification (no wire-shape change, no version bump): `isHardware` is true only when a real VAAPI/CUDA device initialized and that encoder opened; the `encoder` object reports the backend that actually encodes. Hardware streams are muxed with a yuv420p codecpar (the container describes decoded frames, not a hardware surface)._

Task 2.6: a source whose stream has reported loss is not startable
(`ipc.bad_state`); tray Start is disabled until a live source is selected.
The lost source handle is retained for `source_release`/Quit cleanup.

#### `cmd://recording_pause` / `cmd://recording_resume`

- **Method:** command · **PRD:** M7 (segment stitching; **live since 2.3**) · **DB:** R (no row change; session state) · **Flag:** ⚠
- Body: `{ "recordingId": "rec_01HV4…" }` · **200:** `{ "status": "paused" }` / `{ "status": "recording" }`
- **Errors:** `ipc.bad_state` (409-class) for: no running take with that id (`"No recording is running with that id."`), pause on an already-paused take (`"The recording is already paused."`), resume on a take that is not paused (`"The recording is not paused."`)
- _(2.3 law: the phase rides `recording/tick` `state` within one 1 Hz beat of the command reply; the UI's Stop stays live while paused — stop-while-paused finalizes the take.)_

#### `cmd://recording_stop`

- **Method:** command · **PRD:** M7, M9 · **DB:** R (UPDATE: final duration/size/dims, `status='ready'`, `thumb_path`) · **Flag:** ✓
- **Purpose:** close mux, remux MKV→MP4 if configured, extract thumbnail, upsert library row, emit finished.
- Body: `{ "recordingId": "rec_01HV4…" }` · **200:**

```json
{
  "recording": {
    "id": 17,
    "path": "/home/z/Videos/SSP/screen-2026-11-01-1412.mp4",
    "durationMs": 102550,
    "sizeBytes": 147174400,
    "container": "mp4",
    "thumbPath": "/home/z/.local/share/screen-studio-pro/thumbs/2026-11-01-1412.png",
    "status": "ready"
  },
  "segmentJson": "[{\"path\":\"…/screen-…-2.mp4\",\"size_bytes\":…,\"duration_ms\":…}]",
  "chapterCount": 3
}
```

- **9.3 additive fields:** `segmentJson` (ordered gapless segments; `null` for a single-segment take) and `chapterCount` never change the `recording` object's shape. Both are mirrored in `recording/finished` (`recording.segmentJson`) and the `library_list`/`library_get` rows.

- **Errors:** `disk.write_failed`, `disk.no_space` · `409`-class `ipc.bad_state` (nothing active / id mismatch — the session survives a wrong id) · mid-take faults surface here: `disk.write_failed` (made it to stop), `encoder.encode_failed` (codec failure or worker panic), `pipewire.stream_lost` (capture died mid-take; a probeable partial MKV is kept) · `capture.no_frames` (a stop that encoded zero frames — no file is written; task 1.5, see §1 additions) — remux failure downgrades to `encoder.init_failed` with `userMessage` explaining MKV was preserved

#### `cmd://recording_flag`

- **Method:** command · **PRD:** flow 7.2 (chapter markers) · **DB:** R (UPDATE `chapter_json` append) · **Flag:** ✓
- Body: `{ "recordingId": "rec_01HV4…", "label": null }` (auto-named `flag-3` when null)
- **200:** `{ "chapter": { "offsetMs": 45200, "label": "flag-3" }, "chapterCount": 3 }` (9.3: `chapterCount` is additive) · **Errors:** `ipc.bad_state`

#### `cmd://recording_add_chapter`

- **Method:** command · **PRD:** Phase 9.3 · **DB:** R (UPDATE `chapter_json` append) · **Flag:** ✓
- **Purpose:** ADDITIVE alias of `recording_flag`. Identical body, reply (including additive `chapterCount`), `recording/flagged` emission and authoritative `chapter_json` write — two verbs, one chapter law. The HUD keeps its existing `recording_flag` wiring.
- Body / **200** / **Errors:** identical to `recording_flag` above.

> **9.3 chapter law (PRD §9 Open Question 2, resolved):** `recordings.chapter_json` is authoritative. The child `ssp-mux` writes native MKV/MP4 chapter tags as a finalize-time projection only; native tags are never a second source of truth and are re-projected into every auto-split segment.

> **9.3 auto-split law:** when either Files threshold is crossed, the parent sends `ssp-mux` a `Split` control frame naming the next output path. The child finalizes the open segment and reopens the next with identical stream specs in FIFO order — no frame is dropped and segments are gapless. One logical take stays ONE `recordings` row; ordered segment paths/sizes/durations ride the additive `segment_json` value object. Threshold bounds: duration 1–240 min, size 64–16384 MB, disabled by default (settings.invalid_value outside bounds).

#### `cmd://replay_save`

- **Method:** command · **PRD:** Phase 13.2 (instant replay) · **DB:** — (video-only clip on disk, not a library row) · **Flag:** ⚠ (encode builds only)
- Body: `{ "dir": "/home/z/Videos/SSP" }`; an empty `dir` falls back to the recordings folder. `dir` is required by the command signature.
- **200:** a JSON string with the absolute path of a `replay-<rfc3339>.mkv` clip. The buffer is drained on success; an unbuffered request is an error, not an empty file.
- **Errors:** `disk.write_failed` (nothing buffered yet or mux failed); the muxer's typed `disk.*` / `encoder.*` codes propagate verbatim (§1). No audio: the replay buffer captures video packets only. This clip is **not** inserted into the `recordings` index and emits no `evt://library/updated`.

### 2.4 Library (read/write over the `recordings` index; pagination & sorting live here)

#### `cmd://library_list`

- **Method:** command · **PRD:** M14 · **DB:** R (SELECT) · **Flag:** ✓
- **Purpose:** paged library grid query.
- Request:

```json
{
  "limit": 50,
  "offset": 0,
  "filter": { "status": "ready", "kind": "recording", "search": "demo" },
  "sort": { "field": "created_at", "direction": "desc" }
}
```

Constraints (API law): `limit ≤ 100` (default 50 — the paved-path page size); offsets page; `search` is `LIKE`-based on file_name/path (DATABASE §5 — no FTS at this scale); `sort.field ∈ created_at | duration | size`; only `status='ready' AND deleted_at IS NULL` rows served here.

- **200:**

```json
{
  "total": 128,
  "items": [
    {
      "id": 17,
      "fileName": "screen-2026-11-01-1412.mp4",
      "path": "/home/z/Videos/SSP/screen-2026-11-01-1412.mp4",
      "kind": "recording",
      "container": "mp4",
      "durationMs": 102550,
      "width": 2560,
      "height": 1440,
      "fps": 60,
      "sizeBytes": 147174400,
      "encoder": "vaapi",
      "isHwEncoder": true,
      "thumbPath": "…/thumbs/2026-11-01-1412.png",
      "chapterCount": 2,
      "createdAt": "2026-11-01T14:05:00Z"
    }
  ],
  "page": { "limit": 50, "offset": 0 }
}
```

- **Errors:** `settings.invalid_value` (bad limit/sort value)

#### `cmd://library_get`

- **Method:** command · **PRD:** M14 (drawer detail) · **DB:** R (SELECT one) · **Flag:** ✓
- Body: `{ "id": 17 }` · **200:** full row (all §2.1 columns incl. `audioJson`, `chapterJson`) · **Errors:** `404`-class `library.not_found` (added to canonical set: id valid, row gone/trashed)

#### `cmd://library_delete`

- **Method:** command · **PRD:** M14 · **DB:** R (UPDATE `deleted_at = now`) **soft delete** per DATABASE §2.1 · **Flag:** ✓
- Body: `{ "id": 17, "mode": "trash" }` — `mode` is additive/optional: `"library"` (default when omitted, back-compat) soft-deletes the row only; `"trash"` first moves the media file, every auto-split segment, and the thumbnail to the desktop trash (freedesktop spec), then soft-deletes the row. **200:** `{ "ok": true, "freedBytes": 4194304, "trashed": true }` (`freedBytes`/`trashed` additive since v1.15.0) · **Errors:** `library.not_found`; `ipc.bad_state` (recording still in progress, or unknown mode); `disk.write_failed` (a file could not be moved to trash — the row is kept)

Trashing is recoverable from the desktop Trash; permanent purge (empty-trash) remains a V2 nicety and is deliberately absent.

### 2.5 Presets & system capabilities

#### `cmd://presets_list`

- **Method:** command · **PRD:** M11 · **DB:** — (presets are static TOML defaults, not DB rows) · **Flag:** ⚠
- Body: `{}` → **200:**

```json
{
  "presets": [
    {
      "id": "youtube",
      "label": "For YouTube",
      "description": "1080p60, ~12 Mbps",
      "fps": 60,
      "height": 1080,
      "container": "mp4"
    }
  ]
}
```

(Also: `discord` 720p30 ~6Mbps · `lossless` MKV CQP hi-quality · `smallest` 720p30 CRB-constrained.)
**Errors:** none (static config). **Flag note:** if presets ever become user-defined, they get a table — until then this stays static contract.

#### `cmd://system_capabilities`

- **Method:** command · **PRD:** M8/M12 · **DB:** — · **Flag:** ⚠
- **Purpose:** cold-start probe result: available encoders, portal support matrix, global-shortcut availability — drives the encoder chip and the §6.1 fallback warning. Since v1.18.0 it also carries the Advanced feature probes below (A0.2), which UI surfaces read to disable controls **with a reason** instead of failing at use time.
- Body: `{}` → **200:**

```json
{
  "encoders": [
    { "backend": "vaapi", "isHardware": true, "available": true },
    { "backend": "nvenc", "isHardware": true, "available": false },
    { "backend": "x264", "isHardware": false, "available": true }
  ],
  "portal": { "screencast": true, "globalShortcuts": "partial", "compositor": "hyprland", "windowCapture": false },
  "codecs": {
    "vaapi": { "h264": true, "hevc": true, "av1": false },
    "nvenc": { "h264": false, "hevc": false, "av1": false },
    "software": { "h264": true, "hevc": false, "av1": false }
  },
  "protocols": { "rtmp": true, "rtmps": true, "srt": false },
  "virtualCamera": false,
  "echoCancelModule": true,
  "inputAccess": false,
  "secretService": true,
  "version": { "app": "0.1.0-beta.11", "ipcContract": "1.18.0" }
}
```

- **`codecs` (v1.18.0):** which encoder *libraries* the linked FFmpeg offers, probed by name (`h264_vaapi`/`hevc_vaapi`/`av1_vaapi`, `h264_nvenc`/`hevc_nvenc`/`av1_nvenc`, `libx264`/`libx265`/`libsvtav1`). This is library presence, **not** usability: `encoders[].available` remains the app's backend truth (e.g. NVENC library present but backend unavailable until init lands). A `--no-default-features` build reports all-false (no encode probes). Consumers combine both: offer a codec only where the library exists *and* the backend is available.
- **`protocols` (v1.18.0):** whether libavformat has the `rtmp`/`rtmps`/`srt` URL protocols registered (drives streaming-destination availability in Advanced A6).
- **`virtualCamera` (v1.18.0):** `true` iff the `v4l2loopback` kernel module is loaded (A8.8 gate; a plain webcam does not count).
- **`echoCancelModule` (v1.18.0):** `true` iff PipeWire's echo-cancel module library is installed (A2.2 option A gate).
- **`inputAccess` (v1.18.0):** `true` iff any `/dev/input/event*` node opens read-only for this user (A7 cursor-input gate; opening does not consume events).
- **`secretService` (v1.18.0):** `true` iff an `org.freedesktop.secrets` provider service definition is installed (A6.3 key-vault gate; says nothing about unlock state).

#### `cmd://autoconfig_recommend`

- **Method:** command · **PRD:** Phase 12.3 (first-run wizard) · **DB:** — (capability-based, no persisted recommendation) · **Flag:** ✓
- Body: `{}` → **200:** `{ "encoder": "vaapi", "presetId": "youtube", "reason": "Hardware VAAPI encoder available" }`.
- The reply is computed from live encoder probes in priority order: VAAPI → NVENC → x264. With no hardware available the recommendation is `{ "encoder": "x264", "presetId": "discord", "reason": "No hardware encoder; using CPU x264 at a lighter target" }`. The wizard applies it through `cmd://settings_set`; no setting is written by this command.
- **Errors:** none. A `--no-default-features` build (no encode probes) takes the same x264 branch.

### 2.6 Settings & preferences

#### `cmd://settings_get` / `cmd://settings_set`

- **Method:** command · **PRD:** M10 · **DB:** — (TOML config per ARCHITECTURE stack) · **Flag:** ⚠
- `settings_get` body: `{ "section": "capture" }` → returns that TOML section as JSON.
- `settings_set` body: partial merge, e.g.

```json
{
  "capture": { "frameRate": 60, "qualityPreset": "youtube" },
  "files": { "dir": "/home/z/Videos/SSP", "namingPattern": "screen-%Y-%m-%d-%H%M" }
}
```

- **9.3 `files` fields (additive, validated by the same merge law):** `autoSplitEnabled` (bool, default `false`), `autoSplitDurationMin` (1–240, default `30`), `autoSplitSizeMb` (64–16384, default `4096`). Pre-9.3 TOML files load with these defaults; out-of-range values are `settings.invalid_value`.
- **11.1 `capture.audioTracks` (additive, default `[]`):** output audio track assignment — `[{ "sourceId": "mic" | "desktop", "trackIndex": 0..N }]`. Empty = the default single pre-mixed stereo track (plan 2.1); distinct `trackIndex` values become separate AAC streams (video is stream 0, audio tracks are 1..=N). Pre-11.1 TOML files load with `[]` (unchanged single-track behaviour).
- **11.2 `audio.noiseSuppression` (additive, default `true`):** RNNoise voice isolation on the mic (48 kHz, 10 ms frames, <15 ms latency). Off = raw mic. Desktop is never denoised (RNNoise is speech-tuned). Pre-11.2 TOML files load with `true`.
- **11.3 `audio.ducking` (additive, default `true`):** sidechain ducking (desktop dips ~12 dB under an active mic, 10 ms attack / 200 ms release) + a look-ahead feedback limiter on each track's mix. Pre-11.3 TOML files load with `true`.
- **13.2 `capture.replayEnabled` (additive, default `false`):** arm the in-memory instant-replay buffer during takes; a clip is only written when `cmd://replay_save` is called. Pre-13.2 TOML files load with `false`.
- **13.3 `capture.dualOutput` (additive, default `false`):** also produce a 9:16 vertical output alongside the 16:9 primary. Pre-13.3 TOML files load with `false`.
- **14.1 top-level `modules` (additive, default `[]`):** `[{ "dir": "/path/to/plugins", "enabled": true, "params": { "gain": 1.0 }, "pins": { "libsspmod_x.so": "<sha256-hex>" } }]` — each enabled directory is scanned once per take for `*.so` modules by the dynamic loader. Loaded modules run in registry order before the video encoder on system-memory or DMA-BUF-backed frames; failures are logged and never fail the recording, and a process failure disables that module for the rest of that take. `params` (additive, default `{}`) holds persisted dynamic-property overrides (`name` → number | bool); the properties UI seeds each control from the module default when a name is absent. `pins` (audit Phase 3, additive, default `{}`) records SHA-256 trust pins per file at enable time; the loader is fail-closed — directories must be real, current-user-owned and not group/world-writable, files must be regular (no symlinks) inside the directory with a matching pin, else they are refused. `modules` is a top-level registry, not a settings section — it is read/written via `cmd://modules_list` / `cmd://module_params_set`, not `settings_get/set`. Entries are optional for older snapshots (JSON-projection law, §5.2).
- **14.2 top-level `remote` (additive, default `{ "enabled": false, "port": 8765 }`):** `enabled` turns on the loopback-only companion WebSocket server (§8); `port` must be 1024–65535 (`settings.invalid_value` otherwise). A bind failure is logged and never blocks app startup. Older TOML files load the disabled default; no UI toggle exists while the Linear UI is locked (the server is configured via this section).
- **200:** full merged settings · **Errors:** `settings.invalid_value`, `settings.schema_mismatch`, `disk.path_unwritable` (persist fail)

#### `cmd://modules_list` / `cmd://module_params_set`

- **Method:** command · **PRD:** 14.1 dynamic-module properties (Modules settings section) · **DB:** — (persisted in TOML `[modules].params`, not DB) · **Flag:** ✓
- `modules_list` → **200:** `[{ "dir": "/path/to/plugins", "enabled": true, "params": [{ "name": "gain", "kind": "float", "min": 0, "max": 2, "default": 1, "value": 1 }], "error": null, "files": [{ "name": "libsspmod_x.so", "sha256": "…", "trusted": true }] }]` — one entry per ENABLED registry directory; `kind` is `"float" | "int" | "bool"`; `value` is the persisted override or the module default. `error` carries the trust-refusal or metadata-timeout reason when the directory could not be inspected/loaded (additive, v1.15.0); `files` lists each eligible `.so` with its current SHA-256 and whether a recorded pin matches. Parameter metadata loads off the IPC thread with a 5 s timeout. A directory that loads no modules still lists with an empty `params`. Load failures are non-fatal (bad modules skipped).
- `module_params_set` body: `{ "dir": "/path/to/plugins", "params": { "gain": 1.5 } }` → **200:** full merged settings. `dir` must be a registered directory (`settings.invalid_value` otherwise); `params` must be an object of `name → number | bool`.
- **Errors:** `settings.invalid_value` (unknown dir / non-object params), `settings.schema_mismatch`

#### `cmd://prefs_get` / `cmd://prefs_set`

- **Method:** command · **PRD:** UI-persistence surface of DESIGN §6.5/§6.6 (HUD/pinned state, PiP position/shape/size) · **DB: P (ui_prefs)** · **Flag:** ✓
- GET body: `{ "key": "pip.position" }` → `{ "key": "…", "value": "corner:bottom-right,margin:24" }` (or all keys with `{}`). All-keys reply (clarified at task 0.8): `{ "prefs": [{ "key": "hud.pinned", "value": false }, …] }`; an unknown key reads as `{ "key": "…", "value": null }` — prefs are optional by design.
- SET body: `{ "key": "hud.pinned", "value": true }` → **200:** `{ "key": "hud.pinned", "value": true }`
- **Errors:** `settings.invalid_value` (unknown key / non-JSON value) — `pip.*`/`hud.*`/`last.*` namespaces only, per DATABASE §2.2
- **Rate law:** set at most once per drag-frame batch (~60Hz max), values flushed by the frontend's throttle; no history — `upsert only`

### 2.7 Shortcuts

#### `cmd://shortcuts_apply`

- **Method:** command · **PRD:** M12 · **DB:** — (persisted in TOML, not DB) · **Flag:** ⚠
- **Purpose:** (re)register global shortcuts via the portal; body: `{ "bindings": [{ "action": "toggle_record", "combo": "Super+Shift+R" }] }` → **200:** `{ "granted": ["toggle_record"], "denied": [] }`. The portal session lives in managed state for the app's lifetime (closed and rebound on re-apply); `Activated` signals route `toggle_record` / `pause` / `stop` through the same `app_state` lifecycle as the tray (audit G1).
- **Errors:** `portal.unavailable` (compositor lacks GlobalShortcuts — UI shows tray fallback notice per PRD risk)

---

### 2.7 Broadcast and monitoring

| Command             | Request                           | Reply                                                                                                                                                                                                                                                                                                                      |
| ------------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `stream_start`      | `{ endpoint, key, preset, kbps }` | Accepts a connection attempt with a live source. The bitrate range is 500–20000 kbps. Invalid input or conflicting session returns `ipc.bad_state`.                                                                                                                                                                        |
| `stream_status`     | None                              | `{phase, elapsedMs, bitrateKbps, droppedFrames, reason}`. Phases are idle, connecting, live, reconnecting, stopping and failed. Encoder counters are nullable. `reason` is the typed publish-failure class (`stream.auth` / `stream.dns` / `stream.tls` / `stream.refused` / `stream.connect_failed`), null unless failed. |
| `stream_stop`       | None                              | Requests cancellation and device cleanup. Poll status for idle.                                                                                                                                                                                                                                                            |
| `system_health`     | None                              | Unix timestamp in milliseconds, CPU total/idle ticks, RAM used/total in KiB, recording path and used/free bytes, labeled temperatures in °C and available GPU utilization percentages. Missing counters are nullable.                                                                                                      |
| `companion_history` | None                              | `{listening, tasks}` with up to 100 newest entries. Each entry carries an ID, tool name, received time in milliseconds, status and short result.                                                                                                                                                                           |

The native publisher connects only after an explicit start. The key lives in memory and reaches the mux helper through its private input pipe. The publisher emits `stream/ended` with its final status. The bridge emits `companion/history-changed` with the task ID on acceptance and completion. Reconnect law (audit B1): failed publishes retry with exponential backoff (1, 2, 4, 8… s, capped 30 s), resetting after 60 s of sustained `live` time; `stream.auth` failures are terminal (no retry). `stream_stop` interrupts backoff and an in-flight connect promptly (the connect thread abandons and stops its own handle). Endpoint URLs may carry query strings (the key is inserted before them, raw `/` in keys preserved); fragments and userinfo are rejected.

## 3. Events (push — the streaming half of the API)

| Topic                             | Payload (example)                                                                             | Rate law (rate limits §4)                                                                           | PRD                  | DB  |
| --------------------------------- | --------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | -------------------- | --- |
| `evt://recording/started`         | `{ recordingId, encoder: "vaapi", startedAt }`                                                | once per session                                                                                    | M7                   | R ✓ |
| `evt://recording/tick`            | `{ recordingId, elapsedMs, state: "recording" \| "paused" }`                                  | **1 Hz**                                                                                            | M6→DESIGN §5.9 timer | R ⚠ |
| `evt://recording/meters`          | `{ mic: {rms: 0.42, peak: 0.71}, desktop: {rms: 0.12, peak: 0.3} }`                           | **≤ 30 Hz, coalesced in Rust**                                                                      | M4                   | — ⚠ |
| `evt://recording/stats`           | `{ fps: 59.8, droppedFrames: 0, bitrateKbps: 12100, encodeTimeMs: 5.2, rssBytes: 132120576 }` | **0.5 Hz**                                                                                          | M8                   | — ⚠ |
| `evt://recording/flagged`         | `{ recordingId, chapter: { offsetMs, label }, chapterCount }`                                 | on user action                                                                                      | flow 7.2             | R ✓ |
| `evt://recording/split`           | `{ recordingId, segmentIndex, path, durationMs, sizeBytes }`                                  | on auto-split threshold crossing (9.3, additive)                                                    | Phase 9.3            | R ✓ |
| `evt://recording/error`           | standard error shape (§1)                                                                     | on failure                                                                                          | M7                   | R ✓ |
| `evt://recording/finished`        | `{ recordingId, recording: {…library row…} }`                                                 | once per session                                                                                    | M9/M14               | R ✓ |
| `evt://library/updated`           | `{ id, deleted: false }`                                                                      | on row change                                                                                       | M14                  | R ✓ |
| `evt://source/lost`               | `{ sourceId, reason: "portal.denied" }`                                                       | on compositor teardown                                                                              | M1–M3                | — ⚠ |
| `evt://device/changed`            | `{ audio: true, camera: true }`                                                               | on PipeWire/V4L2 hotplug (≤ 1 Hz debounced) — audio half live since 2.1, camera half live since 4.1 | M4/M5                | — ⚠ |
| `evt://shell/error`               | `{ error: <§1>, recordingActive }`                                                            | on native/HUD action failure, main window only (§4.1)                                               | M6/M12               | — ⚠ |
| `evt://stream/ended`              | `{ phase: "idle" \| "failed", elapsedMs, bitrateKbps, droppedFrames }` (§8 Status)            | once, when the broadcast publisher exits (v1.14.0 topic rename)                                     | M15                  | — ⚠ |
| `evt://companion/history-changed` | `"<task id>"` (string)                                                                        | on companion task acceptance and completion (v1.14.0 topic rename)                                  | §7/§8                | — ⚠ |

All event payloads are JSON, all carry the topic-scoped kind already shown; the webview subscribes through `lib/events.ts` exactly once per topic.

_(Task 1.4 scope: the recording-session events are live — `recording/started` (once, from `recording_start`, after the session went live), `recording/tick` (1 Hz, `elapsedMs` = wall-clock take time), `recording/stats` (0.5 Hz: fps, dropped frames, encoded bitrate, mean encode time, additive `rssBytes` process RSS since v1.12.0), `recording/error` (a mid-take fault, pushed AT FAULT TIME), `recording/finished` (once, after the trailer was written). Task 1.6: the stop path now upserts the `recordings` row first (`finalizing`→`ready`, one transaction), so `finished.recording.id` is the REAL row id, `recording_stop` returns it, and `library/updated` `{ id, deleted: false }` rides after the upsert commits (M14 event, live now). The JSON/thumbnail columns stay null until M4/flow 7.2/5.1. Task 2.2: `recording/meters` is **live** (audio bus landed) — POST-gain law: readings measure exactly what is recorded, so a muted channel reads zeros and the level slider shapes the bar; BOTH keys are always present in every payload, with a channel that is not enabled in the take (or whose device died mid-take) reading `rms: 0, peak: 0`; a delivered reading holds ~250ms after its ring runs dry and then decays to zeros (bars fall, never freeze); rate = 34 ms period ≈ 29.4 Hz, coalesced in the Rust audio worker (§4/ARCHITECTURE §6). `recording/flagged` needs `cmd://recording_flag` (flow 7.2). `tick.state` carries the live take phase (`"recording"` | `"paused"`, 2.3) — the paused phase freezes `elapsedMs` at pause start and returns with the post-pause value on resume; the UI never infers the phase from elapsed time. Commands `recording_pause`/`recording_resume` flip it (§2.3). Channels: a command failure (`recording_start`/`recording_stop` rejected) travels on the command reply; the event stream carries the ASYNCHRONOUS failures — a mid-take fault is pushed at fault time AND returned by `recording_stop`, so a UI renders one failure once (DESIGN §6.5's no-double-telling law). The error payload is the §1 shape verbatim — it carries no recording id, so a consumer matches it to a take by the code it already knows. A failed index write fails the stop reply typed (`disk.write_failed`) — the take file stays on disk, no `finished`/`library/updated` is emitted.)_

---

## 4. Pagination, Filtering, Sorting, Rate Limits

- **Pagination:** only `library_list` paginates — offset/limit (default 50, max 100), response always echoes `page`. Backend caps hidden growth by returning only `status='ready' AND deleted_at IS NULL` (DATABASE §5 partial index). No cursor pagination: offsets are safe here because the index is write-behind-history and small; revisit only if trash-purge ever reorders rows.
- **Filtering:** `library_list.filter` supports `status`, `kind`, `search` (case-insensitive LIKE). `prefs_get` filters by namespace prefix (`hud.*`, `pip.*`, `last.*`). No other endpoint accepts filters (the surface stays small by design).
- **Sorting:** only `library_list.sort` allows client choice, whitelisted to `created_at | duration | size` × `asc | desc`; default `created_at desc`. Whitelist is exhaustive — arbitrary columns are rejected, matching the exact-indexes discipline of DATABASE §5.
- **Rate limits:** commands are human-initiated — no limiter (a desktop IPC has no strangers), **except** `prefs_set` batched at ≤60Hz as noted; `source_select` no more than once per 500ms (portal sessions are heavyweight); and `source_preview` polled at **≤8fps per live source** (task 3.5 — the Rust mailbox feeds at ≤8fps, so faster polls are cheap no-ops returning the same still; the webview stops polling when the source is not live or the Record view is unmounted). Events have hard coalescing ceilings **in Rust, not the webview** (meters ≤30Hz, stats 2s, tick 1s, hotplug debounced 1s) — ARCHITECTURE §6 law, restated here as the API contract.

---

### 4.1 Window lifecycle (task 2.6)

- `cmd://window_hide`: main window only. Body `{ "recordingId"?: string }`,
  reply `{ "ok": true }`. Omit the id for explicit titlebar minimize-to-tray.
  Supply it only after HUD creation for automatic hiding; a stale/ended take
  is an idempotent no-op. Missing tray host returns `ipc.tray_unavailable` and
  leaves the window reachable; window-operation failures use `ipc.window_failed`.
- `evt://shell/error`: main-window-only native action failure, payload
  `{ "error": <standard §1 error>, "recordingActive": boolean }`.
  Emitted on failure, never polled. `false` resets the session projection after
  a failed stop/finalize; `true` preserves the current recording. Render human
  copy once, deduplicated with any existing recording-error toast.
- `recording/started` initializes the main projection for both tray and IPC
  starts. Stop and native failures restore the main window for feedback.
  Main owns HUD creation and teardown, including late creation after Stop.
  HUD command failures also use `shell/error` for visible main-window feedback.
  Library routing/highlight remains part of the Phase 5 Library surface.

## 5. API Versioning Rules

1. The contract is versioned as a whole: `ipcContract: "MAJOR.MINOR.PATCH"` returned by `system_capabilities` (no HTTP URL to version). The webview pins the expected version in `types/ipc.ts` and checks it at `main.tsx` boot; mismatch → `ipc.contract_mismatch` boot error screen naming both versions.
2. **MINOR bumps** = additive only: new optional fields, new commands, new event topics, new error codes. Older behavior never changes shape. Webview must tolerate unknown fields (the JSON-projection law: Rust truth superset, webview schema subset).
3. **MAJOR bumps** = renamed/removed commands, changed required fields, changed default semantics. Requires editing this file first (governance law carried over from DESIGN §8), a release-note entry, and a migration note for any persisted payload keys.
4. **PATCH** = doc clarifications and new `userMessage` copy; never schema changes.
5. Events default to "fire if subscribed" — a MINOR-added topic is safe against older webviews because the webview subscribes per topic.
6. Since there is no HTTP layer, **there are no URL/path version prefixes**; the `cmd://` and `evt://` schemes and this file's version are the only address space.

---

## 6. Complete Mapping Matrix (the "flag" audit)

| Endpoint                                                 | PRD feature                         | DB table                         | Flag                                                          |
| -------------------------------------------------------- | ----------------------------------- | -------------------------------- | ------------------------------------------------------------- |
| `source_select` / `source_region_set` / `source_release` | M1/M2/M3                            | —                                | ⚠ runtime only, expected                                      |
| `source_preview`                                         | M1–M3 (ARCHITECTURE §6 preview law) | —                                | ⚠ stills only at ≤8fps, never a frame channel                 |
| `audio_list_devices` / `audio_set_channel`               | M4                                  | —                                | ⚠ devices are system state                                    |
| `camera_open` / `camera_close`                           | M5                                  | —                                | ⚠ runtime only, expected (live since 4.1)                     |
| `recording_start`                                        | M1–M5, M7–M11                       | recordings INSERT                | ✓                                                             |
| `recording_pause` / `recording_resume`                   | M7                                  | recordings (no row change)       | ⚠ pipelining is session state                                 |
| `recording_stop`                                         | M7, M9                              | recordings UPDATE                | ✓                                                             |
| `recording_flag`                                         | flow 7.2                            | recordings UPDATE (chapter_json) | ✓                                                             |
| `recording_add_chapter` (9.3 alias)                      | Phase 9.3                           | recordings UPDATE (chapter_json) | ✓                                                             |
| `library_list` / `library_get` / `library_delete`        | M14                                 | recordings SELECT/UPDATE         | ✓                                                             |
| `presets_list`                                           | M11                                 | — (static TOML)                  | ⚠ flagged only if user-defined presets arrive without a table |
| `system_capabilities`                                    | M8/M12                              | —                                | ⚠ probe surface, expected                                     |
| `settings_get` / `settings_set`                          | M10                                 | — (TOML)                         | ⚠ settings-are-TOML is law                                    |
| `prefs_get` / `prefs_set`                                | UI persistence (DESIGN §6.5/§6.6)   | ui_prefs UPSERT                  | ✓                                                             |
| `shortcuts_apply`                                        | M12                                 | — (TOML)                         | ⚠ matches runtime binding                                     |
| `window_hide`                                            | M6/M12, DESIGN §5.8/§6.5            | —                                | ⚠ window lifecycle                                            |
| All events                                               | their commands' features            | as tabled above                  | audited above                                                 |

**Standing flags to re-audit each release:** (1) any `⚠` endpoint that starts persisting state It shouldn't (would need a table + this file's edit first); (2) purge/empty-trash for soft-deleted rows and trashed files (V2 ticket); (3) any event payload that starts carrying media bytes (forbidden — ARCHITECTURE §6).

---

## 7. Starship Control UDS bridge (local-only)

Phase 8 adds a second local surface for Starship Control. It is **not** an HTTP API and does not replace Tauri IPC: the webview keeps using `cmd://` and `evt://`; the bridge exposes only automation tools. The optional WebSocket surface is separate and documented in §8; UDS remains the default.

### Transport and discovery

- Socket: `$XDG_RUNTIME_DIR/starship/bridges/ssp.sock`, newline-delimited JSON-RPC 2.0.
- Manifest: `$XDG_DATA_HOME/starship/plugins/ssp.json`, published at boot and removed on clean exit.
- Peer policy: `SO_PEERCRED` uid must equal the app process uid. Cross-user clients are rejected before any request is parsed.
- Headless stdio mode (v1.17.0): `screen-studio-pro --mcp` serves the same JSON-RPC methods over stdin/stdout with no GUI session (newline-delimited; diagnostics on stderr). It publishes the same manifest with `mcpCliArgs: ["--mcp"]`. Headless `tools/call` answers only `ssp.capture.status` / `ssp.stream.status` (honestly empty replies, `headless: true`); GUI-backed tools return JSON-RPC `-32001`. The UDS bridge remains the full-fidelity surface.

### Methods

`starship/hello`, `initialize`, `tools/list`, `ping`, `tools/call`, `tools/cancel`. Unknown methods/tools return JSON-RPC `-32601`.

### Tools

| Tool                           | Arguments      | Result                                                                                                                                                                                 |
| ------------------------------ | -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ssp.capture.status`           | none           | `{sourceReady, recordingId, paused, ended, pendingSave}` from the single `AppState` snapshot                                                                                           |
| `ssp.capture.start_recording`  | none           | Opens the portal monitor picker, then starts a real take. Returns the §2.3 start reply plus `source` with the approved `id`/`label`/`capabilities`. The portal owns the actual target. |
| `ssp.capture.stop_recording`   | `recordingId?` | The §2.3 stop reply with the real path, duration, size, and additive `cetPath`                                                                                                         |
| `ssp.capture.pause_recording`  | `recordingId?` | `{status:"paused"}`                                                                                                                                                                    |
| `ssp.capture.resume_recording` | `recordingId?` | `{status:"recording"}`                                                                                                                                                                 |
| `ssp.capture.flag`             | `label?`       | `{chapter:{offsetMs,label}}`; same chapter law as `recording_flag`                                                                                                                     |
| `ssp.stream.status`            | none           | `{phase, elapsedMs, bitrateKbps, droppedFrames, reason}` — the `stream_status` snapshot (§2 broadcast Status); `reason` is the typed `stream.*` failure code or `null`                |
| `ssp.stream.start`             | `{endpoint, key, preset, kbps}` | `{phase:"connecting"}` once reserved. Identical validation to `cmd://stream_start`: `destination()` scheme/segment law, `kbps` 500–20000, `preset` must be a `presets_list` id, a live capture source must be selected, and recording⇄broadcast mutual exclusion applies (`ipc.bad_state` otherwise). The key is session-only: never persisted, never logged, never echoed in results or errors |
| `ssp.stream.stop`              | none           | `{phase:"stopping"}`; the publisher exits and emits `stream/ended` once, exactly as the webview Stop path                                                      |

Audio settings follow the §2.6 config-snapshot law; the bridge never accepts raw device ids or audio buffers. The only destination-shaped parameters accepted are `ssp.stream.start`'s (endpoint/key/preset/kbps above). No zoom, cursor-tracking, or checkpoint tools are advertised because SSP does not implement them.

### Errors

Bridge tool failures serialize one §1 `CoreError` as the JSON-RPC error message:

```json
{ "code": "ipc.bad_state", "retryable": false, "message": "No recording is running." }
```

No raw backend error string crosses UDS. Media bytes never cross UDS; the sidecar is a derived metadata file beside the media.

### CET sidecar

`<recording>.cet.jsonl` is derived from `recording.path` — no DB column. Each line is one `cet/1.0` event:

```json
{"type":"header","version":"cet/1.0","recording_fps":60,"duration_ms":12345,"audio_sample_rate":48000}
{"type":"marker","timestamp_ms":1500,"label":"intro"}
```

Only observed facts are written: header fields come from `StopOutcome`; markers come from `chapter_json`. Click, window-switch, silence, and voice-activity events are omitted until real producers exist. Sidecar write failure is non-fatal and logged; the media and library row remain authoritative.

---

## 8. Companion WebSocket bridge (local loopback, opt-in)

Phase 14.2 adds an optional second external surface for Stream Deck/mobile-style controllers that cannot open a Unix socket. It is **not** an HTTP API: the only listener is a raw RFC 6455 WebSocket on `127.0.0.1`, bound only when §2.6 `remote.enabled` is true. It calls the SAME tool dispatcher as §7, emits the SAME §3 events, and carries no media bytes. UDS remains the default surface; the WS server is off by default, has no UI toggle while the Linear UI is locked, and exposes no new tool. Audit S1 hardening (v1.14.0): loopback alone is not a trust boundary for browsers, so handshakes carrying an `Origin` header or a non-loopback `Host` are rejected (403), and every client must authenticate with the per-run token (below) before any tool runs.

### Transport, discovery, peer policy & authentication

- Address: `ws://127.0.0.1:<remote.port>` — loopback only. Binding to any other address is not supported; LAN/WAN access requires an external tunnel and is out of scope. No TLS (traffic never leaves the loopback interface), no CORS/origin allowlist, no HTTP routes beyond the WS upgrade handshake.
- Peer: **no uid check is possible on AF_INET** — `SO_PEERCRED` reports no credentials for TCP. The trust boundary is loopback + token: handshakes with any `Origin` header (all browsers) or a `Host` other than `127.0.0.1:<port>` / `localhost:<port>` are rejected 403 before upgrade; at most 4 concurrent clients; handshake timeout 5 s. UDS (§7) keeps its same-uid check.
- Port: §2.6 `remote.port` (1024–65535, default `8765`). A bind failure is logged via `tracing` and leaves the app fully functional; no `recording/error` event is emitted for a control-surface failure.
- Authentication: at each boot the app writes a fresh random 64-hex token to `$XDG_RUNTIME_DIR/ssp/remote.token` (directory `0700`, file `0600`, removed on clean exit). The client's **first frame must be** `{ "type": "auth", "token": "<token>" }`; the server replies `{ "type": "auth-ok" }` or closes the connection. No other frame is processed before auth.
- Frames: JSON **text** only, max 64 KiB inbound; at most 32 calls per batch. Binary frames are rejected with `ipc.bad_state`. Outbound queues are bounded (64 frames/client): a slow reader drops `recording/meters` frames first and is disconnected on overflow of any other topic. The server stops on clean app exit.

### Client → server frames

| `type`        | Shape                                                                    | Purpose                                                  |
| ------------- | ------------------------------------------------------------------------ | -------------------------------------------------------- |
| `auth`        | `{ "type": "auth", "token": "<64-hex>" }` (must be the first frame)      | Authenticate with the per-run token file (0600)          |
| `tools/list`  | `{ "type": "tools/list", "id": 1 }`                                      | Same nine §7 tools and their parameter schemas           |
| `tools/call`  | `{ "type": "tools/call", "id": 2, "name": "…", "params": {} }`           | Invoke one §7 tool; result shape is identical to §7      |
| `batch`       | `{ "type": "batch", "id": 3, "calls": [{ "name": "…", "params": {} }] }` | Ordered multi-call macro (see atomicity law below)       |
| `subscribe`   | `{ "type": "subscribe", "id": 4, "topics": ["recording/tick"] }`         | Subscribe this connection to a subset of §3 event topics |
| `unsubscribe` | `{ "type": "unsubscribe", "id": 5, "topics": ["recording/tick"] }`       | Stop forwarding those topics; `topics: []` clears all    |

### Server → client frames

- `{ "type": "auth-ok" }` — authentication accepted (sent once, after the auth frame).
- `{ "type": "result", "id": 1, "result": <§7 tool result> }` — success.
- `{ "type": "error", "id": 1, "error": <§1 error shape> }` — failure. `ipc.unknown_command` for an unknown tool/type, `ipc.bad_state` for a malformed frame, binary frame or too-large batch. Raw backend strings never cross the socket.
- `{ "type": "batch_result", "id": 3, "results": [{ "ok": true, "result": … }, { "ok": false, "error": <§1>, "stoppedAt": 1 }] }` — one entry per executed call; `stoppedAt` marks the first failure.
- `{ "type": "event", "topic": "recording/tick", "payload": <§3 payload> }` — only for subscribed topics; the §3 payload and rate law are unchanged. No media bytes or preview frames are ever forwarded.

**Atomicity law (honest scope):** a batch executes its calls in listed order on one dispatch path with no interleaving from other external requests, and returns one reply. It is **not** a transaction: a failed call stops the batch at `stoppedAt`, earlier side effects (e.g. an already-started take) are NOT rolled back. Controllers must not rely on all-or-nothing recording state changes.

**Example macro** (the stale `unmute` example in PLAN is replaced): `batch` with `ssp.capture.status` → `ssp.capture.flag` (`label: "intro"`) → `ssp.capture.start_recording`, which yields one `batch_result`. Raw device ids, audio buffers and encoder settings are never accepted over either external bridge — the §2.6 config-snapshot law still governs takes. The one destination-shaped exception is `ssp.stream.start` (v1.16.0): endpoint/key/preset/kbps ride only the authenticated surfaces above, are validated by the same `destination()`/bounds law as the webview path, and the key is never persisted or logged.
