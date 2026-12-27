# Changelog

All notable changes to ScreenStudio Pro are documented here. Format follows Keep a Changelog. Versions follow the app version in `Cargo.toml` / `tauri.conf.json`; the IPC contract version is tracked separately in `API.md`.

## [Unreleased]

### Fixed

- **Audit fixes (2026-12-27, ponytail-audit findings 1–5):** (1) mux-child pipe writes are now deadline-bounded (O_NONBLOCK + `poll`, 5 s) — a stalled child/disk fails the take with typed `disk.write_failed` instead of freezing the encode worker in the kernel; regression test with a stalled pipe. (2+3) broadcast publish loops stop on structured non-retryable errors and after 10 consecutive failures (text classification now only labels the reason). (4) Removed five unused dependencies (`thiserror`, `anyhow`, `v4l2r` + `camera` feature, `proptest` dev-dep, `@dnd-kit/modifiers`, `@ui-sdk/core`, `@ui-sdk/react`, `motion`). (5) Settings persist is atomic (temp file + rename) — a crash mid-write can no longer truncate `settings.toml` into a silent defaults fallback.

### Added

- **Advanced A0.2 capability probes (API 1.18.0):** `system_capabilities` gains additive `codecs` (per-backend h264/hevc/av1 library presence), `protocols` (rtmp/rtmps/srt), `virtualCamera`, `echoCancelModule`, `inputAccess`, `secretService` probes. Also aligns all three contract pins at 1.18.0 (1.17.0 had bumped API.md only).
- **Advanced A0.3 synthetic source + verify helpers:** deterministic `SyntheticSource` (feature-gated `synthetic-source`, `SSP_SYNTHETIC_SOURCE=1` headless gate; BGRA gradient + burned-in counter + red marker at (16,16), wall-domain pts) with golden-frame compare for Rust tests; `scripts/verify/` assert-codec/duration/frame-pixel/keyframes one-liners. Live-verified headless (no portal dialog).

### Fixed

- **Dual-source audio inflation (mix pacing):** the audio worker emitted a mix slice whenever *either* ring had data, laying mic and desktop timelines end-to-end (~2× AAC packets on dual-source takes). Mix passes are now paced to the 10 ms window tick (empty ring contributes silence that slice; late quantum joins the next), with burst catch-up only on real backlog (≥8 windows buffered). Dual-source 12 s take: 559 packets, audio 11.904 s vs video 11.933 s (was 1123 / ~24 s class).

## [0.1.0-beta.12] - 2026-12-13

### Added

- **Headless Starship `--mcp` Stdio Mode (`API v1.17.0`):** Dispatches `screen-studio-pro --mcp` cleanly before GUI/tray boot to serve real `AppState`/bridge capabilities over newline-delimited JSON-RPC alongside the live GUI Unix domain socket bridge (`ssp.sock` + `ssp.json`).

### Fixed

- Gated RNNoise denoise references behind the `encode` feature flag so non-encode builds compile cleanly.

## [0.1.0-beta.11] - 2026-12-11

### Fixed

