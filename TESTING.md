# TESTING.md — Full Testing & QA Matrix

**Version:** 2.0 · **Authority chain:** PRD.md (success metrics) → FEATURES.md (feature acceptance) → TESTING.md (verification gates)

**Current status (2026-11-25):** Active test suites run in CI (`.github/workflows/ci.yml`) and locally (`316` Vitest unit/component/UI-contract tests + Rust unit/integration + release performance harness). Manual multi-compositor hardware runs and `#[ignore]` hardware/soak gates track the remaining pre-GA verification items in §7 below.

---

## 1. Tools by layer (with the one-line reason)

| Layer                   | Tool                                                                                     | Why                                                                                                                  |
| ----------------------- | ---------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Rust unit + integration | **`cargo test`** (built-in) + **`tokio::test`** for async pipelines                      | Zero extra deps; async is real in capture/session code                                                               |
| Rust property tests     | **`proptest`** (dev-dep)                                                                 | Crop math, filename expansion, event coalescing are invariant-friendly — property tests find the boring bug          |
| Rust e2e (desktop)      | **`tauri-driver` + WebdriverIO** ⚠ _lowest-confidence area; limited to availability_     | Official Tauri a11y/WebDriver bridge; Linux-only, compositor-dependent → E2E is **manual-gate heavy**, not CI-heroic |
| Frontend unit           | **Vitest** (Vite-native)                                                                 | Same transform pipeline as the app; fast HMR-coupled runs                                                            |
| Frontend component      | **Vitest + @testing-library/react** (+ `jsdom`)                                          | Radix/shadcn tests want the a11y/query idioms                                                                        |
| Contract tests          | **Vitest against mock IPC** + a Rust parity table test                                   | The `lib/ipc.ts` ↔ `src-tauri/ipc/` mirror is the project's #1 silent breakage risk (API.md contract)                |
| File/video oracle       | **`ffprobe` CLI** via golden assertions; **`jq` + `sqlite3`** in shell e2e scripts       | Honest oracles: we assert on real bytes/stream truth, not on our own logs                                            |
| Performance             | `tracing` spans + scripted soak runs (`/usr/bin/time -v`, rss snapshot)                  | PRD §8 hardware-path metrics (<150 MB RSS, <0.5% dropped @1080p60, <50 ms A/V drift over 60 min)                     |
| CI                      | GitHub Actions (`ci.yml`) — fmt/clippy/tsc/vitest/cargo test on every PR                 | AGENTS DO #7 made real                                                                                               |
| Manual                  | A11y walkthrough, compositor matrix session (PLAN 7), screen-recorder probe alternatives | Wayland capture truth is human-verified per compositor                                                               |

---

## 2. What to test in each layer — priority order (critical paths first)

**P0 — the pipeline (money path):** capture frame → encode → write → row. Any failure here is total: `pipeline/mod.rs` state machine, `muxer.rs` crash safety, event throttles, `recording_*` commands end-to-end (mocked sources), library row finalization.
**P1 — contracts:** IPC payload parity (`types/ipc.ts` vs Rust), every API.md §1 error code produced by at least one test, DB schema ↔ migration files, `system_capabilities` gating of UI chips.
**P2 — per-feature acceptance:** the M1–M14 checklists (§3 tables).
**P3 — UI component states:** states per DESIGN §5 (focus rings, disabled, loading, reduced-motion), i18n-ish copy length, compact/standard/wide breakpoints.
**P4 — perf/soak:** RSS guard, event rates, 30-min soak, coverage report process.

---

## 3. Test-case tables per feature (P2, one per M–feature)

Legend: `type` = unit (U) / integration (I) / e2e-shell (S) / manual (M) / property (P).

### F-M1 Monitor capture

| Scenario                      | Input                            | Expected                                                               |
| ----------------------------- | -------------------------------- | ---------------------------------------------------------------------- |
| `m1.grant_flow` (S/M)         | select monitor 1 → grant         | preview updates; `source_select` resp capabilities match portal        |
| `m1.record_playback` (S)      | record 10s, monitor 2560×1440@60 | ffprobe: h264, 2560×1440, fps 60±0.5, duration 10s±0.5                 |
| `m1.deny_consent` (M)         | deny portal dialog               | education slot UI; `portal.denied` code; no crash; zero raw error text |
| `m1.unplug_mid` (I, mock)     | source lost event mid-take       | session → stopped-safe; row `ready`; MKV plays; user copy shown        |
| `m1.multi_monitor_pick` (S/M) | 2 monitors; pick #2              | frames only from #2 (pixel diff vs captured stills)                    |

### F-M2 Window capture

| Scenario                        | Input                        | Expected                                                                  |
| ------------------------------- | ---------------------------- | ------------------------------------------------------------------------- |
| `m2.window_only` (S/M)          | record single window         | ffprobe frames contain no wallpaper pixels (sample corners vs desktop EM) |
| `m2.window_closed_mid` (I)      | close window mid-take        | `source/lost` handling == monitor unplug; clean stop                      |
| `m2.unsupported_compositor` (I) | capabilities: `window:false` | chip disabled + tooltip; `source_select(window)` → `portal.unavailable`   |

### F-M3 Region capture

