# ScreenStudio Pro — Advanced Features Implementation Plan (for AI coding agents)

**Target repo:** `zvirox/screen-studio-pro` · **Baseline:** `e048ec8` (v0.1.0-beta.11, 2026-12-12) · **Plan date:** 2026-12-13
**Goal:** close the feature gap against OBS Studio and Mirillis Action! while keeping SSP's strengths (Wayland-native, crash-safe MP4, light, scriptable).

> **Read this whole file once, then work one task at a time.** Every task has the same shape: *Goal → Seams (real files/functions) → Steps → Settings UI → Verify → Done when.* A task is **not done** until its Verify block has been run and the real output pasted into the delivery report (AGENTS §3.7).

---

## 0. How an agent must use this plan

1. **Pick the next unchecked task in phase order.** Do not start a task whose "Depends on" is unfinished.
2. **Follow AGENTS.md §5 + §5b:** read the governing contract sections, state a short plan (files, contracts touched, verification commands), **wait for the user's OK**, implement the smallest change, verify, report, then **pause** and name the next task.
3. **Contract first.** Any change to behavior, settings, IPC, events, schema or UI must edit the governing file *in the same change*: `PRD.md` → `DESIGN.md` → `ARCHITECTURE.md` → `DATABASE.md` → `API.md`.
4. **Never invent a dependency.** Anything in the *Dependency register* (§4) needs the user's explicit approval (AGENTS §4.2) before `cargo add` / `npm i`. If a task says "no new deps", keep it that way.
5. **Every feature ships OFF-by-default or zero-cost-when-off.** The hot path (capture → encode) must not slow down for users who don't enable the feature. Prove it with the A/B soak in §3 R8.
6. **Evidence rule.** Put commands + real output in `CHANGELOG.md` (Added/Fixed) and, for live gates, in `docs/release-audit.md`. Tick the matching row in `PLAN.md` only after evidence exists.
7. **Stop-and-ask triggers:** a new dependency, a DESIGN change not yet approved, a schema change that can't be additive, a security-sensitive surface (network listener, input device access, secret storage, file paths from the user), or a requirement you cannot verify on this hardware.

### Scope override (user decision, 2026-12-13)
The owner explicitly asked for these features. That overrules PRD non-goals **N1** (scene compositor), **N4** (editor — limited to trim/export tools here), the "no V2 early" rule in **AGENTS §4.8**, and moves PRD **V2–V8 / L2–L5** into scope. **N3** (Linux-only) and **N6** (no cloud/telemetry) stay. Phase 0 records this in the contract files so later tasks are not "conflicts" under AGENTS §6.

---

## 1. Roadmap at a glance

| Phase | Theme | Size | Depends on | Needs user approval for |
|---|---|---|---|---|
| **0** | Scope/contract reconciliation, test harness, capability probes | S | — | — |
| **1** | Video engine: HEVC/AV1, rate control, custom resolution, 24–144 fps | M | 0 | — |
| **2** | Audio engine: filters, real echo-cancel, per-app capture, sync offset, track matrix | L | 0 | (echo-cancel option B dep) |
| **3** | Capture ergonomics: screenshot, countdown/limits/scheduler, drag-to-select region, more hotkeys, cursor visibility | M | 0 | (portal `screenshot` feature) |
| **4** | Post-record tools: trim/cut, GIF/WebP clip, audio extract, library upgrades | M | 3.1 (library kinds) | — |
| **5** | Webcam & overlays: full-fps PiP, PiP controls, chroma key, image/text/timestamp/stats overlays | L | 0 | text-render dep |
| **6** | Streaming: record+stream together, service presets, key vault, multi-destination, SRT, adaptive bitrate | XL | 1, 0 | keyring dep |
| **7** | Cursor intelligence: cursor track, click effects, auto-zoom (Screen Studio style) | XL | 3.5 | input-device access |
| **8** | Scenes & multi-source compositor, transitions, multi-monitor, virtual camera | XXL | 5, 6.1 | DESIGN workspace approval, maybe GPU dep |
| **9** | Automation & polish: profiles, activity triggers, CLI, notifications, disk guards | M | 3, 6 | notification approach |
| **10** | Hardening & GA: compositor matrix, NVENC/AMD qualification, a11y, i18n, security re-audit, packaging | L | all | — |

**Recommended order if time is short:** 0 → 1.2/1.3 → 3.1 → 4.1 → 5.0/5.1 → 6.1/6.2 → 2.1 → 7 → 8. (Highest user impact per effort first; scenes last because they change the architecture.)

---

## 2. Codebase map (where things live)

| Concern | Real location (baseline `e048ec8`) |
|---|---|
| Settings schema, validation, patch merge | `src-tauri/src/settings/mod.rs` (`SECTIONS` const line ~18, structs `Capture`/`Audio`/`Files`/`Shortcuts`/`Remote`, `validate()` ~160, `apply_patch()` ~325); defaults in `settings/defaults.rs` |
| IPC commands | `src-tauri/src/ipc/commands.rs` (contract const `IPC_CONTRACT_VERSION` line ~22); registered in `src-tauri/src/lib.rs` in **two** `generate_handler!` lists (`encode` / `not(encode)`) |
| IPC events / topics | `src-tauri/src/ipc/events.rs`; frontend `src/lib/events.ts` |
| Frontend IPC + state | `src/lib/ipc.ts`, `src/types/ipc.ts` (also holds `IPC_CONTRACT_VERSION`), `src/lib/store.ts` (Zustand) |
| Settings UI | `src/components/settings/SettingsView.tsx` (category tuples `["id","Label",Pane]` ~line 45) + one `*Pane.tsx` per section |
| Shared UI primitives | `src/components/ui/{switch,popover,Button}.tsx`, `src/components/linear/*`; slider pattern = `ModulesPane.tsx` (`type="range"` + `SLIDER_CLASS`) |
| Capture (portal → PipeWire) | `src-tauri/src/capture/portal.rs`, `pipewire.rs`, `mod.rs` (`LiveSource` trait ~line 90, `CaptureHandle` ~146 — currently ONE active source), `camera_v4l2.rs`, `audio.rs`, `denoise.rs`, `module.rs` (C-ABI filter modules) |
| Frame transport | `src-tauri/src/pipeline/mod.rs` — `FrameBus` is a **single-producer/single-consumer** ring (cap 8). A 2nd consumer needs a fan-out + its own bus (see how `vertical_bus` / `pipeline/dual.rs` do it) |
| Recording session | `src-tauri/src/pipeline/session.rs` — `RecordingHandle`, `start_inner()` ~1066, `start_publishing()` ~878, `capture_take()` ~1829 (frame loop), `stop()` ~1593 |
| Frame stages | `pipeline/composite.rs` (`apply_region_crop`, `overlay_camera`), `scaler.rs` (Lanczos), `dual.rs` (9:16), `replay.rs`, `latency.rs`, `drops.rs` |
| Audio pipeline | `pipeline/audio.rs` (plan, tracks, mixing), `ducking.rs`, `loudness.rs` |
| Encoders | `encode/mod.rs` (`Encoder` trait ~90, `Codec` enum ~178 with HEVC/AV1 → encoder-name map, `select_encoder_codec()` ~239 **hard-coded to `"h264"`**), `hw_vaapi.rs`, `hw_nvenc.rs`, `sw_x264.rs`, `sw_aac.rs` |
| Presets | `pipeline/presets.rs` (4 presets: youtube/discord/lossless/smallest; CRF mapped in `x264_options`) |
| Muxing | `pipeline/muxer.rs` + helper process `src-tauri/src/bin/ssp-mux.rs` (length-prefixed JSON over a pipe; also does RTMP/FLV publish) |
| Streaming | `src-tauri/src/broadcast.rs`; exclusivity check in `app_state.rs::reserve_broadcast` (`RecordingHandle::snapshot().is_some()` → "Stop recording before broadcasting") |
| Library / DB | `src-tauri/src/library/store.rs` (`MIGRATIONS` array ~line 21, `PRAGMA user_version`), `src-tauri/sql/0001…0003_*.sql`, thumbs in `library/thumbs.rs`, trash in `util/trash.rs` |
| Automation surface | `starship_bridge.rs` (tool dispatcher shared by UDS + MCP stdio), `remote/{mod,ws}.rs` (opt-in WS, token + Origin checks) |
| Hotkeys / tray | `src-tauri/src/shortcuts.rs`, `tray.rs` |
| Contracts | `PRD.md`, `DESIGN.md` (v7.6), `ARCHITECTURE.md`, `DATABASE.md`, `API.md` (v1.16.0 at baseline), `TESTING.md`, `PLAN.md` |

**Architecture laws you must not break** (ARCHITECTURE/AGENTS): React never touches video frames — previews are **stills** at the documented cadence; no media over IPC; typed `CoreError` everywhere; no raw backend strings in UI; `panic = "abort"` in release ⇒ **no `unwrap`/unchecked indexing/arithmetic overflow on frame or external data**; settings are snapshotted at take start (never read live inside hot loops).

---

## 3. Standard recipes (referenced by every task as R1…R8)

### R1 — Add a setting
1. **Contract:** add the key to PRD §7.5 and API.md §2.6 (settings shape); bump the API **MINOR** (additive). The version lives in three places that must match: `API.md` header, `src-tauri/src/ipc/commands.rs::IPC_CONTRACT_VERSION`, `src/types/ipc.ts::IPC_CONTRACT_VERSION`.
2. **Rust:** add the field to the struct in `settings/mod.rs` (all structs are `camelCase`, `deny_unknown_fields`, `default`); set its default in `settings/defaults.rs` (single source of truth); add range/enum checks in `validate()` returning `settings.invalid_value`. A **new section** also needs: a new field on `Settings`, an entry in the `SECTIONS` array (change the array length), and a default.
3. **Back-compat:** an old TOML without the key must load with the default (write a test that deserializes a pre-change file).
4. **TS:** mirror the type in `src/types/ipc.ts`; add a `setXSettings` action in `lib/store.ts` modeled on `setCaptureSettings`; update test fixtures.
5. **Consume at take start only** (read from the settings snapshot passed to `start_inner`).
6. **UI:** R4. **Tests:** round-trip, validation rejects out-of-range, patch-merge, pane test.

### R2 — Add an IPC command
1. Handler in `ipc/commands.rs`: thin (validate → delegate), typed `CoreError`, `#[tauri::command]`.
2. Register in **both** `generate_handler!` lists in `lib.rs` (encode-only commands go only in the `encode` list). **Never add a second `.invoke_handler()` call** — it *replaces* the first (this broke beta.6; a regression test guards it, keep it green).
3. TS wrapper in `src/lib/ipc.ts`, types in `src/types/ipc.ts`.
4. API.md: command table row + error codes (new codes added to §1); bump MINOR.
5. If automation should reach it, also add a tool in `starship_bridge.rs` (R7).
6. Test in `commands.rs` + frontend `ipc.test.ts`.

### R3 — Add an event
Topic name `domain/verb` (renamed convention in API ≥1.14). Add to `ipc/events.rs`, `src/lib/events.ts` (with `unlisten` on unmount), API §3 table, and the WS `all_topics()` list. State the **rate law** (events/sec) and coalesce in Rust.

### R4 — Add or extend a Settings pane
1. Add `src/components/settings/<Name>Pane.tsx`; register `["id", "Label", Pane]` in `SettingsView.tsx`.
2. Controls: native `<select>` styled like `CapturePane`; `Switch` from `components/ui/switch.tsx`; sliders via the `ModulesPane` pattern (`type="range"`, token classes). **Tokens only** — `npm run check:linear` fails raw colors, blur, translucency, green/teal.
3. Every control needs: `<label htmlFor>`, helper text, disabled state **with a visible reason** when a capability is missing (e.g. "HEVC not supported by this GPU"), loading/empty/error states, keyboard focus ring, `aria-label`s, reduced-motion safety.
4. A **new pane or new screen** is an *additive DESIGN revision* (v7.6 → v7.7 …) that needs the user's approval **before coding** (this is how v6.2 added the Modules pane). Ask with a one-screen mock (ASCII or screenshot) at the start of the phase, not the end.
5. Frontend tests (vitest): renders from a settings fixture, change → store action called with the exact patch, disabled-with-reason state.