- **Native PipeWire microphone capture (2026-12-10):** mic capture migrated from CPAL to PipeWire (CPAL's in-process stream never delivered a callback on PipeWire systems; standalone replicas captured fine). Stale saved mic selections fall back to the system default source with a warning instead of silence. `cpal` dependency removed. Live-verified: first callback fires, meters and takes carry real signal.
- **Device-collision guard no longer fails the take (2026-12-10):** when mic and desktop device ids collide, the desktop leg previously hard-errored resolving the mic's wire id as a sink. It now follows the default sink at zero gain (desktop muted, `collisionMuted: true` in `audio_json`, intake continues).
- **Replay buffer + HUD (2026-12-10):** HUD now seeds capture settings at boot (Save-replay button renders); replay mux sorts/rebases/clamps packet order instead of dying on non-monotonic DTS.
- **Long-take latency overflow (2026-12-10):** CTS stamped in the wall domain at dequeue; latency meter sums saturate (worker panicked at ~3 min on u64 sums before).
- **720p scaling on VAAPI (2026-12-10):** first-frame size-mismatch rejection removed (scaler converts); scaled presets no longer fail `stream_lost` on the hardware path.
- **Hotkeys (2026-12-10):** portal triggers translate `Super+`→`Meta+` at bind time; listener reconnect loop after session resets. Bridge `start_recording` reuses a live preview session instead of `portal.busy`.
- **Mux timestamp normalization (2026-12-11):** encoder packets with negative/backward stamps at take start (x264 reorder, AAC priming, anchor races under load) aborted `ssp-mux` via movenc's `next_dts >= 0` assertion under CPU saturation. Both muxers now apply a common per-take offset + per-stream monotonic clamp; `ssp-mux` clamps as defense in depth.
- **Audio duration inflation (2026-12-11):** the wholly-dry pad fired on momentary dryness between PipeWire quanta, inserting silent chunks over real audio (~1.5× AAC packets; audio tracks ran 1.5–2.5× video length). Pad now requires 250 ms of continuous no-production. Desktop-only takes: 562 packets / 11.968 s audio vs 11.923 s video (was 838 / 17.856 s); mic-only likewise.

### Added

- **Empirical encoder benchmark (12.3):** `autoconfig_recommend` now prefers the measured-fastest backend (real 720p throughput) with the capability recommendation as fallback.
- **Latency assertion (12.2):** monotonic CTS≤FER≤FERC≤PIR check + violation counter in the meter.
- **IEC square-law fader taper:** `channel_gain` = (level/100)² (documented in API §2.2).
- **Ducker transition logging (debug):** sidechain engagement is now visible in logs (`SSP_LOG_LEVEL=debug`).
- **Broadcast companion tools (API 1.16.0, Phase 16.5):** `ssp.stream.status/start/stop` join the shared §7/§8 dispatcher (mirroring `stream_*` IPC exactly, via a shared `broadcast::start` entry). The stream key transits only the authenticated local surfaces and is never persisted or logged. Live-proven: local RTMP listener dropped twice → backoff reconnects with zero `stream/ended`; tool-stop ends cleanly.

### Verified live (KDE host, 2026-12-10)

- 11.3 ducking: 10.8 dB settled duck vs 0.3 dB control. 11.4 collision: desktop muted, `collisionMuted:true`. 11.4 loudness: inter-sample true-peak +3.10 dB detected (theory +3.01 dB); integrated LUFS ≈ theory.
- Docs: `FEATURES.md` refreshed to beta-track scope; `docs/screenshots/` recaptured on DESIGN v7.6 (dark + light); README hero now a real screenshot.
- 15.1 release evidence: beta.10 packages checksum- + extraction-verified, then full clean-container install/uninstall (+ beta.9→beta.10 upgrade on Ubuntu) across Ubuntu/Fedora/Arch (`docs/release-audit.md` §9). Unused `config` dependency removed.

## [0.1.0-beta.10] - 2026-12-09

### Fixed

- **CI audit job green (2026-12-09):** `serde_json` 1.0.154 → 1.0.157 (clears RUSTSEC-2026-0649/0650/0659) and the Cargo audit job gains `checks: write` so audit-check can create its check run. Beta.9 shipped with this job red; beta.10 closes it.

### Added

- **ALP-style dashboard + System Health cards (2026-12-09):** Dashboard shortcuts now use the Audio Labs Pro card anatomy (tinted icon chip, corner line graphic, label/sublabel, arrow) on SSP tokens; System Health gains ALP-style metric cards (CPU/RAM/disk/GPU/temp/encoder with icon chips, value bars and sublabels), a Normal/Attention status pill, and a live 1 Hz CPU+memory telemetry chart with history — all fed by the existing `system_health` samples, no fabricated data. `StatCard` gained additive optional `bar`/`barTone`/`sublabel` slots. Dashboard cards are DESIGN v7.6 featured cards (one categorical hue per card, warm/cool checkerboard; fixed opaque colour-mix tint ladder for border/background/chip/graphic, 16px/12px featured radii, 44px chips, 160x80 faint graphics).

## [0.1.0-beta.9] - 2026-12-09

### Fixed

- **Audit Phase 5 — verification pass (2026-12-09):** continuous 60-minute VAAPI take passes PRD §8 (0.000% steady drops, ~10.7 ms drift, ~148 MiB peak RSS); composite crop/PiP paths now refuse truncated frames with typed `capture.frame_truncated` instead of panicking; release profile returns to `panic="unwind"` so session-worker panics surface as typed encoder failures instead of aborting the app (the `JoinErr` handlers were unreachable under `panic="abort"`). Wiring traces for unchecked PLAN items recorded in PLAN.md.
- **Audit Phase 4 — library delete removes files (2026-12-09):** Delete now has two modes — "Move to trash" (media, auto-split segments and thumbnail go to the desktop trash, then the row is soft-deleted; the toast reports freed space) and "Remove from library only" (files kept). Health sampling uses `statvfs` instead of shelling out to `df`. No new dependency (hand-rolled freedesktop trash).
- **Audit Phase 3 — dynamic-module safety (2026-12-09):** module directories must be real, current-user-owned and not group/world-writable; `.so` files must be regular files inside the directory with a SHA-256 pin recorded at enable time (changed or unpinned files are refused, fail-closed). `modules_list` no longer `dlopen`s on the IPC thread (off-thread load with a 5 s timeout, per-directory `error`/`files` in the reply), and module parameter descriptors are null/range/count-validated host-side. API → **1.15.0** (additive `modules[].pins`, `error`, `files`).
- **Audit Phase 2 — broken features made functional (2026-12-09):** global shortcuts now actually fire — the portal session lives in managed state and `Activated` signals route through `app_state` like the tray (the session previously died when `shortcuts_apply` returned); broadcast reconnects no longer burn 3 lifetime attempts (exponential backoff, reset after sustained live, auth failures terminal), publish failures surface a typed reason, stop interrupts an in-flight connect, and endpoint URLs may carry query strings with raw key paths. Unused `tauri-plugin-global-shortcut`/`-notification` crates and npm packages removed.

### Changed

- **Audit Phase 1 — security quick wins (2026-12-09):** companion WS now rejects browser/foreign-Host handshakes (403), requires a per-run 0600 token as the first frame, caps clients at 4 with bounded queues (meter frames drop first, slow readers disconnect); a real CSP is set in `tauri.conf.json`; capabilities split into least-privilege `main.json`/`hud.json`; CI/release actions and `starship-plugin` pinned by SHA/rev, release secrets made explicit, `cargo audit` added to CI. WS clients must send the auth frame first (API 1.14.0 §8).
- **Audit Phase 0 — contract reconciliation (2026-12-09):** AGENTS.md/ARCHITECTURE.md aligned to shipped beta.8 scope (broadcast M15, module host, DESIGN v7.5); PLAN gains Phase 16 (Broadcast) and a refreshed register; API → **1.14.0**: event topics renamed to the domain/verb law (`stream-ended` → `stream/ended`, `companion-history-changed` → `companion/history-changed` — payloads unchanged, now in §3 and the WS topic list) and module runtime failures split to `module.process_failed`. No behavior changes.

## [0.1.0-beta.8] - 2026-12-09

### Added

- Redesigned dashboard, capture workspace, settings, and paginated library under DESIGN v7.5.
- System Health and Starship Control task history.
- Session-only custom RTMP/RTMPS broadcasting with connection status and retry.

### Verification notes

- Local RTMP receiver verified with H.264 video and AAC audio. Provider, physical-device, upgrade, and fractional-scaling checks remain outstanding.

### Added

- **DESIGN v7.0 sidebar shell (approved redesign):** collapsible left sidebar (Studio/Library/Settings workspaces, settings-category menu, capture inspector host), dashboard center with region numeric inputs, mixer deck below the preview with vertical LED segment meters + mix-bus bridge, and a right stats rail (FPS/bitrate sparklines, drops, latency, loudness, RSS). Settings gain two-column short rows at wide widths. Palette/token law unchanged from v6.2; layout law replaced per explicit user overrule. IPC contract → **1.12.0** (additive `rssBytes` on `recording/stats`).

### Fixed

- **Spurious startup library error:** `prefs_get` routed a missing-key read through `db_error`, logging `ERROR library db failure: Query returned no rows` at every boot even though unknown prefs are optional by design (API §2.6). The lookup now uses rusqlite `optional()` so only real DB failures log.

## [0.1.0-beta.7] - 2026-12-08

### Fixed

- **Installed beta.6 could not start (boot gate "no answer"):** commit `aa6a988` registered library commands with a second Tauri `invoke_handler` call, which replaces — never merges — the first handler, un-registering every other command including `system_capabilities`. The packaged app therefore rendered the "could not reach its recording core" screen (`expected 1.11.0 / found no answer`). Library commands are now registered inline in the single production handler list, with mock-runtime coexistence and single-registration guard tests. An uncommitted localhost-HTTP boot workaround (`0.0.0.0:30303`) was reverted in favour of this root-cause fix.

## [0.1.0-beta.6] - 2026-12-06

### Added

- **Phase 14.1 — dynamic-module properties UI:** new **Modules** settings section (DESIGN v6.2, additive 8th rail item) renders each enabled module directory's parameters as the shared `--primary` range slider (Float/Int) or flat `Switch` (Bool). New commands `cmd://modules_list` and `cmd://module_params_set` (API **1.11.0**, additive) read and persist overrides into the new `modules[].params` map (`name → number | bool`, default `{}`); values snapshot at take start. No new control style, color, or dependency; palette/geometry lock unchanged.

- **Phase 14.2 — opt-in loopback companion bridge:** `remote/{mod,ws}.rs` serves RFC 6455 JSON frames on `127.0.0.1` (`tokio-tungstenite`), with `tools/list`, `tools/call`, fail-fast ordered `batch` and subscription-based forwarding of existing §3 events. Both external surfaces call one shared `AppState` tool dispatcher. Settings gain `remote.enabled` (default off) and `remote.port` (default 8765); no UI toggle while the Linear UI is locked. IPC contract → **1.10.0** (additive). Trust boundary: UDS keeps its same-uid check; TCP has no `SO_PEERCRED`, so the WS surface is loopback-only with no uid guarantee. LAN/WAN access remains out of scope.

- **Phase 14.1 — dynamic module source routing:** enabled `modules` directories are loaded once per take and their modules process frames in place on the recording worker before encoding. System-memory and DMA-BUF-backed frames are supported by the C ABI mapping; a module error is logged and disables that module for the remaining take without failing the recording. Fixture cdylib tests compile a tiny plugin, load it through the real loader, mutate a host frame, and complete a real take. IPC contract → **1.10.1** (PATCH clarification; no shape change).

### Changed

- **Contract drift sync (2026-12-02, no feature code or UI changes):** `API.md` advances to **1.9.0** (MINOR, additive) to document the surface that shipped in beta.5 — `cmd://autoconfig_recommend` (§2.5), `cmd://replay_save` (§2.3), and the post-1.8.0 settings fields (`capture.audioTracks`/`replayEnabled`/`dualOutput`, `audio.noiseSuppression`/`ducking`, top-level `modules`). Version mirrors in `src-tauri/src/ipc/commands.rs`, `src/types/ipc.ts`, AboutPane/boot/IPC tests and TESTING.md updated in lockstep. `PLAN.md`'s register, phase checkboxes and milestone references were refreshed to match the code; `PRD.md`'s status/version metadata now names `0.1.0-beta.5` and DESIGN v6.1. No command, event, payload, default or error-code shape changed.

### Fixed

- **Count-only (`--no-default-features`) build:** cfg-gated the encode-only anti-feedback collision test and marked the 12.1 capture-drop counter as intentionally unused without encode; CI now runs no-default clippy and tests alongside the default gates.
- **Release lockfile guard:** `release.yml` now gates the reusable packaging workflow on a `validate-lock` job (`cargo metadata --locked`), and `ci.yml` runs the same check on main, so a version bump with a stale root `Cargo.lock` fails before a tag can produce broken packages (the `v0.1.0-beta.5` failure mode).
- **Companion bridge boot panic:** the Tokio `TcpListener::from_std` conversion now runs inside the spawned task rather than Tauri's synchronous `setup`, found by a real app launch (`there is no reactor running`). The loopback bridge no longer panics at boot; the listener still fails non-fatally.

## [0.1.0-beta.5] - 2026-11-27

### Added

- **Zero-copy DMA-BUF ingestion (10.1):** `capture/dmabuf.rs` imports PipeWire DMA-BUFs as EGLImages with a `memmap2` CPU-map fallback (opt-in `SSP_DMA_BUF`); default MemFd path unchanged.
- **HEVC / AV1 hardware codecs (10.2):** `encode::Codec` + `select_encoder_codec` map backend×codec to `h264|hevc|av1_vaapi` / `_nvenc`; `EncodedPacket.latency` (CTS/FER/FERC/PIR) + `encodeLatencyUs` stat.
- **Multitrack audio (11.1):** `AudioChannelMap` + per-track AAC emission (ffprobe: video + 2 discrete AAC); `AudioPane` track-assignment UI.
- **RNNoise voice isolation (11.2):** `nnnoiseless` (pure Rust) on the mic, `audio.noiseSuppression` + toggle.
- **Sidechain ducking + limiter (11.3):** `pipeline/ducking.rs` (desktop −12 dB under mic, look-ahead limiter) + device-ID collision auto-mute.
- **Drop classification (12.1):** `DropClassifier` (capture vs encoder) + HUD overload banner.
- **Auto-config wizard (12.3):** `autoconfig_recommend` + first-run `FirstRunWizard` (Burgundy/Linear).
- **Output scaler (13.1):** Lanczos for downscale.
- **Instant replay (13.2):** `ReplayBuffer` + `replay_save` (video-only clip) + HUD trigger (default-off).
- **Dual 16:9 + 9:16 output (13.3):** producer fan-out + second encoder/muxer/worker + `CaptureInspector` toggle (opt-in).
- **Dynamic module ABI (14.1):** `ssp-module.h` C-ABI + `libloading` `ModuleHandle` + `[modules]` registry.

### Changed / fixed

- `check:linear` hardened (no-green, no-foreign-primary, no-charts, token sync); `pipeline/composite` gated behind `encode` (fixes `--no-default-features`); `Cargo.toml` `default-run`.
- **Known gated (not in this build):** 10.2 `PASS_TEXTURE` zero-copy map (DRM bindings absent — falls back to upload); 13.3 dual-output live sync; 14.1 module routing/UI; 14.2 WebSocket RPC.

## [0.1.0-beta.4] - 2026-11-26

### Changed

- **Linear palette v6.1 — Burgundy primary, no green, no charts (`DESIGN.md` v6.1):** The shared `src/styles/linear-theme.css` (byte-identical across all six apps) drops green, teal, `--blue-text`, `--chip-blue` and the `--btn-primary-*` pair, and adds `--sky-text` / `--chip-sky`; positive, healthy, online, done and up states now use **sky** instead of green. A new per-app `src/styles/app-accent.css` carries this app's single primary accent, **Studio Burgundy** (`--primary` family), used for the Record CTA, switches, faders, selection/region borders, focus rings, links and the assigned chip. `src/styles/recording-tokens.css` is reduced to the recording-only `--rec-red` (live dot and timer); the live state always pairs a pulsing dot with a `REC` label. All components were repointed by role and the Tailwind bridge in `src/tailwind.css` remapped.
- **Charts removed:** ECharts is dropped from this app (capture/streaming needs no dashboard charts). `TelemetryDeck` now renders stat cards (frame rate, bitrate, dropped frames — dropped tinted `--red-text` only above zero), a Live/Idle `StatusPill`, and a single encode-budget `ProgressRow`. `echarts-linear-theme.ts`, `DonutLegend` and `RangeTabs` are deleted and the `echarts` dependency removed (main bundle ~1,534 kB → ~408 kB).

### Added / Changed (enforcement & build)

- **`check:linear` hardening:** fails on any green/teal hue (75–170°) or `green|emerald|teal|lime` class, any foreign-app primary accent value, any `echarts` / `echarts-linear-theme` import, and palette-file drift (pinned sha256 for `linear-theme.css` and `app-accent.css`), in addition to the existing blur/translucency/glow/shadow/pill/retired-value rules.
- **Build:** added `default-run = "screen-studio-pro"` to `src-tauri/Cargo.toml` so `cargo run` / `tauri dev` build the app binary rather than the `ssp-mux` helper (two binaries, no default).

## [0.1.0-beta.3] - 2026-11-25

### Fixed

- **Multi-distro FFmpeg SONAME crash (`libavutil.so.58` / `libavcodec.so.60` not found):** Switched release packaging in `.github/workflows/release.yml` (via `zvirox/release-workflows@v1` `per_distro_build: true`) to compile release binaries natively inside Ubuntu 24.04, Fedora Latest (`ffmpeg-free-devel`), and Arch Linux Latest (`ffmpeg`) containers instead of repacking one Ubuntu-linked binary across incompatible FFmpeg ABIs.
- **Explicit runtime dependencies & custom protocol:** Added `ffmpeg` and ALSA runtime dependencies (`libasound2t64 | libasound2` for `.deb`, `alsa-lib` + `(libav*-free or ffmpeg-libs)` for `.rpm`, `ffmpeg` + `alsa-lib` for `.pkg.tar.zst`) in `packaging/nfpm.yaml`, enabled `--features custom-protocol` explicitly in release builds, and excluded `ubuntu:22.04` smoke test (`smoke_ubuntu22: false`) since `ssp-mux` uses FFmpeg >= 5.1 `AVChannelLayout`.
- **CI & container smoke-test hardening:** Added early `--version` / `-V` CLI handling in `src-tauri/src/main.rs` so headless containers can execute `screen-studio-pro --version` (`check_version_flag: true`), verified shared-library resolution (`ldd`) across `/usr/bin/*` ELF binaries in clean containers, and added `npm run check:linear` and `npm run build` to `.github/workflows/ci.yml`.

## [0.1.0-beta.2] - 2026-11-25

- **Phase 7.4 — real hardware encoders pulled forward from 10.2:** `hw_vaapi.rs` and `hw_nvenc.rs` are no longer stubs. VAAPI creates a DRM-render-node AVHWDeviceContext + NV12 AVHWFramesContext, uploads system-memory frames to surfaces, and encodes with `h264_vaapi`; NVENC mirrors the path with a CUDA device and `h264_nvenc` (compiles + probes, UNQUALIFIED here — no NVIDIA GPU on the test host). Availability probes now require real device init, `SSP_FORCE_ENCODER` fails typed instead of silently falling back, and all backends share the `Encoder` seam behind `Box<dyn Encoder>`. Hardware streams get a yuv420p codecpar so MKV/fragmented MP4 stay ffprobe-valid. The perf harness now measures A/V drift from actual `EncodedPacket` pts (a half-rate audio feeder bug was fixed in the process) and activates the PRD §8 hardware gates via `is_hardware`. Reconciled PRD §8 with PLAN 7.4 to the stricter **<50 ms / 60 min, <150 MB RSS, <0.5% drops @1080p60** targets. Measured on Intel TigerLake (release, 5 s @1080p60): **0% steady drops, 126 MiB RSS, 10.6 ms drift**; a shortened 5 × 60 s soak held 0 drops/take, 113–128 MiB RSS and 10.66 ms drift with flat threads — short-take gates pass; the full 60-min soak and NVIDIA qualification remain open. No UI changes; DESIGN.md v5.0 untouched.

- **Phase 9 gate — automated SIGKILL proof**: `sigkill_parent_leaves_probeable_file` re-execs the test harness as a real parent, kills it with `SIGKILL`, and verifies the orphaned `ssp-mux` child finalizes an ffprobe-valid, duration-bearing MKV. `mpv` full-seek playback remains a human gate.
- **Phase 9.3 — native chapters & gapless auto-split (code-complete)**: `recordings.chapter_json` is authoritative; `ssp-mux` projects it into native MKV/MP4 chapter tags after stream setup, after each split and at finalize (`ffprobe -show_chapters` proof). Added `recording_add_chapter` as an additive alias of `recording_flag`, the `recording/split` event, and additive `segmentJson`/`chapterCount` reply + library fields. Files settings gain default-off `autoSplitEnabled` with validated duration (1–240 min) and size (64–16384 MB) thresholds; the worker requests gapless segment paths over the same bounded pipe with no dropped frames. One logical take stays one SQLite row: migration `0003_auto_split.sql` adds `segment_json` (`user_version` 3) with ordered segment paths/sizes/durations and `updated_at` on mutations. IPC contract advanced to **1.8.0** (additive only). The full SIGKILL stress gate stays separate and is NOT claimed.
- **Final Locked Linear UI (`DESIGN.md v5.0`)**: Completed full Unified Linear-Style Design System across every surface — solid opaque dark (`#050505` / `#111213` / `#1A1B1E`) and light (`#F3F4F6` / `#FFFFFF` / `#F4F5F7`) tokens, 1px hairline borders, self-hosted `Inter` + `JetBrains Mono` typography (`12/13/14/16/20/28 px`), minimal `8px/6px/4px` rounding with zero pill clutter, zero dark-mode shadows, zero `rgba()`/translucency, and zero macOS CSD dots. Studio Burgundy / Broadcast Signal Red reserved exclusively for recording buttons and live recording indicators.
- **Window & Chrome**: Updated primary window defaults to `1280×800` (min `1024×640`, `decorations: false`, `transparent: false`), added dynamic `tauri.conf.json` version badge and live recording indicator to `TitleBar`, unified theme persistence on `localStorage["ui-theme"]`, and updated close button hover to `#E5484D`.
- **Telemetry & Meters**: Added `TelemetryDeck` with Apache ECharts real-time FPS/dropped line trace (`RangeTabs`) and CPU/GPU encode donut (`DonutLegend`) driven by live `session.stats`; updated `AudioMixerDeck` level meters to green → amber → red with blue gain sliders.
- **Enforcement**: Hardened `scripts/check-linear.mjs` (`npm run check:linear`) to fail on blur, translucency, glow, dark-mode shadows, macOS CSD dots, disallowed pill shapes, and raw hex colors outside `src/tailwind.css`.
- **Phase 9.1 — native hybrid MP4 (code-complete)**: `.mp4` takes are now written as fragmented MP4 (`moof`/`mdat`) by `ssp-mux` with a 1 s fragment cadence; the old post-take MKV→MP4 remux was removed. An EOF-finalized take is ffprobe-valid and contains `moof` boxes. Full SIGKILL/player-seek proof remains open.
- **Phase 9.2 — subprocess muxer isolation (code-complete)**: All takes now spawn `ssp-mux`; the parent keeps encoders and sends length-prefixed, bounded packet frames over an anonymous pipe. The child owns libavformat, flushes AVIO at the session's 1 Hz cadence, and writes the container trailer on stdin EOF — the kernel guarantees EOF when the parent dies. Added `[[bin]] ssp-mux`, nfpm packaging of `/usr/bin/ssp-mux`, and EOF/finalization tests with ffprobe checks. Full SIGKILL gate remains open.
- **Phase 8 — Starship Control bridge (code-complete)**: Publishes a real manifest at boot, binds the UDS socket with same-uid peer verification, and routes `capture.status/start/stop/pause/resume/flag` through the single `AppState` lifecycle. Removed fabricated zoom/checkpoint tools and stub replies. Exports derived `cet/1.0` sidecars with observed header/marker facts only; `recording_stop` now returns an additive `cetPath`. IPC contract advanced to **1.7.0** (additive). External Starship GUI discovery/command remains a live gate.

## [0.1.0-beta.1] - 2026-11-24

- **Packaging & CI**: Locked `nfpm` packaging workflow generating native `.deb`, `.rpm`, and `.pkg.tar.zst` assets alongside `SHA256SUMS` (AppImage, Flatpak, tarballs, and AUR retired).
- **Starship Control Bridge Scaffold**: Added `starship_bridge.rs` (`starship-plugin` SDK schema & tool definitions with unit tests; live runtime daemon startup and CET telemetry export scheduled in Phase 8).

## [0.0.1+alpha.9] - 2026-11-23

Released under tag `v0.0.1-alpha.9` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Design system v3.2, "Quiet Studio Instrument". No capture, encoder, IPC, or production behavior changed.

### Changed

- `DESIGN.md` advanced to v3.2: sentence-case labels, quiet neutral surfaces and hairlines, Burgundy reserved for the primary Record action and true selection, fixed-contrast copy on the black preview canvas, and one easing curve.
- Tokens, glass recipes, component classes, and documentation screenshots updated across the whole app.
- Duplicated bottom preset selector removed; HUD/library/settings copy tightened; decorative accent hovers, uppercase tracked overlines, and bouncy motion removed.

## [0.0.1+alpha.8] - 2026-11-23

Released under tag `v0.0.1-alpha.8` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Flatpak offline asset loading hotfix; application behavior and the DESIGN.md v3.1 interface are otherwise unchanged from alpha.7.

### Fixed

- **Bundle static frontend assets and enable custom protocol for Flatpak.** Raw `cargo build --release --offline` in the Flatpak sandbox built the app in dev mode (`cfg(dev)` active) because `custom-protocol` was not declared or enabled, directing the WebKitGTK webview to `http://localhost:1420` instead of the embedded assets (`tauri://localhost`). Added `custom-protocol = ["tauri/custom-protocol"]` to `src-tauri/Cargo.toml` and enabled `--features custom-protocol` in the Flatpak manifest.
- **Added CI release verification gates.** The Flatpak release workflow now inspects the binary to ensure `tauri://localhost` is present and verifies `flatpak-startup.log` does not report connection refused or localhost connection failures.

## [0.0.1+alpha.7] - 2026-11-22

Released under tag `v0.0.1-alpha.7` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Flpak packaging hotfix; application behavior and the DESIGN.md v3.1 interface are otherwise unchanged from alpha.6.

### Fixed

- Grant network access with `--share=network`; the `xdg-desktop-portal` ProxyResolver returns `NotAllowed` when the app has no network access, which was the persistent in-app GDBus error after alpha.6.
- Preserve the GNOME 49 runtime, the `--talk-name=org.freedesktop.portal.ProxyResolver` permission, and the alpha.6 release-time shared-library and 20-second startup gates.

## [0.0.1+alpha.6] - 2026-11-22

Released under tag `v0.0.1-alpha.6` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Flatpak packaging hotfix; application behavior and the DESIGN.md v3.1 interface are otherwise unchanged from alpha.5.

### Fixed

- Allow the WebKitGTK proxy-resolution portal call by adding `--talk-name=org.freedesktop.portal.ProxyResolver` to the Flatpak manifest.
- Preserve the GNOME 49 runtime and the alpha.5 release-time shared-library and 20-second startup gates.

## [0.0.1+alpha.5] - 2026-11-22

Released under tag `v0.0.1-alpha.5` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Flatpak runtime hotfix; application behavior and the DESIGN.md v3.1 interface are otherwise unchanged from alpha.4.

### Changed

- Build and run the Flatpak on GNOME 49 instead of GNOME 48 to address the remaining external `SIGKILL` during WebKit startup.
- Preserve the bundled libappindicator tray runtime and the release-time shared-library and 20-second startup gates.

### Diagnostic evidence

- The same alpha.4 binary and real app data survived five eight-second launches and three full 20-second launches with GNOME 49; three matched GNOME 48 controls exited with status `137` within five seconds.
- The evidence isolates the correction to the runtime stack, not to WebKitGTK or Mesa individually.

### Validation boundaries

- Packaging-only change: no capture, recording, encoder or production frontend behavior changed.
- The published alpha.5 Flatpak must still pass release CI and repeated 20-second launches from the existing system installation before the startup correction is considered verified; clean-VM installation and full recording validation remain open.

## [0.0.1+alpha.4] - 2026-11-22

Released under tag `v0.0.1-alpha.4` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Flatpak startup hotfix; application behavior and the DESIGN.md v3.1 interface are otherwise unchanged from alpha.3.

### Fixed

- Bundle the libappindicator tray runtime and its libdbusmenu/libindicator dependencies so the Flatpak no longer panics before opening its main window.
- Add built-sandbox shared-library checks and an Xvfb + D-Bus startup smoke gate before the release workflow can attach the `.flatpak` asset.

### Validation boundaries

- Packaging-only change: no capture, recording, encoder or production frontend behavior changed.
- Release run `45004143614` passed the library/startup gates and all four package jobs. The published Flatpak also passed an isolated host install, dependency-resolution and 30-second launch check; clean-VM installation and full recording validation remain open.

## [0.0.1+alpha.3] - 2026-11-22

Released under tag `v0.0.1-alpha.3` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Third alpha release: DESIGN.md v3.1 legibility, responsive-layout and accessibility refinement, with refreshed documentation and labelled mocked-IPC UI previews.

### Added

- Responsive two-column and stacked Record layouts below the desktop tri-panel breakpoint, without horizontal page overflow.
- Shared button treatment and clearer control, gallery, mixer and settings states across both themes.
- Four refreshed 1440×960 README previews covering Record dark/light, Settings and Library.

### Fixed

- Region crop dragging now registers with its drag provider, uses native-source coordinates and respects letterboxed preview geometry; keyboard nudges remain native-pixel steps.
- Settings tabs now implement arrow-key navigation and explicit tab/panel relationships.
- Navigation targets, text wrapping, focus visibility, scale/translate motion and reduced-motion behavior were corrected across the studio UI.

### Verified

- Frontend: `npm run typecheck`, `npm run lint`, 321 Vitest tests across 35 files, and production build all pass.
- Rendered browser checks: 1440×960, 1040×680 and 640×800 in both themes, keyboard navigation, reduced motion, no horizontal overflow and no console errors.
- CI run `44995837385` passed the frontend and Rust jobs for the UI/documentation change set. The local Rust rerun was blocked by host FFmpeg 8 bindgen requiring unavailable CUDA SDK types; no production Rust behavior changed in this release.

### Known limitations

- VAAPI/NVENC remain unimplemented; x264 is the working fallback.
- Packages are CI-built but have not been install-verified on test VMs.
- README screenshots are mocked-IPC frontend previews, not real recording sessions or packaged-app captures.

## [0.0.1+alpha.2] - 2026-11-19

Released under tag `v0.0.1-alpha.2` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

Second alpha release: complete wide-window floating-island studio redesign inspired by Camo Studio, Meld Studio, and PRISM Live Studio, full test suite expansion, and release timeline codification.

### Added

- **Design System v3.0 (DESIGN.md v3.0)**: Symmetrical floating glass islands, Obsidian Slate neutral palette (`#0A0B0E`), refined hardware radii (`r.sm=8px`, `r.md=12px`, `r.lg=16px`, `r.xl=20px`), specular glass borders (`border.glass`), and atmospheric shadow tiers (`elev.1`, `elev.2`, `elev.float`).
- **Integrated Studio Titlebar (NavBar CSD)**: Custom CSD header with window control dots, centered view capsule (`Record` | `Library` | `Settings`), live telemetry pill (`1080p60 VAAPI`), and 40px primary Record pill CTA button.
- **Hero 16:9 Floating Preview Canvas (SourceDeck)**: Abolished the 1:1 square frame; preview is now native 16:9 widescreen with 16px corner radius and 1px specular border, housing interactive Camera PiP and region drag handles directly on canvas.
- **Left Floating Inspector Deck (CaptureInspector)**: 300px glass island housing 3-way segmented source switcher (`Monitor` | `Window` | `Region`) with hotkeys `1`, `2`, `3`; target resolution badge; Camera PiP controls (device popover, circle/rounded shape switcher, 4-corner snap grid, size slider, self-insert switch); quality preset dropdown; hardware encoder status badge (`VAAPI (Hardware)` / `CPU Fallback`).
- **Sub-Canvas Floating Audio Mixer Deck (AudioMixerDeck)**: Positioned symmetrically below 16:9 canvas with dedicated vertical channel cards for Mic and Desktop audio, live stereo peak/RMS meter bars (-60 to 0 dBFS with -6 dB compression zone), volume gain fader sliders, tactile Mute buttons, and DSP badges (`RNNoise`, `Gate`, `Auto-Ducking`).
- **Right Takes & Presets Gallery (TakesGallery)**: 260px floating glass card with fast toggle between Takes (16:9 thumbnails, duration chips, quick actions) and Presets (hotkey badges `F1`, `F2`), empty state illustration, and full library navigation.
- **Responsive Layout Architecture (RecordView)**: Tri-panel studio integration with responsive collapse toggle for viewports narrower than 1120px.
- **Ecosystem Architecture (REAOS.md)**: Reverse-engineering study of installed broadcast app and modern Wayland screen recorders, detailing multi-track audio pipelines, zero-copy compositing, and plugin architectures.
- **Release Timeline (PLAN.md & PRD.md)**: Formally divided into Strict Alpha (Phases 0–9), Strict Beta (Phases 10–14), and First Stable Release (`v1.0.0` post-Phase 14).

### Fixed

- Eliminated black bar letterboxing for widescreen desktop captures by switching preview canvas aspect ratio to 16:9.
- Dynamic app version resolution in `AboutPane.tsx` from capabilities probe instead of hardcoded string.
- Prevented premature library re-fetch lockup when navigating between studio decks and library grid.

### Verified

- Frontend: `npm run typecheck` (0 errors), `npm run lint` (0 errors, 0 warnings), Vitest (309 passing tests across 35 test files, including 6 end-to-end studio scenarios in `e2eScenarios.test.tsx`).
- Rust backend: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and 137 unit tests passing.

## [0.0.1+alpha.1] - 2026-11-18

Released under tag `v0.0.1-alpha.1` (Tauri bundlers reject `-` in version strings, so app metadata uses the semver-equivalent `+` form).

First buildable alpha. The MVP recording pipeline, UI and local library are implemented and CI-verified. Four installer formats (`.deb`, `.rpm`, `.AppImage`, `.flatpak`) were attached to this release by the tag-triggered release workflow.

### Added

- **Capture**: monitor, window and region source selection through xdg-desktop-portal + PipeWire; real frame consumption, source-loss reporting and live preview stills.
- **Audio**: cpal mic and PipeWire desktop capture, per-channel enable/mute/level, post-gain meters, mix into one AAC track, device-gone handling.
- **Recording controls**: pause/resume with paused time excluded from the encoded timeline, floating HUD (timer, pause/resume, stop, chapter flags), tray quick actions and minimize-to-tray on record.
- **Files**: MKV output, strftime naming pattern, MP4 remux toggle, quality presets, library index with thumbnails, search, sort, detail drawer, soft delete and missing-file states.
- **Settings**: Capture / Audio / Camera / Files / Shortcuts / About / First Run panes with rollback-on-rejection and validation.
- **Camera**: V4L2 viewer, floating PiP with drag/snap/resize/shape controls and optional self-insert compositing.
- **Reliability**: SQLite migration runner, typed errors with human copy, tracing to a local log, finalize-on-quit.
- **UI v2 (2026-11-18)**: DESIGN.md v2.0 contract, burgundy-on-near-black glass palette with complete light mode, minimal-round rectangle geometry, square 1:1 preview in a two-column workspace, one-scroll-per-surface shell, rectangular icon nav and HUD, tokenized motion with reduced-motion support, fixed z-scale.

### Fixed

- Encoder worker rebuilt its own video-only muxer over a two-stream file, breaking every take with audio; the muxer is now opened once at start and shared (task 7.4 root-cause fix).
- Idle frame backlog contaminated short takes; Start now discards the bounded backlog.
- Quiet video starved AAC draining; audio now drains independently of video arrivals.
- Light-mode contrast violations across cards, inputs, toggles and secondary text (task 7.1).
- Duplicate settings pane wrappers/headings and undefined design tokens removed during the UI v2 work.

### Verified

- Rust: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (137 passed / 5 ignored).
- Frontend: `tsc --noEmit`, `eslint src`, Vitest (222 tests), production build.
- Live gates (2026-11-17, measured): portal consent on KDE, pause excluding paused time (5986 ms take, 5 paused ticks), audio A/B in-file (440 Hz mic band −27.7 dB unmuted → −63.7 dB muted, 880 Hz desktop intact), live meters, 3× flag → sqlite `chapter_json` round-trip.
- Perf harness: x264 fallback bounds and 30-take soak with no lifecycle leak; PRD §8 hardware targets remain gated on VAAPI/NVENC completion.

### Known limitations

- VAAPI/NVENC encoder backends are stubs; x264 is the working fallback.
- Installers shipped with this release for all four formats (.deb/.rpm/.AppImage/.flatpak), published without VM install verification (Tier-2); AUR packaging follows.
- AUR PKGBUILD, archived launch screenshots and the ≤60s first-recording metric are open.
- Hardware-path perf targets, no-tray-host compositor behavior, live portal global-shortcut activation, and two rare portal/webcam anomalies remain unresolved — see [release notes](docs/releases/0.0.1-alpha.1.md) and [portal support](docs/portal-support.md).