| Scenario                 | Input                                | Expected                                                                  |
| ------------------------ | ------------------------------------ | ------------------------------------------------------------------------- |
| `m3.crop_exact` (U/P)    | rect(120,80,1280,720) over 2560×1440 | output 1280×720 exactly; property: arbitrary valid rects crop identically |
| `m3.rect_invalid` (I)    | rect outside monitor / min <64px     | `capture.region_invalid` before start; UI inline error                    |
| `m3.one_stream` (I)      | 3 consecutive region recordings      | portal session count in log == 1                                          |
| `m3.locked_at_start` (I) | change rect mid-take                 | output keeps start rect (documented limit)                                |

### F-M4 Audio sources

| Scenario                       | Input                            | Expected                                                            |
| ------------------------------ | -------------------------------- | ------------------------------------------------------------------- |
| `m4.two_channels` (S/M)        | mic + desktop, speak & play tone | A/V sync ≤100ms across 10-min (ffprobe drift + manual listen)       |
| `m4.mute_byte_honest` (S)      | mic muted                        | ffprobe audio stream absent-or-silent for mic range; desktop intact |
| `m4.device_gone_mid` (I, mock) | mic device removed mid-take      | event `device/changed`; UI chip "device gone"; recording continues  |
| `m4.meter_rate` (U)            | synthetic meter flood            | coalescer output ≤30Hz measured in test harness                     |
| `m4.unknown_device` (I)        | `audio_set_channel` bad id       | `settings.invalid_value`; no partial state change                   |

### F-M5 Webcam PiP

| Scenario                        | Input                           | Expected                                                  |
| ------------------------------- | ------------------------------- | --------------------------------------------------------- |
| `m5.off_no_frames` (I)          | PiP shown, self_insert=false    | encoder input contains zero camera frames                 |
| `m5.pos_composite_parity` (S/M) | drag PiP to bottom-left, record | composited position == UI position (side-by-side compare) |
| `m5.prefs_roundtrip` (I)        | move/resize → restart           | shape/size/position restored from `ui_prefs`              |
| `m5.camera_busy` (I)            | device held by other process    | `capture.camera_unavailable` inline; slab state honest    |
| `m5.unplug_frozen` (I, mock)    | unplug with self_insert on      | last-frame freeze; session continues; `device/changed`    |

### F-M6 HUD

| Scenario                   | Input                    | Expected                                                  |
| -------------------------- | ------------------------ | --------------------------------------------------------- |
| `m6.floats_on_targets` (M) | full-HD window + HUD     | HUD above target app windows (compositor matrix recorded) |
| `m6.timer_stability` (I)   | mock tick 3600×          | no layout shift; width fixed at 60min+ (px snapshot e2e)  |
| `m6.keyboard_only` (M)     | tab-cycle all controls   | reach + operate stop/pause/flag; visible focus rings      |
| `m6.no_started_toast` (S)  | start recording          | zero "Recording started" toast events while HUD visible   |
| `m6.reduce_motion` (I)     | `prefers-reduced-motion` | pulse disabled; transitions opacity-only ≤100ms           |

### F-M7 Session controls

| Scenario                   | Input                         | Expected                                                 |
| -------------------------- | ----------------------------- | -------------------------------------------------------- |
| `m7.pause_stitch` (S)      | 10s, pause 10s, 5s, stop      | duration ≈15s±0.7; one continuous playable take          |
| `m7.flags_json` (I)        | 3 flags at 1s/4.2s/9s         | `chapter_json` offsets [1000,4200,9000]; HUD tick thrice |
| `m7.spam_idempotent` (I)   | rapid pause-pause / stop-stop | `ipc.bad_state` extras; single toast; no orphan segments |
| `m7.flag_clamp` (U)        | flag at 40ms                  | offset=0; second flag same ms → +1                       |
| `m7.crash_kill9_pause` (S) | kill -9 mid-pause             | MKV playable; row `ready                                 | missing`; boot library shows file status honestly |

### F-M8 Encoders

| Scenario                             | Input                      | Expected                                                          |
| ------------------------------------ | -------------------------- | ----------------------------------------------------------------- |
| `m8.autoselect_vaapi` (S/M)          | Intel/AMD box              | chip vaapi; log agree; row encoder=vaapi                          |
| `m8.broken_nvenc_fallback` (I, mock) | nvenc init fail            | chain → next; UI zap-off notice; recording succeeds               |
| `m8.all_fail` (I, mock)              | all three fail             | `encoder.unavailable` + `encoderChain` details; honest copy       |
| `m8.force_flag` (I)                  | `SSP_FORCE_ENCODER=x264`   | honored + logged deviation                                        |
| `m8.force_unavailable` (I)           | forced backend init fail   | `encoder.unavailable` + `details.forced`; NO silent x264 fallback |
| `m8.row_truth` (I)                   | stop after fallback        | row `encoder` = actual used                                       |
| `m8.vaapi_real_take` (S, 7.4)        | usable `/dev/dri/renderD*` | ffprobe h264/yuv420p in MKV and fragmented MP4; chip `vaapi`      |

### F-M9 File output