### R5 — Add a DB migration
New file `src-tauri/sql/000N_<name>.sql`; append `(N, include_str!(...))` to `MIGRATIONS` in `library/store.rs`; never edit old files; document in `DATABASE.md` §8; keep `updated_at` on mutations; add a test that migrates a v(N-1) fixture. **SQLite cannot alter a `CHECK`** — widening one (e.g. the `container`/`kind` checks) needs a table-rebuild migration (create new → copy → drop → rename) inside the single migration transaction.

### R6 — Add a frame-pipeline stage
1. Read `capture_take()` first and write down the actual stage order (expected: source frame → region crop → modules → camera overlay → scaler → encoder; confirm in code).
2. Implement the stage as a pure function/struct in `pipeline/<name>.rs` taking `&mut Frame` + a small immutable config built once at take start.
3. `if !cfg.enabled { return }` first line ⇒ zero cost when off.
4. Use checked arithmetic; refuse truncated frames with the existing typed error `capture.frame_truncated`; reject odd/zero sizes. No allocation per frame (pre-allocate scratch at take start).
5. Add per-stage timing to the latency meter so regressions are visible.

### R7 — Expose to automation
Add the tool to the shared dispatcher in `starship_bridge.rs` + `tool_definitions` (it serves UDS, MCP-stdio and WS) and document it in API §7. Mutating tools must go through the same `app_state` paths as the UI.

### R8 — Verification gate (run for EVERY task; paste real output)
```bash
# Rust (needs ffmpeg dev libs — see SETUP.md §3.1)
cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test
cargo test --no-default-features
cargo audit            # if installed; CI also runs it
# Frontend (repo root)
npm run check:linear && npm run typecheck && npm run lint && npm test && npm run build
```
**Live gate (per task, on a real desktop session):** build the app (SETUP.md), perform the task's *Verify → live* steps, and record with `ffprobe`/`ffmpeg` evidence. **Perf A/B (for any task touching the frame/audio hot path):** 5-minute 1080p60 take with the feature **OFF** vs **ON**; record dropped-frame %, peak RSS, A/V drift. PRD §8 budgets must hold with the feature **off** (no regression) and be reported with it **on**: drops < 0.5 %, RSS < 150 MB base, drift < 50 ms.

Useful one-liners the tasks reuse:
```bash
ffprobe -v error -show_entries stream=index,codec_type,codec_name,profile,width,height,r_frame_rate,bit_rate -of json FILE
ffprobe -v error -select_streams v:0 -show_entries frame=pict_type,pts_time -of csv=p=0 FILE | awk -F, '$1=="I"{print $2}'   # keyframe times
ffmpeg -v error -i FILE -f null -                    # full decode, must print nothing
ffmpeg -i FILE -af ebur128=peak=true -f null - 2>&1 | tail -12     # loudness / true peak
ffmpeg -i FILE -vf "select=eq(n\,120)" -frames:v 1 frame.png       # grab frame 120 for pixel checks
```
Create (Phase 0.3) `scripts/verify/` helpers so these become one-liners (`assert-codec.sh`, `assert-duration.sh`, `assert-frame-pixel.py`).

---

## 4. Dependency register (every item needs user approval first — AGENTS §4.2)