| Scenario                         | Input                                                      | Expected                                                                                                                                                                                                                        |
| -------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `m9.crash_three_boundaries` (S)  | kill -9 @ start/mid/pause                                  | three MKVs playable (PRD M9 core)                                                                                                                                                                                               |
| `m9.remux_default` (S)           | stop, remux ON                                             | `.mp4` row created; tmp `.mkv` removed; if OFF → `.mkv` row                                                                                                                                                                     |
| `m9.collision` (U)               | same-second save ×2                                        | `-1` suffix; content intact; never overwrite                                                                                                                                                                                    |
| `m9.disk_full` (I, mock fs)      | inject ENOSPC                                              | `disk.no_space`; guidance copy; no orphan trash                                                                                                                                                                                 |
| `m9.dir_gone` (I)                | dir deleted between records                                | recreate-if-possible else `path_unwritable` + dir-fix offer                                                                                                                                                                     |
| `m9.pattern_overflow` (U)        | maximal pattern/long dir                                   | fs-safe truncation; no silent rename                                                                                                                                                                                            |
| `m9.eof_finalize` (U)            | child `ssp-mux` fed real packets, then stdin EOF           | ffprobe reads a h264 stream with duration; trailer written without a finalize message                                                                                                                                           |
| `m9.parent_death_stdin_drop` (U) | drop the parent's `ChildStdin` mid-take, no finalize frame | child finalizes a probeable file (fd teardown simulation); real killed-parent SIGKILL gate remains manual                                                                                                                       |
| `m9.chapter_native_tags` (U)     | `Chapter` frames through `ssp-mux`, EOF finalize           | `ffprobe -show_chapters` sees title/start from the DB JSON projection (`chapter_frames_produce_native_chapter_tags`, `flags_are_projected_as_native_chapters_with_additive_count`)                                              |
| `m9.gapless_split` (U)           | duration threshold crossed mid-take (`Split` frame)        | two separately probeable segment files, no dropped frames, ordered `segment_json` with `updated_at` on mutations (`split_writes_two_gapless_probeable_segments`, `auto_split_writes_gapless_segments_and_ordered_segment_json`) |

### F-M10 Settings

| Scenario                  | Input                        | Expected                                                   |
| ------------------------- | ---------------------------- | ---------------------------------------------------------- |
| `m10.roundtrip_all` (I)   | set every control → restart  | values intact (TOML readback audit)                        |
| `m10.broken_toml` (I)     | invalid hand edit            | `settings.schema_mismatch`; old vals kept; human copy      |
| `m10.session_lock` (I)    | open settings mid-recording  | session-sensitive rows disabled + "applies next recording" |
| `m10.invalid_payload` (I) | `settings_set` bad frameRate | `settings.invalid_value`; no partial write                 |

### F-M11 Presets

| Scenario                 | Input                        | Expected                                   |
| ------------------------ | ---------------------------- | ------------------------------------------ |
| `m11.output_effects` (S) | record @youtube vs @smallest | ffprobe dims/fps/bitrate deltas as defined |
| `m11.default_seed` (I)   | fresh profile                | presetId = "youtube" (DB seed)             |
| `m11.unknown_preset` (I) | start presetId="nope"        | `settings.invalid_value`                   |
| `m11.copy_language` (M)  | inspect UI                   | zero CRF/CBR/CQP strings (grep gate in CI) |

### F-M12 Shortcuts

| Scenario                   | Input                              | Expected                                         |
| -------------------------- | ---------------------------------- | ------------------------------------------------ |
| `m12.global_toggle` (S/M)  | hotkey while unfocused app focused | toggle-record fires (KDE reality + matrix notes) |
| `m12.taken_combo` (I)      | register already-used combo        | denied → surfaced in UI + log, never swallowed   |
| `m12.portal_absent` (I)    | capabilities globalShortcuts=none  | tray parity + capability panel copy; no crash    |
| `m12.mid_pause_hotkey` (I) | hotkey spam during pause           | same idempotence as F-M7                         |

### F-M13 Indicator consistency

| Scenario                        | Input                  | Expected                                               |
| ------------------------------- | ---------------------- | ------------------------------------------------------ |
| `m13.no_os_indicator_touch` (S) | grep audit             | zero calls to draw/suppress system indicator           |
| `m13.no_double_indicator` (M)   | run on KDE (native UI) | HUD secondary treatment; no red duplication near clock |

### F-M14 Library

| Scenario                       | Input                      | Expected                                                      |
| ------------------------------ | -------------------------- | ------------------------------------------------------------- |
| `m14.page_speed` (S)           | 150 rows seeded            | 50-row page < 300ms; `EXPLAIN QUERY PLAN` shows index use     |
| `m14.soft_delete_audit` (I)    | delete recording           | grid hides row; DB row remains (`deleted_at` set)             |
| `m14.file_gone` (I)            | rm file on disk            | card → `missing` state with honest copy + retry               |
| `m14.filter_sort_contract` (I) | whitelist sort + junk sort | whitelist works; junk → typed error; matches API §2.4 exactly |
| `m14.kbd_navigation` (M)       | arrow-key roving           | grid reachable without pointer; a11y §7                       |
| `m14.upsert_path` (I)          | duplicate path insert      | row upserts, no dupes (DB UNIQUE + pipeline code)             |

---

## 4. Edge cases & negative tests (cross-cutting)

- **Invalid input:** every command gets a malformed-payload test through the typed `lib/ipc.ts` boundary — unknown fields ignored (MINOR-version forward tolerance, API §5), missing required → typed error, wrong types → `settings.invalid_value`-family. Property tests (`proptest`) fuzz region rects, naming patterns, meter floods.
- **Unauthorized access:** model is "single-user local app," so "unauthorized" = **IPC surface defense**: commands reject out-of-context callers (window id ≠ main window per capability law), Tauri capability deny-by-default, and a test asserting the HUD window can invoke only session commands (`recording_*`) — not `library_delete` or `settings_set` (API §2 Auth column made real).
- **Network failure:** the app has no network (CSP denies remote). Negative: supply a webview trying `fetch` → blocked; events from broken compositors Manifest as the portal/pipewire errors covered in M1/M2 tables — never timeouts-as-crashes.
- **Resources:** disk full (mock fs), permissions traps (`disk.path_unwritable`), DB locked (WAL reader discipline), DB mainline renaming under concurrent write, camera busy.
- **Time/sequence:** pause at pause; suspend/resume mid-take; hotplug storms (debounce assertions); 60min+ drift checks.
- **A11y as a negative gate:** color-only state detection fails review — every state must pass the icon+text+shape redundancy test (DESIGN §7.4).

---

## 5. Test data & mocking strategy

- **Sources:** they're all trait objects (`capture::CaptureSource`), so runs use stacked synthetic sources: mono-color frames, moving-gradient frames (sync tests), "glitch" frames (drop every Nth), variable-SR audio generators, fake V4L2 (device file never touched in CI). The real portal path is only exercised on manual/S-tier runs.
- **Encoders:** all three backends implement the same trait `Encoder`, so the session worker holds `Box<dyn Encoder>`; no `NullEncoder` is needed on the video path (the real x264 backend is the CI oracle). `hw_vaapi` self-skips when no usable DRM render node exists, and runs a REAL ffprobe-verified take when one does (Phase 7.4); `hw_nvenc` compiles and probes, but stays _manual-matrix_ until an NVIDIA host is available (no performance claim). Hardware gates use the same `EncodedPacket` pts tap as the A/V drift meter (`stats::packet_probe`, test build only).
- **Filesys:** tempdirs (`tempfile` crate) per test; mock fs layer for ENOSPC/EPERM injection keeps the failures deterministic.
- **DB:** real SQLite in a per-test tempdir through the real migrations (DATABASE §8 — the `user_version` runner is itself tested); fixtures are SQL fixtures from DATABASE §7, not hand-built objects.
- **IPC:** frontend tests run against a typed mock store implementing `lib/ipc.ts` interface (the contract), with fuzzed event firing; contract parity is asserted by a shared JSON schema generated per version (kept in `src-tauri/ipc/schema.json` and imported by `types/ipc.ts`) — drift = instant red CI.
- **Recordings fixtures:** five golden MKV/MP4 files (different containers, code rates) in `src-tauri/tests/fixtures/`, committed at real but tiny sizes, used as ffprobe/feed inputs.
- **Time:** injectable clock into session controller (`tick` independence from wall time) — pause-stitch tests are deterministic to ms.
- **Compositor truth:** `docs/portal-support.md` is the fixture-ish artifact — the manual matrix (M1/M2/M6/M12/M13) results get logged there per COMPOSITOR; CI covers mocked paths only, manual covers hardware truth.

---

## 6. Coverage targets & commands

**Targets (measured at PR level, no vanity):**

| Area                               | Target                           | Rationale                                       |
| ---------------------------------- | -------------------------------- | ----------------------------------------------- |
| Rust pipeline/encode/capture/state | ≥ 85% line, ≥ 80% branch         | the money path deserves the floor               |
| Rust ipc + settings + library      | ≥ 80%                            | thin glue, high contract risk                   |
| Frontend stores + ipc + errors     | ≥ 85%                            | projection layer                                |
| UI components                      | (not % — state coverage instead) | every §5 state asserted somewhere (manual + JS) |
| Overall hard floor                 | 80%                              | never gate a PR on a delta < 2pp                |

**Commands (live & CI-verified):**

```bash
# Full pre-PR / CI parity gate (Frontend Linear check + TS + ESLint + Vitest + Build, plus Rust fmt/clippy/test both feature sets)
npm run check:linear && npm run typecheck && npm run lint && npm test -- --run && npm run build
cd src-tauri && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test
cd src-tauri && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --no-default-features

# Release tag gate (release.yml `validate-lock` job, needed by the packaging job)
cargo metadata --locked --manifest-path src-tauri/Cargo.toml --format-version 1 > /dev/null

# Hardware / manual-gated tests (#[ignore]d in CI)
cd src-tauri && SSP_LOG_LEVEL=debug cargo test -- --ignored --nocapture

# Frontend unit tests (contract or component focus)
npm test -- --run src/lib
```

**Reporting:** CI publishes coverage summary; regressions > 2pp are review-blockers; per-feature table updates ticked alongside FEATURE loop PRs.

---

## 7. Manual QA & Pre-Release Status Checklist

Run on: KDE Plasma Wayland (tested baseline), Arch + Hyprland, Fedora, plus niri/MangoWC smoke pass. Update `docs/portal-support.md`.

**Install & packaging (`nfpm` — `.deb` / `.rpm` / `.pkg.tar.zst`)**