| Needed by | Candidate | Why | Zero-dep alternative |
|---|---|---|---|
| 2.2 Echo cancel (option B) | `webrtc-audio-processing` | In-process AEC | **Option A (preferred):** load PipeWire's `libpipewire-module-echo-cancel` — no crate |
| 3.1 Screenshot via portal | enable existing `ashpd` feature `screenshot` | Compositor-native area/window picker | Grab a frame from the live source bus (no dep) |
| 5.4 Text overlays | `ab_glyph` or `fontdue` (pure Rust) + bundle Inter (OFL) | Rasterize text | ffmpeg `drawtext` filter (needs libfreetype in the user's ffmpeg — fragile) |
| 6.3 Stream-key vault | `oo7` or `keyring` (Secret Service) | Opt-in "remember key" | Session-only keys (current behavior) |
| 7.1 Click events | `evdev` (+ user in `input` group) or libei via portal | Wayland has no global click API | Cursor-motion-only effects (no clicks) |
| 8.3 GPU compositor (only if CPU path misses budget) | `wgpu` | Many-source 4K | CPU compositor first (no dep) |
| 8.8 Virtual camera | `v4l2r` (already an optional dep) or `v4l` | Write to v4l2loopback | — |
| 10.x i18n | `react-i18next` or a ~50-line in-house lookup | Localization | In-house JSON lookup |
| 9.4 Notifications | portal `org.freedesktop.portal.Notification` via `ashpd` feature, or `tauri-plugin-notification` (currently unused crate/pkg in repo!) | Alerts | In-app toasts only |

Already available (no approval needed): `image` (PNG/JPEG/WebP/GIF decode+encode), `ffmpeg-next` (all codecs/filters the user's ffmpeg has), `pipewire`, `ashpd`, `rusqlite`, `libloading`, `sha2`, `nnnoiseless`, `@dnd-kit/*`, `framer-motion`.

---

# PHASE 0 — Reconcile scope, build the test harness (do this first)

### Task 0.1 — Record the scope decision in the contract files
**Goal:** later tasks are legal under AGENTS §6.
**Steps**
1. `PRD.md`: move V2–V8 and L2–L5 into a new "Advanced (A-series)" feature table with IDs **A1…A30** (use the task numbers below as IDs, e.g. *A1.1 Codec selector*). Amend **N1** ("scene compositor" → in scope, Phase 8) and **N4** ("editor" → only trim/export/clip tools). Keep **N3**, **N6**.
2. `AGENTS.md` §1 (project summary), §4.8 ("no V2 early" → "V2+ features are allowed only as scheduled tasks in `ADVANCED-PLAN.md`").
3. Save this plan as `ADVANCED-PLAN.md` at repo root; add "Phase 17 — Advanced" to `PLAN.md` that links to it and mirrors each task as an unchecked row.
4. `DESIGN.md`: add a short "Advanced surfaces" note listing the panes/screens this plan will add (Video, Overlays, Streaming, Cursor, Screenshots, Schedule, Export, Scenes) — each still needs its own approval before coding (R4).
**Verify:** `git diff --stat` shows docs only; `npm test` (contract-parity tests) still green; a reviewer can read PRD → PLAN → this file with no contradiction.
**Done when:** no contract file still says these features are non-goals.

### Task 0.2 — Capability probes (so the UI can disable what the machine can't do)
**Goal:** one place that says what this machine supports.
**Seams:** `system_capabilities` in `ipc/commands.rs` (`probe_capabilities`), `encode/mod.rs` (`find_by_name`).
**Steps**
1. Extend the capabilities reply (additive, API MINOR): `codecs: { h264, hevc, av1 }` × backend availability (probe `h264_vaapi`, `hevc_vaapi`, `av1_vaapi`, `*_nvenc`, `libx264`, optionally `libx265`/`libsvtav1`), `protocols: { rtmp, rtmps, srt }` (check `avformat` protocol list), `virtualCamera` (v4l2loopback device present?), `echoCancelModule` (PipeWire module installed?), `inputAccess` (read access to `/dev/input/event*`?), `secretService` (D-Bus name present?), `maxFps` hint per monitor if the portal reports it.
2. Mirror in `src/types/ipc.ts`; expose in the store as `capabilities`.
3. Each later task's UI reads these flags to disable controls **with a reason string**.
**Verify:** unit tests with fake probes; on the dev machine print the JSON and confirm values against `vainfo`, `ffmpeg -encoders | grep -E 'hevc|av1'`, `ffmpeg -protocols | grep srt`, `lsmod | grep v4l2loopback`.
**Done when:** the capabilities JSON matches the shell tools on two machines (Intel + NVIDIA if available).

### Task 0.3 — Deterministic test source + verification helpers
**Goal:** pipeline tests that don't need a real compositor.
**Steps**
1. Add a `SyntheticSource` implementing `LiveSource` (`capture/mod.rs`) that emits BGRA frames: moving gradient + frame counter burned in + a known-colour square at a known position. Feature-gate under `#[cfg(test)]` and a hidden `SSP_SYNTHETIC_SOURCE=1` dev env var so live gates can run headless.
2. `scripts/verify/`: `assert-codec.sh FILE v:hevc`, `assert-duration.sh FILE SECONDS TOL`, `assert-frame-pixel.py FILE FRAME X Y R G B TOL` (uses ffmpeg to extract a frame, Pillow-free: compare via `ffmpeg -vf crop` + raw bytes), `assert-keyframes.sh FILE INTERVAL_S`.
3. A golden-frame helper for Rust tests: compare a rendered `Frame` against a stored PNG with a per-channel tolerance and print a diff image on failure.
**Verify:** `cargo test synthetic` green; run the helper scripts on a known good MP4 and on a deliberately wrong expectation (must fail).
**Done when:** a feature test can be written in ~10 lines using the synthetic source and the helpers.

### Task 0.4 — Perf baseline and regression gate
**Steps:** script `scripts/verify/soak.sh MINUTES [env…]` that starts a take via the bridge (`ssp.capture.start_recording`), samples `recording/stats` (drops, RSS, fps) and reports a one-line verdict vs PRD §8. Run it now (feature-free baseline) and store the numbers in `docs/release-audit.md` §Baseline-Advanced.
**Verify:** baseline run prints PASS on the Intel/VAAPI reference host (the beta.9 report: 0.000 % steady drops, ~10.7 ms drift, ~148 MiB RSS).
**Done when:** every later task can quote "baseline vs feature-on" from one command.

---

# PHASE 1 — Video engine

### Task 1.1 — Codec selector (H.264 / HEVC / AV1)
**Goal:** users can record HEVC or AV1 on hardware that supports it.
**Seams:** `encode/mod.rs` — `Codec` enum (`hw_encoder()` already maps `hevc_vaapi/av1_vaapi/hevc_nvenc/av1_nvenc`), `select_encoder_codec()` (line ~239 currently hard-codes `"h264"`), `hw_vaapi.rs`/`hw_nvenc.rs` (only probe `h264_*` today), `pipeline/session.rs::start_inner`, `bin/ssp-mux.rs` (`StreamSpec` already carries `codec_id`, `codec_tag`, `extradata`, so the mux hop is codec-agnostic).
**Steps**
1. **Setting (R1):** `capture.codec: "h264"|"hevc"|"av1"` default `"h264"`. Validate against capabilities (0.2); if unavailable on the chosen backend return typed `encode.codec_unavailable` — **never silently fall back** (the existing test `hevc_on_software_x264_is_unavailable_not_silent_h264` must stay green).
2. Pass the codec from the settings snapshot into `select_encoder_codec` in `start_inner`.
3. Generalize the backend probes: `hw_vaapi.rs`/`hw_nvenc.rs` should expose `supports(codec)`; set the right profile/level (`main`/`main10` for HEVC 8-bit use `main`; AV1 `main`) and rate-control options per codec.
4. Muxer: MP4 + HEVC needs `codec_tag = hvc1` (QuickTime/Safari compat) and AV1 needs the `av1C` box (libavformat does it when extradata is set); MKV accepts all. Add a **container × codec matrix** in `validate()`: MP4 ⇢ h264/hevc/av1; MKV ⇢ all; WebM ⇢ **av1 only and requires an Opus audio encoder** (today audio is AAC only, `sw_aac.rs`) — either add `sw_opus.rs` (libopus via ffmpeg) or **remove WebM from the UI** until it exists. Do not ship a combination that fails at stop time.
5. **Broadcast stays H.264** (FLV/RTMP) — `start_publishing` must force `h264` regardless of the setting.
6. Dual output (9:16) and replay use the same codec; verify replay clip mux works for HEVC (`pipeline/replay.rs` packet rebasing is codec-agnostic but test it).
**Settings UI (new "Video" pane, R4 — DESIGN approval first):**

| Control | Key | Default | Notes |
|---|---|---|---|
| Codec (select: H.264 / HEVC / AV1) | `capture.codec` | `h264` | options disabled with reason from capabilities, e.g. "AV1 needs Intel Arc / RDNA3 / RTX 40" |
| Container (moved here from Files, keep both in sync) | `files.container` | `mp4` | invalid combos disabled with reason |

**Verify**
- Unit: matrix tests (every codec×container×backend → ok/err as designed); `select_encoder_codec` table test.
- Live (per backend you own): record 20 s each of h264/hevc/av1 → `scripts/verify/assert-codec.sh out.mp4 v:hevc`; `ffmpeg -v error -i out.mp4 -f null -` prints nothing; open in `mpv` and seek to 25/50/75/95 %.
- MP4 HEVC tag: `ffprobe -show_entries stream=codec_tag_string` → `hvc1`.
- Negative: pick AV1 on a GPU without it → UI shows the reason, IPC returns `encode.codec_unavailable`, no file is created.
- Perf A/B per codec at 1080p60 (§3 R8).
**Done when:** all three codecs record, finalize, seek and play on every backend that supports them, and unsupported combos fail loudly before recording starts.

### Task 1.2 — Rate control and advanced encoder options
**Goal:** custom bitrate/quality instead of only 4 presets.
**Seams:** `pipeline/presets.rs` (`x264_options`, `output_size`), `encode/sw_x264.rs`, `hw_vaapi.rs`, `hw_nvenc.rs`.
**Steps**
1. **Settings (R1):** `capture.rateControl: "preset"|"cbr"|"vbr"|"cqp"` (default `"preset"` = today's behaviour exactly), `bitrateKbps` (500–200000), `maxBitrateKbps`, `quality` (CRF/QP 10–51; meaning depends on backend), `keyframeIntervalSec` (1–10, default 2), `bFrames` (0–4), `encoderPreset` (`speed|balanced|quality`, mapped per backend: x264 `veryfast|medium|slow`, NVENC `p2|p4|p6`, VAAPI quality level).
2. Map to each backend: x264 (`crf` / `b` + `maxrate` + `bufsize`), VAAPI (`rc_mode` CQP/CBR/VBR + `global_quality`/`b`), NVENC (`rc` cbr/vbr/constqp + `cq` + `preset` + `tune`). Compute `bufsize = 2 × bitrate` for CBR; set `gop = fps × keyframeIntervalSec`.
3. Presets remain the default path; "Custom" appears as an extra option in the preset dropdown and reveals the advanced block.
4. Validate combinations (CBR requires bitrate; CQP ignores bitrate) and return `settings.invalid_value` with a human message.
**Settings UI (Video pane → "Quality" group + collapsed "Advanced"):** Rate control (select), Bitrate (number+slider, shown for cbr/vbr), Max bitrate, Quality (slider, shown for cqp), Keyframe interval (select 1/2/4/5/10 s), B-frames (select), Encoder speed (select). Each shows an inline estimate: "≈ N GB per hour" computed from bitrate.
**Verify**
- Unit: option-mapping tables per backend.
- Live: 60 s synthetic take at CBR 8000 kbps → `ffprobe` bit_rate within ±15 % of 8 Mbps; CQP at two qualities → file sizes differ in the right direction; keyframes every `keyframeIntervalSec` (`assert-keyframes.sh out.mp4 2`).
- Regression: with `rateControl=preset` the produced stream is byte-for-byte the same options as before (assert via logged encoder opts).
**Done when:** each rate-control mode behaves per its definition on x264 and at least one HW backend.

### Task 1.3 — Output resolution and frame rate (24–144 fps)
**Goal:** replace the fixed 30/60 and preset-height-only logic.
**Seams:** `settings/mod.rs:163` (`[30, 60]` check), `presets.rs::output_size`, `pipeline/scaler.rs`, `capture/portal.rs`/`pipewire.rs` (stream format negotiation).
**Steps**
1. Settings: `capture.frameRate` allow `24, 30, 48, 60, 72, 90, 120, 144`; `capture.outputHeight: 0|480|720|900|1080|1440|2160` (`0` = native / preset decides).
2. Negotiate the PipeWire stream max-framerate to ≥ requested; read back the **actual** delivered rate and report it in `source_select` capabilities. If delivered < requested, show a hint and (opt-in) duplicate frames to hold constant fps; never silently record a variable frame rate without saying so.
3. Scaler: downscale with the existing Lanczos path; **never upscale** unless the user picks a larger height (then allow with a warning). Keep aspect (even dimensions only).
4. Encoders: confirm 120/144 fps support (VAAPI level limits; NVENC fine); enforce level so players decode it.
**Settings UI:** Frame rate (select, options disabled above the monitor's rate with reason), Output resolution (select: Native, 4K, 1440p, 1080p, 900p, 720p, 480p).
**Verify**
- Unit: `output_size` table (odd sizes, portrait, ultra-wide, no upscale).
- Live: 120 fps take for 30 s: `ffprobe r_frame_rate=120/1`; `ffprobe -count_frames` frame count within ±1 % of duration×120; 0 steady drops at 1080p on the reference GPU (PRD §8) or a documented lower limit.
- A/V drift test over 10 min at 120 fps < 50 ms.
**Done when:** chosen fps/resolution are exactly what `ffprobe` reports, or the UI explained why not.

---

# PHASE 2 — Audio engine

### Task 2.1 — Per-source filter chain (gate, compressor, limiter, EQ)
**Goal:** OBS-style mic/desktop processing, pure Rust, no deps.
**Seams:** `capture/audio.rs` (denoise currently sits here), `pipeline/audio.rs` (per-channel path + mixing), `pipeline/ducking.rs`, `pipeline/loudness.rs`.
**Steps**
1. New `pipeline/filters.rs`: biquad (RBJ cookbook) for EQ, envelope follower for gate/compressor, brickwall lookahead-free limiter. All operate on interleaved `f32`, no allocation in `process()`, denormal-safe (add DC offset / flush-to-zero), NaN-safe (`is_finite` guard → pass-through).
2. Order per source: **gain → denoise (mic) → gate → EQ → compressor → limiter → mute/level**. Keep ducking and loudness metering **after** the mix, unchanged.
3. Build the chain once per take from the settings snapshot; bypass entirely when all filters are off.
4. Settings (R1) under `audio.filters.mic` and `audio.filters.desktop`: `gate{enabled,thresholdDb,attackMs,releaseMs,holdMs}`, `compressor{enabled,thresholdDb,ratio,attackMs,releaseMs,makeupDb}`, `limiter{enabled,ceilingDb}`, `eq{enabled,lowDb,midDb,highDb,midHz}`.
5. Meters: reuse `recording/meters` (post-filter level); add gain-reduction readout to the stats event only if cheap (optional).
**Settings UI (Audio pane → "Filters" accordion per source):** each filter has an on/off Switch and sliders with units (dB/ms/ratio) and a reset-to-default button; defaults all off. Live meter strip next to the sliders (reuse `AudioStrip`).
**Verify**
- Unit (synthetic signals): gate attenuates a −50 dBFS tone ≥ 30 dB and passes −10 dBFS within 0.5 dB; compressor with ratio 4:1 above −20 dB reduces a +10 dB step to ~+2.5 dB within tolerance after the attack time; limiter never exceeds ceiling (max |sample| ≤ 10^(ceil/20)); EQ ±6 dB boost measured by FFT bin within 1 dB; chain passes silence unchanged; NaN/Inf input → finite output.
- Live: PipeWire null-sink loopback (`pactl load-module module-null-sink sink_name=ssp_test`), play a 1 kHz tone + a −50 dB noise floor with `ffplay`/`pw-play`, record with the filter on/off, compare `ffmpeg -af astats` (RMS of silence segments).
- Perf: chain ON for both sources adds < 1 % CPU of one core (measure `recording/stats`).
**Done when:** each filter measurably does its job and costs ~nothing when off.

### Task 2.2 — Real echo cancellation (the toggle exists but does nothing today)
**Goal:** `audio.echoCancel` actually cancels speaker→mic echo, or the control is removed.
**Seams:** `settings/mod.rs::Audio.echo_cancel` (no consumer in code today), `capture/audio.rs` (native PipeWire mic capture).
**Steps**
1. **Option A (preferred, no deps):** use PipeWire's built-in `libpipewire-module-echo-cancel` (WebRTC AEC inside PipeWire). At take start, if `echoCancel` is on and the module exists (capability `echoCancelModule`), load it via the PipeWire context and capture the module's virtual source (`ssp-echo-cancel-source`) instead of the raw mic; unload at take end. If the module is missing, return a typed warning and record the raw mic.
2. **Option B (ask first):** `webrtc-audio-processing` crate, feeding the desktop mix as the far-end reference inside `pipeline/audio.rs`.
3. Never leave the toggle as a no-op: if neither path is available, disable it in the UI with the reason.
**Settings UI:** existing Echo cancel Switch gains a status line ("Active — PipeWire AEC" / "Unavailable: module not installed — install `pipewire-module-echo-cancel`").
**Verify**
- Synthetic perfect-echo test: route the desktop monitor into the mic with a null-sink loopback; play a 1 kHz tone for 10 s; record with AEC off vs on; the tone level in the mic track must drop ≥ 20 dB (`ffmpeg … astats` or FFT at 1 kHz).
- Speech test (manual): talk over speakers; listen A/B.
- Module lifecycle: after stop, `pw-cli ls Node | grep echo` shows no leftover node; repeat 5 takes with no leak.
**Done when:** measured attenuation ≥ 20 dB and no leaked PipeWire nodes.

### Task 2.3 — Per-application audio capture
**Goal:** record one app's audio (e.g., only the game or only the browser).
**Seams:** `capture/audio.rs` (desktop capture follows the default sink), `settings::AudioChannelMap` (`source_id` is `"mic"|"desktop"` only), `ipc` `audio_list_devices`.
**Steps**
1. Proof of concept first in a throwaway test: `pw-record --target <node.name|serial> out.wav` captures an application's playback stream; replicate with a `pipewire` stream using `target.object` = the app node's serial.
2. New command `audio_list_apps` → `[{nodeSerial, appName, mediaName, iconName?, active}]` (event `audio/apps-changed` on hotplug, ≤ 1 Hz).
3. Extend `AudioChannelMap.source_id` to allow `app:<node.name>`; validation accepts only nodes currently listed *or* previously saved (missing app ⇒ silent track + warning, never a failed take).
4. Capture each selected app as its own PipeWire stream and feed it into the same mixing/track code as desktop.
5. "Exclude from desktop mix" option (apps captured separately don't double up): implement by subtracting is complex — instead capture the desktop mix as before and tell the user to assign tracks; document the double-counting caveat (OBS has the same).
**Settings UI (Audio pane → "Application sources"):** live list of apps playing audio with: Switch (capture), level slider, track selector (1–6), meter. Empty state: "Nothing is playing audio right now."
**Verify**
- Unit: `AudioChannelMap` validation matrix; missing-app handling.
- Live: play a 440 Hz tone from app A and 880 Hz from app B (`pw-play` with different `--media-name`); capture only A → FFT of the track shows 440 Hz and **not** 880 Hz (> 40 dB apart); capture both on separate tracks → each track isolated; kill A mid-take → take continues with silence on A's track.
**Done when:** isolation ≥ 40 dB and no crash on app exit.

### Task 2.4 — Track matrix, sync offset, audio-only mode
**Steps**
1. Raise tracks to **6**; UI matrix (rows = sources, columns = tracks) writing `capture.audioTracks`.
2. Per-source `syncOffsetMs` (−500…+2000) implemented as a delay line in `pipeline/audio.rs` (negative = advance by dropping the pre-roll; document limits).
3. `files.audioOnly` mode: record only audio to `m4a`/`flac`/`wav` (skip video capture entirely); library row kind `recording` with `width/height NULL` (schema already allows NULL).
**Settings UI:** Audio pane → "Tracks" matrix; per-source "Sync offset" number input (ms) with a "test tone" helper text; Files pane → "Audio-only recording" Switch + format select.
**Verify:** `ffprobe` shows N audio streams mapped as configured; offset test with a synthetic pulse train and a video flash (burned-in by the synthetic source): measured A/V offset equals the configured offset ±10 ms; audio-only file has no video stream and decodes cleanly.
**Done when:** the matrix drives the muxer exactly and offsets are measurable.

---

# PHASE 3 — Capture ergonomics

### Task 3.1 — Screenshots (PRD V4)
**Goal:** full/window/region screenshots with a hotkey, saved to the library.
**Seams:** `capture/preview.rs` + `source_preview` (stills already exist), `library/store.rs` (`kind` column), `sql/0001` (`kind IN ('recording','screenshot','stream_marker')` and **`container CHECK IN ('mkv','mp4','webm')`**), `library/thumbs.rs`.
**Steps**
1. **Migration (R5, table rebuild):** widen `container` CHECK to include `png|jpg|webp`; allow `duration_ms = 0`, `fps NULL` for screenshots; keep `kind='screenshot'`. Update `DATABASE.md`. Test migrating a populated v3 DB.
2. Command `screenshot_take { mode: "source"|"region"|"window", delayMs? }` (R2). Implementation: grab the newest full-resolution frame from the active source bus/preview path (no recording session needed); apply region crop if set; encode with `image` crate (PNG/JPEG/WebP) off the capture thread; write atomically (`.tmp` then rename); insert a library row; generate a thumbnail; emit `library/updated`.
3. If no source is selected: start the portal picker flow used by `source_select`, then capture.
4. Optional (ask first) alternative for compositor-native area/window pickers: ashpd `screenshot` feature.
5. Hotkey action `screenshot` (3.4) and a button on the HUD/Dashboard.
**Settings UI (new "Screenshots" pane):**

| Control | Key | Default |
|---|---|---|
| Format (PNG/JPEG/WebP) | `screenshots.format` | `png` |
| Quality (JPEG/WebP, 1–100) | `screenshots.quality` | `90` |
| Folder | `screenshots.dir` | `<Pictures>/ScreenStudio` |
| Naming pattern | `screenshots.namingPattern` | `shot-%Y-%m-%d-%H%M%S` |
| Include cursor | `screenshots.includeCursor` | `true` |
| Delay (0/3/5/10 s) | `screenshots.delaySec` | `0` |
| After capture (toast / reveal / nothing) | `screenshots.afterAction` | `toast` |

**Verify:** unit — path-template expansion, atomic write, crop math; synthetic source golden PNG compare (`assert-frame-pixel.py`) at the marker square; live — file decodes (`ffmpeg -v error -i shot.png -f null -`), dimensions equal the source (or region), cursor toggle changes pixels around the cursor, library shows the item with the right `kind`, hotkey works while recording **without** a frame drop spike (> 2 consecutive drops fails).
**Done when:** screenshots are pixel-exact to the source and never disturb an active take.

### Task 3.2 — Countdown, limits, and scheduled recording
**Seams:** `app_state.rs` (start flow), HUD (`huds/HudBar.tsx`), `capture/portal.rs` (**uses `PersistMode::Application` — in-process only; no restore token is saved to disk**, so a fresh boot always re-consents).
**Steps**
1. **Countdown:** `capture.countdownSec` ∈ {0,3,5,10}. Backend emits `recording/countdown {remaining}` (1 Hz) then starts; frontend shows a big numeral in the HUD (no blur/translucency); cancel by Stop/Esc.
2. **Limits:** `capture.maxDurationMin` (0 = off) and `capture.maxSizeMb` (0 = off) → graceful stop with a toast "Stopped: reached limit". (Auto-split already exists — this is stop, not split.)
3. **Scheduler:** `schedule: [{id, enabled, startAt (local time), repeat: none|daily|weekdays|weekly, durationMin, sourceRef}]`. Because Wayland needs user consent per capture session, persist the portal **restore token** to disk (change `PersistMode::Application` → `ExplicitlyRevoked` and store the token in a 0600 file under the data dir, keyed by source). Scheduled start with no valid token ⇒ send a notification and a HUD prompt instead of failing silently. *Security review item (Phase 10):* a stored token lets the app start capturing without a prompt — keep the scheduler **opt-in**, show an always-visible indicator while capturing, and add a "Revoke saved sources" button.
**Settings UI:** Capture pane → "Start & stop" group (Countdown select, Max duration number, Max size number); new "Schedule" pane — list of schedules (add/edit/delete), per-row Switch, "Saved sources" list with Revoke.
**Verify:** countdown fires start within ±100 ms of 0 (log timestamps); limit stop at duration ±1 s with a clean, seekable MP4; size limit stops within one GOP of the cap; schedule — set a job 2 min ahead, app idle: capture starts, runs `durationMin`, ends, file valid; reboot test: token survives restart (live gate); revoked token ⇒ notification instead of capture; verify token file mode `0600` (`stat -c %a`).
**Done when:** a scheduled recording completes unattended on KDE and a revoked/missing token fails safe.

### Task 3.3 — Drag-to-select region on the preview
**Goal:** PRD M3 visual selection (today: numeric inputs only).
**Seams:** `chrome/MonitorView.tsx`, `record/SourceDeck.tsx`, `source_region_set/clear` (normalized rect), `CaptureHandle::set_region_rect`.
**Steps:** pointer-event rectangle on the preview still with 8 resize handles, move-by-drag, aspect lock (16:9 / 4:3 / 1:1 / free) via modifier, snap to even pixels, arrow-key nudge (1 px, Shift = 10 px) for keyboard users, live numeric fields stay in sync, Esc cancels, `Enter` applies. Convert preview-space → source-space using the reported geometry (account for letterboxing). Debounce `source_region_set` to ≤ 10 calls/s.
**Settings UI:** none beyond Capture → "Region" group: Aspect lock default (select), "Remember last region" Switch (`capture.rememberRegion`).
**Verify:** vitest pointer-event tests (drag, resize, clamp, aspect lock, keyboard nudge); live — draw a region, record 5 s, `ffprobe` width/height == selected size (even-rounded) and a corner pixel check against the known synthetic marker.
**Done when:** dragged rectangle ≡ recorded crop to the pixel.

### Task 3.4 — More hotkeys and tray actions
**Seams:** `shortcuts.rs`, `ipc::shortcuts_apply`, `settings::Shortcuts` (3 fixed fields), `ShortcutsPane.tsx`, `tray.rs`.
**Steps:** generalize to `shortcuts.bindings: { action → combo }` while still reading the three legacy keys (migrate on load); actions: `toggle_record, pause, stop, flag_chapter, save_replay, screenshot, toggle_mic_mute, toggle_desktop_mute, toggle_camera, toggle_stream, next_scene, prev_scene (Phase 8)`. Each action routes through `app_state` like the tray. Show conflicts and portal "denied" results inline. Add the same actions to the tray menu.
**Settings UI:** ShortcutsPane becomes an action table (Action | Current binding | "Record shortcut" key-capture button | Reset), with granted/denied badges from the portal reply.
**Verify:** unit — legacy-settings migration; mocked `Activated` for every action calls the right `app_state` function; live (KDE + one more compositor) — press each shortcut, observe the effect; denied binding shows the badge.
**Done when:** every listed action works from hotkey and tray.

### Task 3.5 — Cursor visibility option
**Steps:** `capture.cursor: "embedded"|"hidden"` (portal `CursorMode::Hidden` when selected; existing `Embedded` otherwise). `"metadata"` is reserved for Phase 7. Reflect in `source_select` capabilities.
**Settings UI:** Capture pane → "Cursor" select (Show / Hide).
**Verify:** record 5 s with a moving cursor in each mode; extract frames at the cursor's known position (synthetic or `xdotool`/`ydotool` move) and assert the cursor pixels are present/absent.
**Done when:** hide/show is honoured on at least KDE and one wlroots compositor.

---

# PHASE 4 — Post-record tools (replace "no editor" with a minimal, safe export suite)

### Task 4.1 — Trim / cut
**Goal:** remove dead air at the start/end (and optionally cut the middle) without leaving SSP.
**Seams:** `library/store.rs`, `library/thumbs.rs`, `ipc/commands.rs` (`library_*`), `bin/ssp-mux.rs` (reuse for remux), `ffmpeg-next` (already linked).
**Rules:** no video playback in the webview (architecture law); scrubbing uses **backend-generated stills**; the original file is never modified.
**Steps**
1. **Backend:** `export_trim { recordingId, ranges: [{startMs,endMs}], mode: "lossless"|"reencode", outputName? }` (R2) returns a job id; progress via event `export/progress {jobId, pct}`; completion `export/done {jobId, recordingId}` / `export/failed {jobId, error}` (R3). Cancel: `export_cancel { jobId }` (must delete the partial `.tmp`).
2. **Lossless mode:** demux → cut on the nearest **preceding** keyframe → stream-copy → remux. Report the *actual* start/end back (it may differ from requested by up to a GOP); for multiple ranges write a concat of the cut segments.
3. **Re-encode mode:** decode → encode with the same backend/codec/settings as the source (read from the DB row or ffprobe) so frame-exact cuts are possible.
4. Output is a **new** library row (`kind=recording`, `parent_id` — add via migration 0005, nullable) with a `-trim` suffix; atomic rename; the thumbnail is regenerated.
5. **Scrub UI data:** `library_filmstrip { recordingId, count }` → N JPEG stills at even intervals (cached under the thumbs dir, max 24); `library_still_at { recordingId, tMs }` for the handle being dragged (rate-limit 10/s). Stills are returned as small files/paths, never video over IPC.
6. **Frontend:** Library detail → "Trim" mode: filmstrip + two draggable handles (+ keyboard: `[`/`]` set in/out, arrow keys ±1 frame/±1 s), range list for multi-cut, mode toggle, estimated size, Run/Cancel with progress (use existing Progress pattern; no new colours).
**Settings UI (new "Export" pane):**

| Control | Key | Default |
|---|---|---|
| Default trim mode (Lossless/Re-encode) | `export.trimMode` | `lossless` |
| Output folder (same as source / custom) | `export.dir` | same |
| Name suffix | `export.suffix` | `-trim` |
| Keep original after trim | `export.keepOriginal` | `true` |
| Hardware encode for re-encode | `export.hwEncode` | `true` |

**Verify**
- Unit: range normalization (overlap, order, clamp), keyframe snapping, job cancel cleans temp.
- Live (use a 60 s take with burned-in frame counter from the synthetic source): lossless trim 10–20 s → output duration 10 s ± 1 GOP (`assert-duration.sh`), first decoded frame counter matches the reported actual start; re-encode trim is frame-exact (±1 frame); original file checksum unchanged (`sha256sum` before/after); cancel mid-way leaves no partial file; trimming a file that is *still recording* is refused with a typed error.
- Audio stays in sync after the cut (burned-in flash vs. pulse offset < 20 ms).
**Done when:** the output plays in `mpv`, durations match, and the original is untouched.

### Task 4.2 — Clip to GIF / WebP / short MP4
**Steps:** reuse the 4.1 job runner; `export_clip { recordingId, range, format: "gif"|"webp"|"mp4", fps, width, loop }`; GIF via a two-pass palette (`palettegen`/`paletteuse` through libavfilter) to avoid banding; WebP via the ffmpeg `libwebp_anim` encoder if present (check capability; hide option otherwise); hard cap: ≤ 30 s and ≤ 50 MB estimated (refuse with a typed error before starting).
**Settings UI (Export pane → "Clips"):** default format, fps (5–30), max width (240–1280), loop (Switch), "Optimize palette" (Switch).
**Verify:** `ffprobe` dims/fps/frames match; file size < estimate cap; GIF loop flag via `ffprobe -show_entries format_tags` or by header byte check; visual spot check of 3 frames vs. source.
**Done when:** a 10 s clip produces a valid animated file under the size cap.

### Task 4.3 — Extract audio
**Steps:** `export_audio { recordingId, track, format: "m4a"|"flac"|"wav"|"opus" }` (stream-copy for m4a/AAC; transcode otherwise); multiple tracks → one file per track option.
**Settings UI:** Export pane → "Audio extraction" format select, "Split tracks" Switch.
**Verify:** `ffprobe` codec/duration; checksum of PCM vs. `ffmpeg -i in -map 0:a:N -f md5 -` for flac/wav round-trip; no video stream in output.
**Done when:** extracted audio equals the source track.

### Task 4.4 — Library upgrades
**Seams:** `library/store.rs`, `LibraryView.tsx`, `ui_prefs` table.
**Steps:** migration **0005** adds `title TEXT`, `favorite INTEGER DEFAULT 0`, `tags TEXT` (JSON array, validated ≤ 16 tags × 32 chars), `parent_id`; indexes for title/tag search; commands `library_update {id, title?, favorite?, tags?}`, `library_search {query, kind?, tag?, favoriteOnly?, sort}`, `library_bulk_delete {ids[]}` (uses the existing **trash** path — never `remove_file`), `library_storage_summary` (bytes by kind/month; free space on the target volume).
**UI:** search box (debounced 200 ms), filter chips, sort select, multi-select with bulk actions, rename inline, storage bar (existing token colours only).
**Settings UI (Files pane → "Library"):** Default sort (select), "Auto-clean recordings older than N days" (number, 0 = off; moves to trash, never hard-deletes; show a confirmation preview of what would be removed), "Show file sizes" (Switch).
**Verify:** migration test from a populated v4 DB; search unit tests (case/diacritics/tag); bulk delete of 3 items moves files to the trash and removes rows (check `~/.local/share/Trash/files`); auto-clean dry-run lists exactly the older-than-N items.
**Done when:** rename/tag/favorite persist across restart and nothing is permanently deleted.

---

# PHASE 5 — Webcam & overlays

> **Context (code-verified):** camera frames reach the compositor through a `PreviewMailbox` gated to **≤ 8 fps**, and the PiP is composited by `overlay_camera(source, camera, x, y, pip_w, pip_h, shape)` after region crop/modules. So today's recorded webcam is ~8 fps and the fixed `camera_self_insert` PiP is bottom-right, margin 24, 240 px, circle. The Camera pane in Settings is a stub.

### Task 5.0 — Full-rate camera path for recording
**Goal:** webcam in the recording at the camera's native fps (30), not 8.
**Seams:** `camera/*` (V4L2/PipeWire capture), `pipeline/session.rs::capture_take` (camera overlay stage), `pipeline/mod.rs::FrameBus` (SPSC ring, capacity 8).
**Steps**
1. Add a **dedicated camera latest-frame slot** (separate from the preview mailbox): a single-slot `ArcSwap`/mutex-guarded `Option<Arc<CameraFrame>>` written by the camera thread at full rate, read by `capture_take` each tick (take latest; no queue, no blocking, no allocation per frame beyond the frame itself).
2. Keep the preview mailbox 8 fps cap for the UI only.
3. `capture_take` reads the slot; if the frame is stale > 250 ms, hold the last frame (and set a stat counter `cameraStale`).
4. Preserve all laws: no unwrap, bounded work, settings snapshotted at take start.
**Settings UI:** Camera pane → "Frame rate" (select: Auto / 15 / 30 / 60 — maps to the V4L2 format negotiation), "Resolution" (select from device-reported modes).
**Verify**
- Unit: slot semantics (latest wins, stale detection).
- Live: point the camera at a stopwatch/phone clock; record 20 s; extract the PiP region and count **distinct** frames (`ffmpeg -vf crop=…,mpdecimate`) ≥ 25 fps equivalent (vs ≈ 8 before the fix).
- Perf A/B: record with camera on at 1080p60: drop % and RSS within PRD §8.
**Done when:** measured PiP update rate ≥ 25 fps with no regression in drops/RSS.

### Task 5.1 — Full PiP controls (fill in the Camera pane)
**Goal:** place/size/shape/style the webcam; settings are the single source of truth (replace the hard-coded `camera_self_insert` geometry).
**Seams:** `pipeline/composite.rs` (`overlay_camera`, `PipShape`), `camera_*` IPC, `CameraPane.tsx` (stub), `PipOverlay` (UI preview).
**Steps**
1. **Settings (R1):** `camera.pip: { enabled, anchor: tl|tr|bl|br|custom, x, y (normalized 0–1 of output), sizePct (5–60 of output width), shape: circle|rounded|square, cornerRadiusPct, borderWidthPx (0–12), borderColorToken, shadow (bool), mirror (bool), cropZoomPct (100–300), cropOffsetX/Y, opacityPct (30–100) }`. Colours must come from **design tokens** (a fixed palette select, not a free colour picker) to satisfy `check:linear`.
2. Extend `overlay_camera` (and `PipShape`) for: border (draw a ring in the compositor), shadow (cheap 2-pass box blur of an alpha mask, cached per size), mirror, crop/zoom, opacity blend. Pre-compute the mask once per (size,shape,radius) and cache; no per-frame allocation.
3. Backend resolves settings → pixel geometry once at take start (and on live `camera_pip_set`, atomically swap an `Arc<PipGeometry>`), clamps inside the frame, enforces even sizes.
4. Frontend: drag the PiP on a preview still of the output (with snap guides to corners/edges, 8 resize handles, keyboard nudge) — **the preview is a still + CSS overlay; the backend remains the renderer.**
**Settings UI (Camera pane):** Enable (Switch); Position (anchor 3×3 grid + "Custom" with X/Y numbers); Size (slider %); Shape (segmented); Corner radius (slider, rounded only); Border width (slider) + colour (token swatches); Shadow (Switch); Mirror (Switch); Zoom (slider) + offset (drag in a small preview); Opacity (slider); Device + Resolution + Frame rate (from 5.0).
**Verify**
- Golden-frame unit tests per (shape × border × mirror × opacity) against stored PNGs, tolerance ±2/channel.
- Geometry tests: all anchors at 4:3, 16:9, 9:16 outputs stay inside bounds and even-sized.
- Live: record each shape for 5 s using a **static test image** as the camera (v4l2loopback fed by `ffmpeg -re -loop 1 -i test.png -f v4l2`), extract a frame, assert border pixels/mirror (flag asymmetric image) with `assert-frame-pixel.py`.
- Perf A/B: PiP with border+shadow within budget (< +2 % CPU).
- `npm run check:linear` clean.
**Done when:** every control visibly changes the recorded output exactly as previewed.

### Task 5.2 — Chroma key (green screen) on the webcam
**Goal:** remove a solid background behind the user (Action! has it).
**Seams:** new `pipeline/chroma.rs`, applied to the camera frame **before** `overlay_camera`.
**Steps**
1. Algorithm: convert RGB → YCbCr, compute chroma distance to the key colour `d = sqrt((Cb-Cbk)^2+(Cr-Crk)^2)`; alpha = smoothstep(`similarity`, `similarity+smoothness`, d); **despill**: reduce the key-channel dominance where alpha < 1. Operate only on the PiP-sized region (cheap) and write alpha into the camera frame copy.
2. `overlay_camera` must honour per-pixel alpha (extend blend).
3. **Settings:** `camera.chroma: { enabled, keyColor (preset: green/blue/custom hex), similarity (0–100), smoothness (0–100), spill (0–100) }`. Custom hex is allowed here (it's *data*, not UI styling).
4. **Eyedropper:** `camera_sample_color {x,y}` returns the colour of a pixel from the latest camera still → fills `keyColor`.
**Settings UI (Camera pane → "Green screen"):** Enable Switch, key colour (Green / Blue / Pick from preview), sliders for Similarity/Smoothness/Spill, live preview still (updates ≤ 5 fps).
**Verify:** unit — synthetic frame with a pure-green background and a red square: after keying the background alpha = 0, square alpha = 1, edge pixels in (0,1); despill reduces G on edge pixels; perf — keying 480×480 @30 fps adds < 3 % of one core; live — record with a green card behind a subject; frame shows the screen content behind the subject (pixel check at the former-green area equals the underlying screen pixel).
**Done when:** the key removes solid backgrounds cleanly with no flicker over a 10 s take.

### Task 5.3 — Background blur / replacement (optional module)
**Goal:** webcam background blur without a green screen — **kept out of core** (ML runtime is heavy).
**Steps:** ship it as a **C-ABI module** (existing `modules/` system, `ssp_module_*` ABI) that takes the camera frame and returns an alpha matte; the core only needs the module hook to accept **per-frame RGBA from a "camera module"** (extension of the module ABI — API MINOR, contract-first). Model/runtime choice (e.g. ONNX Runtime + a small segmentation model) is a **dependency + licence decision → ask first**; the module is built and shipped separately and loaded via the SHA-pinned registry already in place.
**Settings UI (Camera pane → "Background"):** mode select (Off / Blur / Image / Color), blur strength slider, image path picker (validated, see 5.4 rules). Shown only when the module is installed (capabilities).
**Verify:** module unit tests with fixture images; live — 30 s with blur on: CPU/latency within the module's declared budget, no drops; segmentation edge quality eyeballed on 3 reference clips; module crash ⇒ take continues with the effect off and a toast (kill the module process in test).
**Done when:** effect works and failure of the module never harms recording.

### Task 5.4 — Overlay layers (image, text, timestamp, watermark)
**Goal:** logo/watermark/captions/timestamp on the recording (and on live streams).
**Seams:** `pipeline/composite.rs` (add `overlay_layers()` stage after modules, **before** camera overlay unless the layer is flagged "above camera"), settings `overlays`.
**Steps**
1. **Layer model:** `overlays.layers: [{id, kind: image|text|timestamp|stats, enabled, x, y, anchor, scalePct, opacityPct, rotationDeg?, zIndex, … kind-specific}]`, max **8** layers.
2. **Image layers:** accept PNG/JPEG/WebP via the `image` crate; validate: file exists, regular file (no symlink escape outside home—canonicalize), ≤ 10 MB, ≤ 4096 px per side; decode **once at take start** into an RGBA buffer (pre-scaled to final size); never decode per frame. Missing/invalid file ⇒ layer skipped + warning event, never a failed take.
3. **Text/timestamp layers:** rasterize text to an RGBA bitmap when the string changes (timestamp: once per second) with a font rasteriser — **new dependency (`ab_glyph` or `fontdue`) → ask first**; bundle one open-licensed font (check licence, add to `THIRD-PARTY`). Support tokens `{time}`, `{date}`, `{elapsed}`, `{fps}`; size, colour from a token palette + optional background plate, shadow.
4. **Stats layer:** fps/drops/bitrate (data already in the stats event).
5. Compositing: alpha-blend premultiplied, clip to frame, integer math; no unwrap on geometry.
6. UI: new **Overlays pane** — sortable layer list (`@dnd-kit/sortable`), add menu, per-layer inspector; preview as a still with the layers drawn by the **backend** (`overlay_preview` returns a still) so what you see is what is recorded.
**Settings UI (new "Overlays" pane — DESIGN approval first):** Layer list (drag to reorder, Switch each, delete), Add (Image / Text / Timestamp / Stats), Inspector: file picker (image), text field (≤ 120 chars), font size, colour token, plate on/off, position anchor + X/Y, scale, opacity, "Also apply to live stream" Switch.
**Verify:** unit — blend math vs. golden image; token expansion; limit enforcement (9th layer rejected); path safety (symlink, `..`, oversize, non-image bytes with `.png` extension); live — record 5 s with a logo at a known spot using the synthetic source, assert the logo pixel at (x,y); timestamp layer — OCR is overkill: compare two frames 1 s apart and assert the bitmap region differs, then equals within the same second; perf A/B with 4 layers ≤ +1.5 % CPU, no drops; stream test — layers appear in the RTMP output (ffprobe/ffmpeg frame grab from the local server).
**Done when:** layers render exactly as previewed in both recordings and streams, and bad files never break a take.

---

# PHASE 6 — Streaming

> **Context (code-verified):** `start_publishing()` reuses `start_inner` with an FLV container + publish URL; broadcast is **mutually exclusive with recording** (`app_state::reserve_broadcast`); one destination; no service presets; the stream key is entered by hand (not persisted by design).

### Task 6.1 — Record and stream at the same time
**Goal:** the #1 OBS feature we lack.
**Seams:** `pipeline/session.rs` (`start_inner`, `capture_take`), `app_state.rs` (`reserve_broadcast`, single `RecordingHandle` slot), `pipeline/mod.rs` (`FrameBus` SPSC), `pipeline/dual.rs` (the existing pattern for a second bus + second pipeline), `broadcast.rs`.
**Design (decide in the contract first):**
- Capture → **one** `capture_take` → raw frame **fan-out** to two encode pipelines: *Recording pipeline* (user's quality) and *Stream pipeline* (H.264, stream bitrate/size/fps). Use the `dual.rs` approach: each consumer owns its own `FrameBus`; the fan-out clones an `Arc<Frame>` (zero-copy), never copies pixels.
- Two outputs ⇒ two encoders. Document the GPU session limit (consumer NVENC has a cap) in capabilities; fall back to x264 for the stream encode if the HW session can't be opened.
**Steps**
1. Contract: ARCHITECTURE (new fan-out diagram) + API (MINOR: `stream_start` allowed while recording; new `stream_status.mode`).
2. Make the slot role-keyed: `app_state` holds `recording: Option<RecordingHandle>` **and** `broadcast: Option<BroadcastHandle>`; remove the exclusivity in `reserve_broadcast` but keep the invariant "one of each".
3. Split `start_inner` into `build_capture_stage()` (shared) + `build_encode_stage(role)`; `start_recording` and `start_publishing` attach to the **same** capture stage if one is running (ref-counted), otherwise create it.
4. Stop semantics: stopping the stream must not touch the recording and vice-versa; capture stops when the last consumer detaches. Pause applies to recording only.
5. Per-pipeline stats and drop classification; keep the HUD showing both (REC + LIVE pills).
6. Reconnect logic (already fixed upstream — retry budget resets after a stable period) must keep working when the stream drops while recording continues.
**Settings UI (new "Streaming" pane — DESIGN approval first):** Stream resolution (select), Frame rate (select, ≤ record fps), Bitrate (number kbps), Keyframe interval (fixed 2 s for services), Encoder (Auto/HW/x264), "Record while streaming" (Switch, default on), Recording quality is configured in the existing panes.
**Verify**
- Local test server: run `mediamtx` (or `nginx-rtmp`) locally; stream to `rtmp://127.0.0.1/live/test` **and** record simultaneously for 5 min at 1080p60.
- Assertions: (a) recording file valid and its duration == wall time ±1 s; (b) `ffprobe rtmp://127.0.0.1/live/test` shows h264 at the stream resolution/fps; (c) kill the server mid-way → recording continues unaffected and the stream shows "reconnecting"; restore → stream resumes; (d) stop stream first → recording keeps going; stop recording first → stream keeps going; (e) perf A/B vs. recording-only: drops < 0.5 %, RSS < 150 MB over baseline + documented delta, A/V drift < 50 ms for both outputs.
- Regression: all existing recording-only and stream-only tests green; the "two `invoke_handler`" guard test green.
**Done when:** both outputs run for 30 minutes without drops beyond budget on the reference GPU.

### Task 6.2 — Service presets (Twitch / YouTube / Kick / Facebook / Custom)
**Goal:** pick a service instead of typing an RTMP URL.
**Steps**
1. A data file `src-tauri/resources/stream-services.json`: `[{id, name, rtmpUrl, rtmpsUrl?, maxBitrateKbps, recommendedBitrateKbps, keyframeSec, maxHeight, maxFps, notes, docsUrl}]` — **do not trust numbers from this plan or memory: fetch each provider's current ingest docs at implementation time, record the URL and retrieval date in the file, and re-verify before each release.** Ship it as editable data (not hard-coded) so changing it never needs a rebuild.
2. `stream_services_list` command (R2). Selecting a service fills URL + clamps the bitrate/resolution/fps to the service limits with a visible explanation.
3. Prefer **RTMPS** when a service offers it (TLS verification stays on).
**Settings UI (Streaming pane → "Destination"):** Service (select), Server (select if multiple ingest regions), Stream key (password field, show/hide toggle, **never logged, never in settings.json**, see 6.3), "Test connection" button (handshake only: connect → 3 s → disconnect, return typed result).
**Verify:** unit — preset clamp table; URL validation (scheme allow-list `rtmp`, `rtmps`, `srt`; reject `file:`, `http`, `concat:`, `pipe:`); redact-keys test (log capture contains no key); live — "Test connection" against local mediamtx returns ok and against a closed port returns the typed `broadcast.connect_failed` within the timeout.
**Done when:** each preset's values match the provider docs on the retrieval date recorded in the file.

### Task 6.3 — Stream-key vault (opt-in)
**Goal:** don't retype keys; never store them in plaintext config.
**Steps:** Secret Service via D-Bus (`oo7` or `keyring` crate — **new dependency → ask first**); store under service `screen-studio-pro`, account `<destination id>`; the settings file only holds a **reference id**. If no Secret Service is available (capability `secretService=false`) the "Remember key" Switch is disabled with the reason and the key stays session-only. Provide "Forget key".
**Settings UI:** "Remember stream key" Switch + "Forget" button per destination; a status line (Saved in system keyring / Not saved).
**Verify:** unit — settings JSON never contains the key (grep the written file); live — save → restart app → key still available → `secret-tool lookup service screen-studio-pro` finds it → Forget → lookup empty; logs and crash dumps grep clean for the key string.
**Done when:** plaintext never touches disk or logs.

### Task 6.4 — Multiple destinations (≤ 3)
**Steps:** one **encode**, N **publish** muxers. Extend the `ssp-mux` helper protocol (additive) to accept `publish_urls: [...]` or spawn N muxers fed by the same packet fan-out (decide in contract; the second is simpler and isolates failures). Each destination has its own state/reconnect budget; one failing destination must not stop the others.
**Settings UI:** Destinations list (add up to 3), per-row service/server/key/enable Switch and a live status badge.
**Verify:** two local mediamtx paths; kill one → other keeps streaming, the failing row shows reconnecting, recording unaffected; bandwidth check: encode CPU is the same as single-destination (one encode).
**Done when:** destinations fail independently.

### Task 6.5 — SRT output
**Steps:** capability probe for the `srt` protocol in libavformat (0.2); allow `srt://` URLs with MPEG-TS muxing (`mpegts` format) through the same publishing path; options: `latency` (ms), `passphrase` (optional; stored like stream keys), `mode=caller`. Validate the scheme allow-list; **never** accept arbitrary ffmpeg protocol strings.
**Settings UI:** Destination type select (RTMP/RTMPS/SRT), SRT latency number (20–8000 ms, default 120), passphrase field.
**Verify:** local `ffmpeg -i "srt://127.0.0.1:9000?mode=listener" -f null -` or mediamtx SRT; stream 60 s and check codec/res via ffprobe on the receiver; with `tc netem loss 3 %` the stream survives and recovers (log retransmits).
**Done when:** SRT stream is receivable and survives 3 % loss.

### Task 6.6 — Adaptive bitrate for streaming
**Steps:** monitor the publish queue depth/send latency from the muxer (the stats exist: drop classifier); step the encoder bitrate down (−20 %, min 40 % of target) when the queue grows for > 3 s, and back up (+10 % per 10 s) when stable; for HW encoders use runtime bitrate reconfiguration if supported, else restart-free x264 `rc` update; emit `stream/bitrate-changed`.
**Settings UI:** "Adaptive bitrate" Switch, Min bitrate (kbps).
**Verify:** `tc qdisc add dev lo root netem rate 2mbit` (or a veth pair) while streaming 6 Mbps: bitrate steps down within ~10 s, queue stabilises, no stream disconnect; remove the limit → bitrate returns to target in < 2 min.
**Done when:** the stream survives a bandwidth squeeze without dropping the connection.

### Task 6.7 — Stream markers
**Steps:** hotkey/HUD button "Mark" while live → insert a `kind='stream_marker'` row (kind already allowed by the DB CHECK) with timestamp and optional label; show in the library under the stream session; export as a text list of timestamps for YouTube chapters.
**Settings UI:** Streaming → "Markers" (Switch: also add as a chapter to the local recording).
**Verify:** unit; live — 3 marks during a 2-minute stream, library shows 3 rows with offsets within ±0.5 s; chapter tags present in the recording when enabled.
**Done when:** marks are accurate and exportable.

---

# PHASE 7 — Cursor intelligence (the "Screen Studio" namesake: PRD L3)

> Wayland gives apps no global cursor position. The portal's `CursorMode::Metadata` delivers the cursor as PipeWire stream metadata (`SPA_META_Cursor`) instead of painting it into the frame. Click events are **not** in that metadata; they need `evdev` (input-group access) or `libei`. Treat clicks as an opt-in enhancement, and make everything degrade gracefully without them.

### Task 7.1 — Cursor track recorder
**Goal:** record cursor position (and optionally clicks) as a sidecar, timestamp-aligned to frames.
**Seams:** `capture/portal.rs` (`CursorMode` is chosen at `select_sources`), `capture/pipewire.rs` (buffer metadata parsing), `pipeline/cet.rs` (the existing sidecar-with-timestamps pattern to copy), `pipeline/session.rs`.
**Steps**
1. Spike first (throwaway binary or test): request `CursorMode::Metadata`, read `spa_meta_cursor` from each buffer (position, hotspot, optional bitmap), print 60 samples. Confirm which compositors deliver it (KDE does; check wlroots/Hyprland/GNOME). **Record the result in the plan's compatibility table** — if a compositor doesn't, the feature is disabled there with a reason.
2. New `capture.cursor = "metadata"` mode (3.5 reserved it). In this mode the frames have **no** cursor; the cursor bitmap and position are stored per frame/timestamp in `<recording>.cursor.jsonl` (one line per change: `{tMs, x, y, visible, hotspot, shapeId}` + a `shapes` side file with deduplicated PNG bitmaps keyed by hash).
3. Clicks (opt-in): `input.recordClicks`. Open `/dev/input/event*` read-only (needs the user in the `input` group; probe in 0.2 `inputAccess`) — record **only** button down/up and timestamps; **never key codes, never text, never scroll content**. Show a persistent HUD indicator ("Recording clicks") while on. Alternative: `libei`/portal RemoteDesktop input-capture when available (ask before adding).
4. Sidecar is written by a dedicated thread with a bounded channel; drops are counted, never blocking capture. Flush every 1 s; crash-safe (append-only lines).
5. Library row gets `has_cursor_track` (migration 0006, nullable int).
**Settings UI (new "Cursor" pane — DESIGN approval first):**

| Control | Key | Default |
|---|---|---|
| Cursor mode (Show baked in / Hide / Record track) | `capture.cursor` | `embedded` |
| Record clicks (needs input access) | `input.recordClicks` | `false` |
| Input status line | — | "Unavailable: add your user to the `input` group" |
| Hide cursor when idle after (s, 0 = never) | `cursor.idleHideSec` | `0` |

**Verify:** unit — jsonl writer/reader round trip, shape dedup, bounded channel back-pressure; live — move the mouse in a known square pattern (`ydotool`/`wlrctl` or by hand), record 10 s, the track's bounding box matches the pattern ±3 px and timestamps are monotonic; click test — 5 clicks → exactly 5 down/up pairs, no key events in the file (`grep -c key` = 0); privacy test — type text while recording and grep the sidecar for the typed characters (must be absent); no frame-drop regression A/B.
**Done when:** the track is aligned to the video within one frame and contains no keystrokes.

### Task 7.2 — Real-time cursor effects (burned into the recording)
**Goal:** highlight ring, click ripple, cursor scale, cursor re-draw (needed when the cursor is hidden in the frame).
**Seams:** a new compositor stage `apply_cursor_effects()` after region crop and before overlays (in `capture_take`), fed by the latest cursor state from 7.1's reader (in-memory, not the file).
**Steps**
1. Draw the cursor bitmap from `shapes` at the current position, scaled by `cursor.scalePct` (50–300), with optional drop shadow.
2. Highlight: filled circle (radius 20–80 px, token colour, opacity 10–60 %) beneath the cursor; spotlight/dim-outside variant (alpha mask).
3. Click ripple: expanding ring over 400 ms with fade; only when clicks are available.
4. Hide-when-idle: fade the cursor out after N s without motion.
5. All effects pre-computed as small alpha masks; integer blend; cost-capped.
**Settings UI (Cursor pane → "Effects"):** Switches and sliders for Highlight (radius, opacity, colour token), Click ripple (Switch, colour token, duration), Cursor size (slider), Spotlight (Switch + dim %), Idle-hide (number).
**Verify:** golden-frame tests per effect; live — synthetic cursor path + synthetic clicks (inject through a test cursor source) → assert ring pixels at the click location at t, t+200 ms, gone at t+500 ms; A/B perf ≤ +2 % CPU.
**Done when:** each effect is visible exactly where and when the track says.

### Task 7.3 — Auto-zoom / follow (the signature feature)
**Goal:** a smooth virtual camera that zooms toward activity and follows the cursor.
**Constraints:** output size stays **constant** (e.g. 1920×1080 encoded) while the source is cropped dynamically and upscaled; the encoder never sees a size change.
**Steps**
1. Zoom controller (`pipeline/zoom.rs`): state = target rect (centre + zoom factor); **critically-damped spring** per axis (`x'' = ω²(target − x) − 2ωx'`, integrate with fixed dt from frame timestamps; ω configurable via "smoothness"), zoom range 1.0–4.0.
2. Targets: (a) *Follow cursor* — keep the cursor inside a dead-zone rectangle (30–70 % of the view) and pan only when it leaves; (b) *Click zoom* — on a click zoom to `zoomLevel` for `holdSec`, then ease out; (c) *Manual hotkey* toggle zoom-in at the current cursor (action added in 3.4: `toggle_zoom`).
3. Render: dynamic crop of the source (clamp to bounds, snap to whole pixels at 1.0×, sub-pixel with bilinear, **Lanczos/bicubic when scaling up**), reuse `scaler.rs`. Ensure no frame allocation per tick (pooled buffers).
4. Safety: if the cursor track is missing (unsupported compositor), the controller stays at 1.0× and the UI disables the feature with a reason; any NaN/Inf from the spring → reset to 1.0 (no panic).
5. Keep it **off by default**; zero cost when off (stage not constructed).
**Settings UI (Cursor pane → "Auto-zoom"):**

| Control | Key | Default | Range |
|---|---|---|---|
| Enable auto-zoom | `zoom.enabled` | false | — |
| Mode (Follow / Click zoom / Manual) | `zoom.mode` | `clickZoom` | — |
| Zoom level | `zoom.level` | 2.0 | 1.2–4.0 |
| Smoothness | `zoom.smoothness` | 50 | 0–100 |
| Hold time after click (s) | `zoom.holdSec` | 1.5 | 0.5–5 |
| Follow dead-zone (%) | `zoom.deadZonePct` | 50 | 20–80 |

**Verify:** unit — spring convergence (no overshoot for critically damped; settle time within tolerance), target clamp at edges, NaN reset; replay a recorded cursor track through the controller offline and assert the max camera speed/acceleration bounds (no jerk); live — synthetic click at a known screen point: at t+hold the crop rect centred on it within 5 px and size ≈ source/level; encoded stream resolution unchanged (`ffprobe`); visual check of a 30 s demo for jitter; A/B perf at 1080p60 within budget.
**Done when:** zoom motion is smooth (no visible stepping), output size is constant, and the feature costs nothing when off.

### Task 7.4 — (Stretch, XL) Non-destructive post-render editor
**Goal:** record raw + cursor track, then render zoom/effects afterwards (the true "Screen Studio" workflow).
**Steps:** a deterministic offline renderer reusing 7.2/7.3 code over the recorded file (decode → effects → encode) driven by an editable "project" JSON (keyframes for zoom segments, which the user can drag on a timeline — filmstrip from 4.1). Needs its own design doc, DESIGN approval, and likely a decode→GPU path for speed. **Do not start until 7.1–7.3 are shipped and stable.**
**Verify:** rendering the same project twice is bit-identical (`sha256`); a 60 s 1080p60 render completes faster than real-time on the reference GPU.
**Done when:** a recorded session can be re-rendered with different zoom edits without re-recording.

---

# PHASE 8 — Scenes and compositor (OBS-class)

> This is the largest architectural change. It supersedes PRD N1. Principle: the compositor is **just another `LiveSource`**, so everything downstream (crop, effects, overlays, encode, stream, replay) is unchanged.

### Task 8.1 — Scene data model and persistence
**Steps:** `scenes: [{id, name, sources: [{id, kind, transform{x,y,w,h,rotation?,crop?}, opacity, visible, zIndex, params}]}]` + `activeSceneId`. Kinds: `display`, `window`, `camera`, `image`, `text`, `color`, (`browser` deferred). Stored in a **separate file** `scenes.json` under the config dir (not `settings.json`) with a schema version, atomic writes, `deny_unknown_fields`, size cap (≤ 256 KB), ≤ 16 scenes × ≤ 16 sources. Commands: `scene_list/create/update/delete/activate/duplicate` (R2), events `scene/changed`.
**Verify:** serde round-trip + migration tests, invalid JSON ⇒ default scene (no crash), cap enforcement, concurrent writes (two rapid updates) end consistent.
**Done when:** scenes persist across restarts and bad files can't wedge startup.

### Task 8.2 — SourceRegistry (multiple simultaneous captures)
**Goal:** more than one portal capture session at once.
**Seams:** `capture/mod.rs` (`CaptureHandle` holds **one** active source), `capture/portal.rs`.
**Steps**
1. `SourceRegistry` owning N `CaptureHandle`s keyed by source id; each with its own PipeWire stream and its own latest-frame slot (like 5.0).
2. Each portal capture needs consent — persist **restore tokens** (see 3.2) per source so scene loading doesn't re-prompt every time; missing token ⇒ the source shows a "Needs permission — Select" placeholder frame instead of blocking.
3. Lifecycle: sources open only when part of the **active scene or a preview**; closing a scene releases unused sources (cap total concurrent sources, default 4, configurable).
4. Backwards compatibility: the existing single-source flow is represented as an auto-generated "Scene 1" with one display source; users who don't touch scenes see no change.
**Verify:** open two monitors/windows at once; `pw-top` shows two streams; closing the scene releases them (no leaks after 10 switches); the portal-denied path yields a placeholder, not a crash; single-source recordings are byte-identical in behaviour to before (run the existing test suite).
**Done when:** N sources capture concurrently and are cleaned up on switch.

### Task 8.3 — CPU compositor as a LiveSource
**Steps**
1. `pipeline/compositor.rs`: at the output fps tick, for the active scene, sample each source's latest frame (no blocking; stale ⇒ hold last), scale/crop/rotate into the canvas by z-order, alpha-blend (integer SIMD-friendly loops; `rayon`-free unless approved), write into a pooled output buffer → emit as a frame of the "scene source".
2. Canvas resolution and fps come from the **Video** settings (1.3); sources scale to fit with selectable fit mode (contain/cover/stretch).
3. Budget check at the end of the task: 1080p60 with 3 sources must stay within PRD §8 on the CPU path; **if it can't, stop and propose a `wgpu` compositor (dependency approval)** rather than shipping a slow default.
4. Timestamping: the canvas frame carries the timestamp of the tick; A/V sync is anchored on the tick clock, not on any source.
**Verify:** golden-frame test with three synthetic sources (fixed colours/positions/alpha) → exact expected pixels at probe points; perf A/B vs. single-source passthrough: drops < 0.5 %, CPU delta documented; sources with different fps (30 & 60) don't cause tearing/duplicates beyond hold-last; kill a source mid-take → placeholder, take continues.
**Done when:** composite output matches the golden image and holds 60 fps on the reference host.

### Task 8.4 — Scene editor UI
**Seams:** `@dnd-kit/core`, `framer-motion`; DESIGN approval required (R4).
**Steps:** a "Scenes" view: scene list (left), canvas still (centre, refreshed ≤ 5 fps from the backend `scene_preview` still — **not** a live video in the webview), source list with visibility/lock/reorder, drag/resize handles on the canvas overlay (CSS boxes over the still), numeric inspector, add-source menu, keyboard nudge, undo/redo (command stack ≥ 50 steps, local).
**Settings UI (new "Scenes" pane):** Canvas size (select, linked to Video), "Default fit mode" (select), "Max concurrent sources" (number 1–8), "Switch scene with hotkeys" shows the 3.4 bindings, "Preview refresh rate" (select 1/2/5 fps).
**Verify:** vitest for transform math (snap, clamp, rotation), reducer/undo tests; live — create a scene with display + camera + image, drag/resize, record 10 s, the recording equals the preview layout within 2 px; reload the app, the scene persists.
**Done when:** the recorded frame equals what the editor shows.

### Task 8.5 — Scene switching and transitions
**Steps:** `scene_activate` at runtime (during recording/streaming) swaps the compositor's scene atomically at the next tick; transitions: cut, fade (alpha-blend two canvases over `durationMs` 100–2000), slide; hotkeys `next_scene/prev_scene/scene_N`; HUD scene indicator. Switching must never change the output size or stall the encoder.
**Settings UI (Scenes pane → "Transitions"):** type select, duration slider, "Switch scene on hotkey" per-scene key field.
**Verify:** with a synthetic red/blue pair of scenes, switch at t = 5 s during a take: frame at 4.9 s red, 5.0+duration blue, intermediate frames blend monotonically; encoded size constant; A/V sync unchanged; no drops attributable to the switch (classifier).
**Done when:** switching is glitch-free during a live take.

### Task 8.6 — Multi-monitor composite
**Steps:** a scene preset "All monitors" that lays displays side-by-side using the portal's multi-source selection (`multiple: true`) or N registry sources; the canvas is sized to the bounding box scaled to the output; allow per-monitor enable and alignment.
**Verify:** two-monitor host (or a virtual second output: `weston --backend=headless` / `kwin_wayland --virtual`) → output width ≈ sum; pixel probes on each half.
**Done when:** both monitors appear correctly aligned in the recording.

### Task 8.7 — Image / text / colour / camera sources
**Steps:** reuse the overlay machinery (5.4) as scene sources (static image, text, solid colour) and the camera slot (5.0) as a camera source with the PiP style properties (5.1). **Browser source: deferred** — embedding Chromium/CEF is a very large dependency and security surface; revisit only with a separate design and security review.
**Verify:** golden tests per source kind; invalid image path ⇒ placeholder.
**Done when:** each non-capture source kind renders correctly.

### Task 8.8 — Virtual camera
**Goal:** expose the compositor output as a webcam to Zoom/Meet/Discord.
**Steps:** use a `v4l2loopback` device (capability `virtualCamera`, probed in 0.2); open it for write via `v4l2r`/`v4l` crate (**new dependency → ask first**); convert the canvas to YUYV/NV12 at the loopback's negotiated format; toggle independent of recording; a clear **"Virtual camera ON"** indicator in the HUD. If the module isn't installed, the UI shows the exact install/`modprobe` instructions and does **not** try to load kernel modules itself. PipeWire-native virtual camera is a later alternative.
**Settings UI (new "Virtual camera" group in the Camera pane):** Enable Switch (disabled with reason if no device), Device select, Resolution/fps select, "Start with app" Switch (default off).
**Verify:** `v4l2-ctl --list-devices` shows the device; `ffplay /dev/videoN` (or `ffmpeg -f v4l2 -i /dev/videoN -frames 30 out.mp4`) shows the scene; a browser `getUserMedia` test page lists and renders it; stop ⇒ device is released (`fuser /dev/videoN` empty).
**Done when:** a third-party app shows the SSP scene as a camera and stops cleanly.

> **NDI:** skipped — it requires a proprietary SDK/licence; NDI-compatible output could be revisited via SRT/RTSP.

---

# PHASE 9 — Automation and workflow

### Task 9.1 — Settings profiles
**Steps:** named bundles of settings (e.g. "Tutorial", "Game clip", "Stream"): `profile_list/save/apply/delete`; apply = validated `settings_set` batch; stored in `profiles.json`; applying while recording is refused (typed error) because settings snapshot at take start. Optional hotkey/CLI apply.
**Settings UI:** top of the Settings view (or Files pane) → Profile select + Save as… / Rename / Delete.
**Verify:** apply profile → `settings_get` equals the profile; invalid profile (tampered file) rejected with a typed error and nothing partially applied; apply during recording refused.
**Done when:** switching profiles is atomic.

### Task 9.2 — Auto-record on activity / idle-pause
**Steps:** *Idle pause:* if no cursor/click activity and no frame change (cheap frame-diff on a downscaled thumbnail every 500 ms) for N s → pause; resume on activity (needs 7.1 or frame-diff only). *Auto-start:* when a chosen window/app appears (via the portal or a process watch) — keep **opt-in**, with the always-visible recording indicator and a short pre-start toast for consent safety.
**Settings UI (Capture pane → "Automation"):** Auto-pause when idle (Switch + seconds), Resume on activity (Switch), Auto-start rules (list; app name pattern + profile).
**Verify:** synthetic static frames for N s → pause event emitted within N±1 s and the file has no frozen stretch longer than N+1 s; activity resumes; false-positive test with a slowly changing clock.
**Done when:** idle detection pauses/resumes reliably without cutting active content.

### Task 9.3 — `ssp-ctl` CLI
**Steps:** a tiny binary that speaks to the **existing** Starship UDS bridge (no new network surface): `ssp-ctl record start|stop|pause`, `stream start|stop`, `screenshot`, `scene set <name>`, `profile apply <name>`, `status --json`. Reuses the shared dispatcher (`starship_bridge.rs`) so there is one command table; respect the same auth (socket permissions 0600, same-uid).
**Verify:** CLI integration test with a running app: each subcommand returns exit 0 and changes the state; unknown command → exit 2 with a message; socket owned by the user with mode 0600.
**Done when:** every CLI verb maps to a registered IPC command.

### Task 9.4 — Notifications and disk guard
**Steps:** use the (currently unused) notification plugin or `notify-rust` via D-Bus — **check approval/capability first**. Events: recording saved, stream disconnected/recovered, low disk (< N GB or < M minutes of recording at the current bitrate → warning; below a hard floor → graceful stop with a clear toast), schedule started, token expired. Never include stream keys or file contents in notifications.
**Settings UI (new "Notifications" group in Files or its own pane):** per-event Switches, "Low-disk warning at (GB)" number, "Stop recording below (GB)" number, "Estimated minutes left" shown live.
**Verify:** fill a small tmpfs/quota mount (`mount -t tmpfs -o size=200m`) as the output dir; recording stops gracefully at the floor with a valid, playable file; warning fires at the threshold; notifications appear (`dbus-monitor` shows the Notify call); toggles suppress them.
**Done when:** disk-full never corrupts a recording.

---

# PHASE 10 — Hardening and GA

### Task 10.1 — Compositor / backend matrix
Run the full verify scripts on: KDE Plasma (Wayland), GNOME, Hyprland, niri, sway/wlroots, MangoWC, and an X11 session; and on VAAPI (Intel + AMD), NVENC (NVIDIA), and software-only. Record pass/fail per task in `docs/compat-matrix.md`; any task failing on a backend must be **capability-gated in the UI with a reason**, never silently broken.
**Done when:** every cell is pass, gated, or documented-unsupported.

### Task 10.2 — Security re-audit of the new surfaces
Review (and add tests for) each: overlay/image file paths (symlinks, size, decompression bombs — cap decoded pixel count before allocating), stream-key vault and log redaction, SRT passphrase handling, scheduler + restore tokens (file mode, revocation, always-on indicator), input-device access (clicks only, no keystrokes — add a unit test that the parser drops everything but button events), `scenes.json`/`profiles.json` parsing (size caps, `deny_unknown_fields`), cursor sidecar (no sensitive data), export jobs (output path confined to the configured dir, no path traversal in `outputName`), new IPC commands exposed through WS/UDS/MCP (auth, rate limits, argument validation), ffmpeg URL scheme allow-list (reject `file:`, `concat:`, `pipe:`, `subfile:`), `cargo audit` + `cargo deny` + `npm audit` clean. Fuzz the new parsers (`cargo fuzz` on cursor jsonl, scenes, overlay image decode).
**Done when:** the new audit report (same format as `claude/audit-2026-12-09-beta8.md`) lists no open Critical/High.

### Task 10.3 — Accessibility and i18n
WCAG 2.2 AA pass on every new pane (keyboard-only use of the region selector, PiP drag, scene editor, trim handles; visible focus; labels; reduced motion for transitions); string externalisation (i18n library choice needs approval) with an `en` base and a pseudo-locale test to catch truncation.
**Verify:** axe-core in vitest for each pane, keyboard-only walkthrough checklist, screen-reader spot check (Orca).

### Task 10.4 — Full-feature soak and packaging
Soak: 60-minute 1080p60 run with codec=hevc, filters on, PiP + overlay + auto-zoom + stream + record together (the "everything on" profile) on the reference host — drops < 0.5 %, RSS < 150 MB (+ documented delta per feature), drift < 50 ms; then 20 start/stop cycles for leak checks (`/proc/<pid>/fd` count and `pw-cli ls Node` stable). Update packaging: AppImage/deb/rpm dependency notes (`v4l2loopback`, PipeWire echo-cancel module, libsrt), installer signing (still open from the audit), CHANGELOG, `FEATURES.md` (referenced but missing today — generate it from the capability flags and PRD IDs), README feature table, and a "What's new" first-run page.
**Done when:** the release checklist in `docs/release-audit.md` is green for the "everything on" profile.

---

# APPENDIX A — New settings sections and panes (summary)

| New `SECTIONS` entry | Pane | Phase | Needs DESIGN approval |
|---|---|---|---|
| `video` | Video (codec, rate control, resolution, fps) | 1 | yes |
| `audioFilters` (nested in `audio`) | Audio → Filters/Apps/Tracks | 2 | additive within existing pane |
| `screenshots` | Screenshots | 3 | yes |
| `schedule` | Schedule | 3 | yes |
| `camera` | Camera (currently a stub) | 5 | fill-in of existing pane |
| `overlays` | Overlays | 5 | yes |
| `streaming` | Streaming | 6 | yes |
| `export` | Export | 4 | yes |
| `cursor` / `zoom` | Cursor | 7 | yes |
| `scenes` (own file) | Scenes | 8 | yes |
| `virtualCamera` | Camera → Virtual camera | 8 | within Camera |
| `profiles` (own file) | Settings header | 9 | small |
| `notifications` | Files → Notifications | 9 | small |

Rules for every new key: add it to `settings/defaults.rs`, `validate()`, `apply_patch()`, `src/types/ipc.ts`, `API.md` (MINOR bump, keep the three `IPC_CONTRACT_VERSION` copies in sync), the store, and a vitest round-trip; unknown keys stay rejected (`deny_unknown_fields`).

# APPENDIX B — Prompt template to hand an implementing agent (one task at a time)

```
You are implementing Task <ID> from ADVANCED-PLAN.md in zvirox/screen-studio-pro.
Read first: AGENTS.md, the plan's §0 rules, §2 codebase map, the recipes this task
references (R1–R8), and the task block itself. Then:

1. Restate the task goal and list the files you will touch. Check the contract files
   (PRD → DESIGN → ARCHITECTURE → DATABASE → API). If the task needs a contract change,
   make that edit FIRST and stop for approval if it touches DESIGN or adds a dependency.
2. Implement in the order given under "Steps". Keep the feature off by default and
   zero-cost when off. No unwrap/unchecked math on frame or external data.
3. Add the settings keys + Settings UI exactly as specified (tokens only; run
   `npm run check:linear`).
4. Run the verification gate (R8): fmt, clippy -D warnings, tests for both feature sets,
   cargo audit; npm check:linear/typecheck/lint/test/build.
5. Run the task's own "Verify" section, paste the actual command output as evidence,
   and mark which items you could NOT run (and why) — do not claim them as passed.
6. Update CHANGELOG, PLAN.md row, and API/DATABASE docs. Pause for review (AGENTS §5b).
Do not start the next task. Do not modify unrelated files.
```

# APPENDIX C — Suggested order and effort

| Order | Tasks | Why first |
|---|---|---|
| 1 | 0.1–0.4 | Legal scope + test harness make everything else verifiable |
| 2 | 1.2, 1.3, then 1.1 | Biggest day-to-day value; small blast radius |
| 3 | 3.1, 3.2 (countdown/limits), 3.4 | Quick wins that users notice |
| 4 | 4.1 | Removes the "need another editor" gap |
| 5 | 5.0, 5.1 | Fixes the 8 fps webcam; completes the stub pane |
| 6 | 6.1, 6.2 | Record + stream together with service presets |
| 7 | 2.1, 2.2, 2.3 | Audio polish |
| 8 | 7.1 → 7.3 | The signature feature once the base is solid |
| 9 | 8.x | Largest change; needs the earlier phases' infrastructure |
| 10 | 9.x, 10.x | Automation, then hardening and GA |

*End of plan. Every Rust-side seam in this document comes from reading the code at `e048ec8`; nothing here has been compiled or run by the author of this plan. Re-check each seam (file, function, line) before implementing — the codebase moves quickly.*