- [x] Local `cargo metadata --locked` consistency check passes; `ci.yml` runs it on every main commit and `release.yml` gates the reusable packaging workflow on it (exercised by the beta.7 and beta.8 tag runs)
- [x] Phase 14.2 automated companion gates: loopback-only bind (no WAN address), real local WebSocket handshake + `tools/list` + two-call batch + subscribed `recording/tick` event frame, fail-fast batch bounds (1–32 calls), §1 error shape, and settings `remote` defaults/validation. UDS §7 same-uid check unchanged; WS has no uid check (AF_INET has no `SO_PEERCRED`); trust boundary is loopback + Origin/Host rejection + per-run token (audit S1).
- [x] Audit Phase 4 delete gates: trash-mode delete moves media+segments+thumbnail to XDG Trash with freed-bytes accounting (missing files are no-ops), library-only mode leaves files untouched, recording rows refuse both modes, collision suffixes in Trash.
- [x] Audit Phase 3 module-safety gates: world-writable/symlinked module dirs refused, unpinned and hash-changed `.so` files refused (fail-closed), `ParamSpec` null-name/inverted-range rejection, fixture cdylib still loads+processes with recorded pins.
- [x] Audit Phase 1 security gates: WS handshake with `Origin` → 403, foreign `Host` → 403, first-frame token required (unauthenticated client closed before any tool), bounded-queue overflow policy (meters drop, other topics disconnect), HUD capability minimality (`hud.json` lacks create-webview/dialog/destroy), explicit release secrets + SHA-pinned actions, `cargo audit` job.
- [x] Phase 14.2 live companion proof (2026-12-08, packaged beta.7): external Node WebSocket client against `127.0.0.1:8765` — six tools listed, real status snapshot, two-call batch both `ok`, unknown tool → `ipc.unknown_command`, `recording/tick` subscribe acked (`PASS`, exit 0; listener confirmed loopback-only via `ss`). Still human-gated: `start_recording` batch leg (portal consent) and a live tick frame during a take.
- [x] Phase 8 live Starship proof (2026-12-09): installed SSP published `$XDG_DATA_HOME/starship/plugins/ssp.json` + UDS socket at boot; raw socket client received `starship/hello`, six-tool `tools/list`, real `ssp.capture.status`, `ping`, unknown tool → `-32601`; Starship Control GUI Connected Apps showed ScreenStudio Pro `v0.1.0-beta.8` as Live GUI over Unix socket (SO_PEERCRED) with 0.14 ms round-trip ping, and its log scanned 1 manifest from the plugins dir.
- [x] Phase 9 live kill/seek proof (2026-12-10, installed beta.10): GUI recording SIGKILLed mid-take (parent exit 137); `ssp-mux` finalized via EOF — 17.96 s h264+aac, ffprobe-clean; `mpv` IPC absolute seeks to 25/50/75/95% landed within 1 s and a 50% `screenshot-to-file` rendered real frame content (HUD at 0:09). PASS.
- [x] 11.1 multitrack live gate (2026-12-10, installed beta.10): `capture.audioTracks` mic→0/desktop→1 (Audio settings UI verified Track 1/Track 2); companion-started take finalized clean (18.61 s, 1,115 frames) probing video + **2 independent AAC streams** with matching per-source `audioJson` track indices. PASS (in-tree two-track unit test remains `#[ignore]`d over libavformat non-monotonic-dts warnings only — live MP4 path finalizes fine).
- [x] Companion token probe, hardened protocol (2026-12-10, installed beta.10): raw handshake with browser Origin → 403, foreign Host → 403, no Origin → 101; no-auth and wrong-token first frames rejected (socket closed); correct token → `auth-ok`, six tools listed, real `ssp.capture.status`, unknown tool → `ipc.unknown_command`, `recording/tick` subscribe acked. PASS. `start_recording` leg also proven live the same day (KDE screencast consent granted via agent-desktop → take ran → `stop_recording` finalized clean).
- [ ] Global hotkey live activation (PARTIAL, 2026-12-10): Settings → Apply shortcuts → KDE portal dialog grants with `toggle_record` assigned Ctrl+Alt+R in-dialog (the preferred `Super+Shift+R` displayed as None. Code chunk 1 (2026-12-10) landed the `Super+`→`Meta+` portal-trigger translation + listener reconnect loop, but the KDE dialog still shows None for all three on retest (likely conflict-reset/manual-assign UX), so manual in-dialog assignment remains required on KDE; Super+Shift+R also conflicts with Spectacle on this host). Physical press #1: Activated → Start → monitor source selected (PASS). Press #2: no Activated signal observed (unresolved — needs a physical re-press against the reconnect fix to prove). Synthetic keys cannot trigger KGlobalAccel here (XTest bypasses the grab; agent-desktop `press` needs Mutter RemoteDesktop, absent on KDE).
- [x] 12.2 monotonic latency assertion (2026-12-10): `LatencyTrace::is_monotonic` (CTS≤FER≤FERC≤PIR) + `LatencyMeter` violation counter; unit tests over ordered sequences (0 violations) and backwards traces (counted). PASS.
- [x] 12.3 empirical benchmark runner (2026-12-10): real per-backend 720p encode throughput (90 synthetic frames/backend) feeding `pick_fastest`, wired into `autoconfig_recommend` with capability fallback. Live on this Intel host: VAAPI 268 fps, x264 196 fps, NVENC unavailable (no sample). PASS.
- [x] IEC fader taper (2026-12-10): `channel_gain` square law `(level/100)²` (0→0, 50→0.25, 100→unity, clamped, monotonic); API §2.2 documents the mapping. PASS (unit).
- [x] 13.3 dual-output live sync (2026-12-10): Dual output on (inspector toggle persisted `dualOutput=true`); take produced main 1920×1080 (17.146 s) + vertical 606×1080 (17.079 s) — 67 ms duration delta, both ffprobe-clean. PASS.
- [x] 13.2 replay buffer + HUD save (2026-12-10): with `replayEnabled=true`, HUD Save-replay wrote `replay-*.mkv` of exactly 30.02 s (buffer window). Two bugs found+fixed live: HUD webview never loaded settings (button never rendered — now seeds `settings_get("capture")` at boot), and replay mux died on non-monotonic DTS (now sorted/rebased/clamped via `replay::mux_order`). PASS.
- [x] 14.1 external cdylib live gate (2026-12-10): sample invert plugin compiled from the in-tree fixture with bare rustc, SHA-256-pinned in `[[modules]]`, loaded by the app and applied to every frame (extracted frame is a photographic negative). PASS. (Note: appending `[[modules]]` while the serializer's top-level `modules = []` key exists breaks TOML load → settings fall back to defaults; remove the duplicate key.)
- [x] 12.1 synthetic-load verification (2026-12-10): 8× CPU hogs during a 30 s take — baseline dropped counter flat at 178911 (cumulative incl. preview era), load window +48 drops with fps sagging 60→49 and `dropClass` flipping `none`→`encoder`; clean stop. PASS (classifier evidence via stats trajectory; banner itself lives in the main window, hidden during takes). **Visual leg update (2026-12-10):** live banner screenshot not captured — under CPU saturation this host's capture pull-throttles (fps 60→21–36, **0 counted drops**, so `dropRatio` never reaches the banner threshold), and extreme saturation (12 hogs + x264) starved the mux child to death (`movenc` assertion + broken pipe, partial file kept — saturation-robustness observation, separate follow-up). Banner rendering is now deterministically unit-proven (`src/lib/format.test.ts`: both banners at ratio ≥0.5, omitted below/`none`, LUFS/TP formatting). The earlier +48-drops run remains the live classifier evidence.
- [x] 10.1 DMA-BUF CPU measure (2026-12-10): `SSP_DMA_BUF=1` vs off, 15 s 1080p60 VAAPI takes, main-pid CPU from /proc — on 53.2% vs off 51.5% of one core: **no measurable benefit on this host**; no modifier/import log lines either way, so zero-readback engagement remains unproven.
- [ ] 11.2/11.3 mic-path live gates (BLOCKED 2026-12-10): virtual-mic chain proven outside the app (`pw-cat` and ALSA-default `arecord` both capture the test signal at −12.6 dBFS mean), but SSP's CPAL default input delivered exactly 0.0 peaks across 140 meter frames and mic-only/multitrack mic tracks contain zero packets — CPAL's ALSA default device does not follow the PipeWire default source here. Fix landed 2026-12-10 (code chunk): `pick_default_mic_ordinal` prefers the ALSA `default` PCM, then PipeWire/PulseAudio server devices, then the first real device — never the discard/null placeholder; chosen device logged at info; audio worker now pads silent chunks for dry/lagging tracks (regression test `dry_mic_track_still_emits_silent_packets`). Live re-gate attempted 2026-12-10: device selection now logs the PipeWire server device and pactl shows the stream linked to the virtual monitor (not corked, 100%), yet the new first-callback diagnostic never fired and meters stayed exactly 0.0 across 339 frames; a standalone CPAL replica (same device/config/thread/fold+resample) captures the signal at peak 0.65 — fault is in-process CPAL delivery, still blocked. Diagnosis follow-up same day: mid-take `pw-top`/`pactl` show NO mic stream node in the graph at all (only the native desktop-audio stream), and `cpal-mic` thread CPU stays 0.00 — the ALSA stream never materializes its PipeWire node inside the app process (standalone replica does). Next step candidate: native PipeWire mic capture mirroring `start_desktop`. **Resolved 2026-12-10:** native PipeWire mic capture landed (`start_mic` → `mic_pw_run_loop`; `cpal` dependency removed; saved CPAL mic ids fall back to the default source with a warning) — first callback fires live (`frames=2048 rate=48000`), meters peak 0.52 on the virtual-mic rig. 11.3/11.4 gates below PASS on it; the 11.2 RNNoise numeric A/B with a tone surrogate was inconclusive (RNNoise suppresses the 400 Hz surrogate itself), so the human speech/listen leg remains open.
- [x] 11.3 ducking live A/B (2026-12-10): virtual rig — 200 Hz voice bursts into the virtual mic (`sspvirt_src`), constant 1000 Hz tone on the default sink. Settled-window Goertzel measurement (50 ms windows, burst-state required on consecutive windows): duck-on tone 0.0783 quiet vs 0.0225 loud = **10.8 dB duck** (design depth 12 dB); duck-off control take 0.3 dB. Ducker transition debug log confirms engagement (mic_rms 0.316 during bursts, gain →0.25). PASS. (Earlier 250 ms median-window readings were measurement artifacts — burst-straddling windows + intermittent ring pops — not a product fault.)
- [x] 11.4 collision guard live (2026-12-10): `micDeviceId` == `desktopDeviceId` == `mic_ssp-2` (virtual mic, node 88). Recording started and finalized `ready`; log WARN "mic and desktop resolve to the same node; muting desktop"; meters `deskPeakMax=0` with `micPeakMax=0.52`; file carries voice (200 Hz) with the 1000 Hz desktop tone absent (p90 0.0019 vs 0.0783 unmuted); DB `audio_json` has `collisionMuted:true`. Bug found+fixed en route: equal pinned ids previously hard-failed the take in `resolve_sink_node` (mic wire ids never match sink ids) — on collision the desktop leg now follows the default sink at zero gain. PASS.
- [x] 11.4 LUFS/true-peak live check (2026-12-10): stats stream over two takes on the virtual rig. (a) 1 kHz@0.5 → 18 kHz@0.95 desktop segments: `truePeak` tracks to 0.938 (−0.55 dBFS) in the HF segment; integrated `lufs` −6.65 during the 1 kHz segment (theory ≈ −6.7 for stereo 0.5-amp sine) settling to −7.10 overall. (b) Inter-sample proof: 12 kHz sine at 45° phase, amplitude 0.9 — every sample lands at ±0.6364 (meter `deskPeak=0.63635254`) while `truePeak` reads **0.9090**, i.e. **+3.10 dB** of inter-sample overshoot detected (theory +3.01 dB). PASS.
- [x] Ponytail-audit fixes 1–5 (2026-12-27): (1) mux pipe writes deadline-bounded (O_NONBLOCK + poll, 5 s) + stalled-pipe regression test; live synthetic take clean post-fix (561 packets, durations matched). (2+3) broadcast retry: structured `retryable` flag decides terminal, 10-failure cap, sustained-live reset (policy test extended). (4) five unused deps removed (thiserror/anyhow/v4l2r+camera feature/proptest; @dnd-kit/modifiers/@ui-sdk×2/motion) — lockfiles synced, `npm ci` resolves. (5) settings persist atomic via temp+rename. Findings 6 (session.rs split) and 7 (nightly soak) deferred by design. PASS.
- [x] A0.3 synthetic source + verify helpers (2026-12-14): `SyntheticSource` (feature `synthetic-source` / `SSP_SYNTHETIC_SOURCE=1`, wall-domain pts like portal producers) with deterministic BGRA content (gradient + burned-in tick counter + red 32×32 marker at (16,16)); golden-frame compare helper (tolerance + diff PNG on failure). `scripts/verify/`: assert-codec/duration/keyframes PASS + deliberate-fail cases both directions. Headless live gate (no portal dialog): 12 s synthetic take → h264, video 11.933 s / audio 11.904 s, marker pixel (253,0,0) at frame 10 (32,32), wrong-colour FAIL as required. PASS. **Side-fix:** dual-source mix pacing (worker emitted per-ring slices → ~2× audio packets); paced to the 10 ms window tick with ≥8-window backlog burst — dual-source now 559 packets/~11.9 s (was 1123/~24 s class). 4 synthetic unit tests + session suite green.
- [x] Saturation mux robustness (found 2026-12-10, fixed 2026-12-11): under extreme CPU saturation an x264 take died with `Assertion next_dts >= 0 failed` in libavformat's movenc (ssp-mux child abort → broken pipe → `disk.write_failed`). Root cause: encoder packets reach the muxer with negative/backwards stamps at take start (x264 B-frame reorder vs zero-based pts, AAC priming, session-anchor races under load) and were written unclamped. Fix: `TimestampNormalizer` in `pipeline/muxer.rs` — one common per-take offset from the first batch's minimum stamp (A/V sync preserved), per-stream monotonic dts with pts ≥ dts, applied in both the in-process and subprocess muxers; `ssp-mux` additionally clamps rescaled stamps to ≥ 0 (defense in depth). 4 unit tests. Live re-verification: x264 take under sustained 12-hog load finalized clean (611 frames, no assertion, H.264+AAC probe clean, first pts/dts = 0/0 both streams). PASS.
- [x] Audio container-duration stretch (found 2026-12-11, **fixed** same day): ffprobe showed **video** durations correct but **audio** ~1.5–2.5× long (18.112 s audio in a 12 s take; packet count 850 vs ~562 expected, median pts delta exact 0.021333 — extra *packets*, not wrong stamps). Root cause bisected live with temporary counters (since removed): desktop producer correct (524,288 frames / 11.0 s @48 kHz), worker pops correct (527,360 frames), but encoder received 786,432 frames — the wholly-dry pad (`run_audio_worker`, added 2026-12-10) fired on every momentary dry poll between 21 ms PipeWire quanta, inserting silent chunks on top of real audio at up to 1 per callback period. Fix: dry pad now gated on **250 ms of continuous no-production** (genuinely dead device); chunk-index pts keep padded spans on the anchor clock. Live re-verification: desktop-only take 562 packets, audio 11.968 s vs video 11.923 s; mic-only take 563 packets, audio 11.989 s vs video 11.974 s (both were 838/~17.9 s class pre-fix). Introduced with the dry pad on 2026-12-10 (post-beta.10 tree). PASS.
- [x] 16.5 local broadcast leg + stream tools (2026-12-11): API 1.16.0 adds `ssp.stream.status/start/stop` to the shared §7/§8 dispatcher (mirrors `stream_*` IPC exactly; `broadcast::start` extracted as the one entry). Live gate over the loopback WS companion with an ffmpeg RTMP listener: `tools/list` shows 9 tools → start → `live` at 2883 kbps → listener killed (drop 1) → backoff reconnect to listener 2 → `live`, zero `stream/ended` → drop 2 → reconnect to listener 3 (`live`) → stop via tool → exactly one `stream/ended`, phase `idle`. All three receivers carry H.264+AAC (leg-3 duration 11.089 s). PASS. Real-provider verification remains the human gate (presets stay disabled).
- [x] Long-take latency overflow (found live 2026-12-10, fixed): recording worker panicked at ~3 min (`LatencyMeter` u64 sums) because `total_us` mixed recording-relative CTS with epoch-µs FER/FERC (~1.7e15/packet). CTS now stamped in the wall domain at dequeue and all meter sums saturate; regression test feeds near-u64::MAX traces. PASS.
- [x] Clean-container install/uninstall verification across Ubuntu `.deb`, Fedora `.rpm`, and Arch `.pkg.tar.zst` (desktop entry, icon, launcher) — **DONE 2026-12-11:** published beta.10 assets checksum-verified + extracted/content-verified (`docs/release-audit.md` §9), then full container passes (rootless Docker 29.10.2): Ubuntu 24.04 install → ldd 0-missing → `--version` beta.10 → clean uninstall, plus beta.9→beta.10 over-install upgrade leg; Fedora install/`--version`/uninstall clean; Arch (`pacman -Syu` + `-U`) install/`--version`/uninstall clean. PASS on all legs.
- [ ] Fresh profile `install → first saved file` timed (<60s target, PRD G3)
- [x] About pane dynamically displays `tauri.conf.json` version and `ipcContract` (pinned mirror in `types/ipc.ts`)

**Recording core & audio**

- [x] Monitor recording + KDE portal consent + ffprobe playable MKV/MP4 + SQLite `library.db` row (live KDE verified)
- [x] Pause/resume live take excludes paused time & audio A/B mute verified on KDE (Phase 2 live gates, 2026-11-17)
- [x] MKV crash-tolerance verified automatically (`mem::forget` / `avio_flush` ffprobe test); Phase 9.2 `ssp-mux` EOF finalization + `ChildStdin`-drop simulation green — automated killed-parent `SIGKILL` proof passes (see the Phase 9 gate line below); `mpv` full-seek playback remains the human gate
- [x] DESIGN v7.0 shell gates: sidebar collapse persistence, workspace/menu navigation to settings sections, vertical LED meter rendering from `recording/meters`, stats-rail sparklines/RSS from `recording/stats` (API 1.12.0), compact stacking, and `check:linear` under the v7.0 geometry law.
- [x] Phase 9.3 automated gates: native chapter tags via `ffprobe -show_chapters`, two gapless probeable segments with ordered `segment_json`, settings threshold bounds, and IPC 1.8.0 contract parity (contract now 1.11.0 after the beta.5 documentation sync, Phase 14.2's loopback bridge, and Phase 14.1 routing + properties UI).
- [x] Phase 9 automated SIGKILL gate: `sigkill_parent_leaves_probeable_file` re-execs the test harness, kills the real parent with `kill -9`, and ffprobes the orphaned `ssp-mux` child's finalized file. `mpv` full-seek playback remains a human gate.
- [x] VAAPI real encoding verification (2026-11-25, TigerLake Iris Xe): real `h264_vaapi` take ffprobed as h264/yuv420p in MKV and hybrid MP4; release perf take measured 0% steady drops, 126 MiB RSS, 10.6 ms A/V drift (PRD §8 short-take gates pass). Shortened soak (5 × 60 s) held 0 drops/take, 113–128 MiB RSS and 10.66 ms drift with flat threads.
- [ ] NVENC real encoding verification — compiles and probes, but this host has no NVIDIA device; needs an NVIDIA test machine (no performance claim here)
- [ ] Multi-compositor live runs (Hyprland, niri, MangoWC, X11) for Window/Region capture, HUD overlay stacking, and GlobalShortcuts — **scoped 2026-12-11:** host inventory shows only the KDE/plasma session + gtk/kde portal backends installed (no Hyprland/niri/MangoWC/sway/cage/weston/labwc binaries anywhere); rows cannot be observed here without installing compositors + backends and running live sessions. App-side gating verified by inspection (`windowCapture` only on kde/plasma desktop strings; screencast always offered). Full scope + per-compositor checklist in `docs/portal-support.md` §"Host inventory & matrix scope". Remains a human/session gate.

**UI, accessibility & Linear lock**

- [x] Unified Linear UI lock passes `npm run check:linear` (zero blur, translucency, dark-mode shadows, macOS CSD dots, pill clutter, or raw component hex)
- [x] Dark & Light theme verification across Record / Library / Settings at `1280×800` and `1024×640` with zero horizontal overflow
- [x] `prefs_set` / settings TOML roundtrip, focus outlines, reduced-motion rules, and human-only `CoreError::*` `userMessage` audit (verified in Vitest + inspection)
- [x] Repeated-take 30-min memory soak on VAAPI (2026-12-08: 30×60 s, 0.0019% steady drops, drift ~10.7 ms/take flat, post-trim RSS 88–139 MiB falling trend, threads flat at 2)
- [x] Single continuous 60-min take on VAAPI/Intel (2026-12-09, audit Phase 5): duration 3,600,006 ms, steady drops 0/215,955 (0.000%), A/V drift 10,667 µs (~10.7 ms < 50 ms), peak RSS 151,508 KiB (~148 MiB < 150 MB) — PRD §8 met on Intel/VAAPI; NVENC leg still needs NVIDIA hardware
- [ ] Screen-reader smoke test and native HUD webview focus pass across Wayland compositors
