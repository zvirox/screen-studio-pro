# DESIGN.md — ScreenStudio Pro Design System

**Version:** 7.6 · **Date:** 2026-12-09 · **Status:** **FINAL & LOCKED**

**v7.6 (featured-card revision, approved 2026-12-09):** Dashboard shortcuts become featured cards (explicit user overrule after reviewing the VoiceStudio card design): one categorical series hue per card placed warm/cool checkerboard, with fixed opaque colour-mix tints derived from §2 tokens for border, background, chip fill and graphic (no alpha literals, no gradients, no green/teal), and 16px card / 12px chip radii scoped to featured cards only. Palette values, the six-app shared token files, and flat-opaque law elsewhere are unchanged — tints are derived in-component and gated by `check:linear` (§5).

**v7.5 (approved 2026-12-08):** The supplied workspace prototype and phased implementation plan govern navigation, studio composition, and utility pages. Live values come from the app. The existing theme tokens apply in both themes.

**v7.0 (layout revision, 2026-12-08):** replaces the v6.1/v6.2 top-NavBar tri-panel geometry with the approved sidebar shell: a collapsible left sidebar (workspaces + menu + capture inspector), a center dashboard (16:9 preview with region selection, mixer deck below it), and a right stats rail. The palette, token exceptions, typography, primitive geometry (8/6/4px), and flat-opaque law of v6.1/v6.2 are **unchanged** — this revision changes layout regions only. Approved by explicit user overrule of the v6.2 lock after reviewing interactive mockups (sidebar shell, vertical LED meters, stats rail, compact breakpoint). **v6.2 (additive, 2026-12-06)** added the Modules settings section (14.1) as an 8th rail item, reusing existing controls with no new style.

**Authority:** PRD.md (product scope) → PRODUCT.md (brand feel) → **this file (visual law)**  
**Lock Rule:** The **Unified Linear-Style Design System** is finalized and locked to the palette and token exceptions in this version. Layout, typography, component geometry, and interactions remain unchanged. No frosted glass, translucent surfaces, pill buttons, extra shadows, or macOS traffic lights are permitted. Automated enforcement runs on every check via `npm run check:linear` (`scripts/check-linear.mjs`).

---

## 1. Brand Feel & Core Visual Law

**Feel:** High-density, crisp, flat-matte Linux desktop engineering studio inspired by Linear. Built for clarity, low cognitive overhead, and effortless contrast across **Dark** (default) and **Light** modes (`html[data-theme="dark|light"]`, persisted under `localStorage["ui-theme"]` and applied before first paint in `index.html`).

### Non-Negotiable Principles

1. **Flat Opaque Surfaces:** All chrome, decks, cards, drawers, modals, popovers, and HUDs use opaque surface tokens separated by `1px` structural borders (`--border`, `--border-strong`). `backdrop-filter: blur(...)`, translucent surface fills, Tailwind `/opacity` modifiers on surfaces/text/borders, and glow effects are forbidden. Only the scrim, chart-fade, and card-shadow tokens listed in §2 may use alpha colors. The sole derived-tint exception is the dashboard featured card (§4.2): opaque `color-mix(in srgb, var(--series-hue) N%, var(--bg-surface) | var(--bg-surface-2) | var(--border))` washes computed from §2 tokens only — no alpha literals, gradients, or translucent fills.
2. **Dark Default, Light Parity:**
   - Dark mode uses the single card elevation token `--shadow-card`; no other shadows are permitted. Focus rings use crisp `outline: 2px solid var(--primary-text)`.
   - Light mode uses the same token for subtle hairline card elevation.
3. **Hero 16:9 Canvas:** Screen preview uses a native 16:9 container on `--hero-canvas-bg` (an alias of `--bg-app`) with `1px` `--border`, `8px` corners, zero blur, and zero shadow. Overlays (webcam PiP, region drag-rect) render directly inside this frame.
4. **Minimal Structural Rounding & Zero Pills:**
   - Cards & containers: `8px` (`rounded-md` / `--radius-md`)
   - Buttons, inputs, tabs, select menus, switches: `6px` (`rounded-sm` / `--radius-sm`)
   - Chips, tags, badges, progress bars, tooltips: `4px` (`rounded-xs` / `--radius-xs`)
   - Featured dashboard cards only (§4.2): `16px` (`rounded-featured` / `--radius-featured`) cards and `12px` (`rounded-featured-chip` / `--radius-featured-chip`) icon chips. Every other card, container and chip keeps 8/6/4px.
   - Pill shapes (`rounded-full`) are forbidden everywhere except tiny circular status dots (`<= 10px`, marked `linear-exception: dot`) and the optional circular webcam PiP mask (`CameraPip`).
5. **Recording-Only Burgundy / Signal Red Exception:**
   - Studio Burgundy (`--primary`) is the single interactive accent (primary button, switch, fader, selection, focus, links); `--blue` is a series/clip color only. The primary button uses the `--primary` / `--primary-fg` pair.
   - The Studio Burgundy and Broadcast Signal Red values in `src/styles/recording-tokens.css` are permitted only on the Record CTA and active recording indicators (titlebar `REC` badge/timer, HUD live pulse dot, active PiP `2px` border).

---

## 2. Color Token Set (`src/styles/linear-theme.css` + `src/styles/app-accent.css`)

Shared semantic color values live in `src/styles/linear-theme.css` (byte-identical across all six apps); the per-app primary accent (ScreenStudio Pro = **Studio Burgundy**) lives in `src/styles/app-accent.css`; the recording-only red lives in `src/styles/recording-tokens.css`. `src/tailwind.css` maps these tokens to Tailwind utilities and keeps non-color design tokens. Raw CSS colors are forbidden elsewhere in app source, enforced by `npm run check:linear`. The fixed brand image and unreferenced starter SVG assets are not theme sources and remain unchanged.

**No green, no teal, no charts.** Green and teal are removed entirely; positive / healthy / online / done / up states use `--sky`. This app renders no dashboard charts (ECharts is removed): telemetry is stat cards, a status pill and a single encode-budget progress bar. The series hues (`--sky`/`--sky-text`, `--blue`, `--purple`, `--pink`, `--orange`, `--amber`, `--red-text`) additionally serve as the dashboard featured-card categorical hues (§4.2): one hue per card, warm/cool checkerboard placement, always via the §1.1 colour-mix exception — palette values themselves are unchanged.

### 2.1 Dark Mode (default) — shared palette

| Token                                             | Value                                                              | Role                                                                                            |
| ------------------------------------------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------- |
| `--bg-app`, `--bg-sidebar`, `--bg-surface`        | `#1C1C1C`                                                          | Window ground, sidebar, cards, panels, dialogs, HUD                                             |
| `--bg-surface-2`, `--bg-active`                   | `#292929`                                                          | Inputs/nested surfaces and selected states                                                      |
| `--bg-hover`                                      | `#232323`                                                          | Hover fill                                                                                      |
| `--bg-track`, `--bg-bar-idle`                     | `#333333`                                                          | Switch/progress tracks and idle bars                                                            |
| `--border`, `--chart-grid`                        | `#2E2E2E`                                                          | Hairline borders and chart gridlines                                                            |
| `--border-strong`                                 | `#363636`                                                          | Strong/selected boundaries                                                                      |
| `--text`                                          | `#FFFFFF`                                                          | Headings, primary metrics, active text                                                          |
| `--text-secondary`                                | `#CBCBCB`                                                          | Body text, labels and table rows                                                                |
| `--text-muted`                                    | `#B4B4B4`                                                          | Units, timestamps, table headers, inactive tabs                                                 |
| `--text-faint`                                    | `#939393`                                                          | Hints and disabled text                                                                         |
| `--blue`                                          | `#346AFE`                                                          | Series / clip color                                                                             |
| `--sky`, `--sky-text`                             | `#2FADFF`, `#2FADFF`                                               | Positive: healthy, online, done, up; series 2 and waveform                                      |
| `--amber`                                         | `#F6940F`                                                          | Warning and series color                                                                        |
| `--pink`, `--purple`, `--orange`                  | `#FC669B`, `#6D59F9`, `#FB6801`                                    | Series / clip colors                                                                            |
| `--red`, `--red-text`                             | `#FC4232`, `#FF6B5E`                                               | Error/critical fills and negative delta text                                                    |
| `--gray`                                          | `#4F4F4F`                                                          | Neutral series                                                                                  |
| `--chip-sky`, `--chip-red`                        | `#1F303C`, `#2D1F1F`                                               | Solid positive/negative chip fills                                                              |
| `--close-hover`                                   | `#E5484D`                                                          | Window close hover fill; icon uses theme-aware `--text` to preserve the shared palette checksum |
| `--scrim`, `--chart-fade-up`, `--chart-fade-down` | `rgba(0,0,0,0.7)`, `rgba(47,173,255,0.15)`, `rgba(252,66,50,0.15)` | Modal scrim and chart-area fades; only these tokens may be translucent                          |
| `--shadow-card`                                   | `0 12px 28px -6px rgba(0,0,0,0.5)`                                 | Sole card shadow in either theme                                                                |

### 2.2 Light Mode — shared palette

| Token                                             | Value                                                           | Role                                                                                            |
| ------------------------------------------------- | --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `--bg-app`                                        | `#F8F9FA`                                                       | Window, titlebar and workspace ground                                                           |
| `--bg-sidebar`, `--bg-surface-2`                  | `#F3F4F6`                                                       | Sidebar/rail and nested surfaces                                                                |
| `--bg-surface`                                    | `#FFFFFF`                                                       | Cards, panels, dialogs and HUD                                                                  |
| `--bg-active`, `--bg-track`, `--bg-bar-idle`      | `#E5E7EB`                                                       | Selected states, tracks and idle bars                                                           |
| `--bg-hover`                                      | `#EEF0F2`                                                       | Hover fill                                                                                      |
| `--border`                                        | `#E5E7EB`                                                       | Hairline borders                                                                                |
| `--border-strong`, `--chart-grid`                 | `#D1D5DB`                                                       | Strong boundaries and chart gridlines                                                           |
| `--text`, `--text-secondary`                      | `#111827`                                                       | Headings, body text and labels                                                                  |
| `--text-muted`, `--text-faint`                    | `#5B6370`, `#818998`                                            | Secondary and faint text                                                                        |
| `--blue`                                          | `#2563EB`                                                       | Series / clip color                                                                             |
| `--sky`, `--sky-text`                             | `#0284C7`, `#0369A1`                                            | Positive states and positive delta text                                                         |
| `--amber`                                         | `#D97706`                                                       | Warning and series color                                                                        |
| `--pink`, `--purple`, `--orange`                  | `#DB2777`, `#6D28D9`, `#EA580C`                                 | Series / clip colors                                                                            |
| `--red`, `--red-text`, `--gray`                   | `#DC2626`, `#B91C1C`, `#868E9C`                                 | Error/critical, negative delta text and neutral series                                          |
| `--chip-sky`, `--chip-red`                        | `#E0F2FE`, `#FEE2E2`                                            | Solid positive/negative chip fills                                                              |
| `--close-hover`                                   | `#E5484D`                                                       | Window close hover fill; icon uses theme-aware `--text` to preserve the shared palette checksum |
| `--scrim`, `--chart-fade-up`, `--chart-fade-down` | `rgba(0,0,0,0.4)`, `rgba(2,132,199,0.1)`, `rgba(220,38,38,0.1)` | Modal scrim and chart-area fades; only these tokens may be translucent                          |
| `--shadow-card`                                   | `0 1px 2px rgb(16 24 40 / 5%)`                                  | Sole card shadow in either theme                                                                |

### 2.3 Primary Accent — Studio Burgundy (`src/styles/app-accent.css`)

The only file that differs between the six apps. The record action is the primary action, so Burgundy is the single primary accent.

| Token              | Dark      | Light     | Role                                                                                         |
| ------------------ | --------- | --------- | -------------------------------------------------------------------------------------------- |
| `--primary`        | `#D01846` | `#9F1239` | Primary button fill, switch on, slider/fader, in-progress fill, selected border              |
| `--primary-hover`  | `#B7153E` | `#8C1032` | Primary button hover/active                                                                  |
| `--primary-fg`     | `#FFFFFF` | `#FFFFFF` | Primary button text                                                                          |
| `--primary-text`   | `#FB7185` | `#9F1239` | Links, 2px focus ring, selected tab text/underline, active nav icon, assigned/info chip text |
| `--primary-tint`   | `#351B22` | `#F8EEF1` | Assigned/info chip fill                                                                      |
| `--primary-border` | `#E11D48` | `#9F1239` | Record button border (dark keeps it visible on the card)                                     |

### 2.4 Recording-Only Tokens (`src/styles/recording-tokens.css`)

| Token       | Dark      | Light     | Role                                                    |
| ----------- | --------- | --------- | ------------------------------------------------------- |
| `--rec-red` | `#EF4444` | `#DC2626` | Broadcast Signal Red: live recording dot and timer only |

Burgundy is now the primary accent, so the separate burgundy recording tokens are gone. Burgundy and the recording red are close in hue: the live state is always shown with a pulsing dot plus a `REC` label, never color alone. Recording red is strictly limited to the live indicator and timer (titlebar `REC` badge, HUD pulse dot, active PiP border). No other color may be hard-coded in components; all component colors reference semantic token names.

---

## 3. Typography & Scale (`12 / 13 / 14 / 16 / 20 / 28 px`)

Both typefaces are self-hosted `.woff2` files in `src/fonts/` (SIL OFL 1.1; network CDNs forbidden):

- **`Inter` (variable 400–700):** `--font-sans`, all UI prose, controls, headers, and numeric stat tiles (`tabular-nums`).
- **`JetBrains Mono` (variable 400–600):** `--font-mono`, recording timers, dB scales, resolution/fps/bitrate telemetry, hotkeys, and diagnostic logs.

| Token                 | Size                 | Weight      | Role                                            |
| --------------------- | -------------------- | ----------- | ----------------------------------------------- |
| `display-lg`          | `28px` (`1.75rem`)   | `600`       | StatCard primary metrics                        |
| `display-md`          | `20px` (`1.25rem`)   | `600`       | Settings pane titles                            |
| `heading`             | `16px` (`1rem`)      | `600`       | Deck headers, modal/drawer headings             |
| `body-md`             | `14px` (`0.875rem`)  | `400`       | Descriptions, body copy                         |
| `body-sm`             | `13px` (`0.8125rem`) | `400 / 500` | Control labels, tab titles, buttons, table rows |
| `label`               | `12px` (`0.75rem`)   | `500`       | Field labels, chips, metadata captions          |
| `mono-md` / `mono-sm` | `14px` / `12px`      | `500 / 400` | Timers (`tabular-nums`), telemetry badges       |

---

## 4. Window Chrome, Shared Primitives & Layout Geometry

### 4.1 Frameless Window & Custom TitleBar (`src-tauri/tauri.conf.json`)

- **Window dimensions:** `1280×800` default, `1024×640` minimum, centered, `decorations: false`, `transparent: false`, `resizable: true`, `shadow: true`.
- **Top `TitleBar` (`46px`, `--bg-app`, `border-b --border`):**
  - **Left:** `20px` app icon, `Screen Studio Pro` (`13px` semibold), dynamic `11px` monospace version pill read from `tauri.conf.json` (`v0.1.0-beta.1`), and optional live `REC` / `PAUSED` timer indicator while recording.
  - **Center:** Draggable empty region (`data-tauri-drag-region`) supporting double-click maximize/restore.
  - **Right:** `ThemeToggle` (`ui-theme` persisted in `localStorage`), vertical hairline divider, Minimize (`-`), Maximize/Restore, and Close (`×` turns `--close-hover` `#E5484D`). Zero macOS traffic-light CSD dots.

### 4.2 Workspace shell

The navigation rail is 194px wide and collapses to icons at 820px. Dashboard, Capture, Stream and Library form the upper group. Settings, Starship Control and System Health sit at the foot. Six dashboard shortcuts form two rows of three on desktop. Shortcuts prepare the workspace. Starting a session requires an explicit action. Dashboard shortcuts are featured cards: uniform geometry (192px minimum height, 20px padding, 16px corners), a 44px icon chip (12px corners) top-left, a large faint line graphic (160×80px) top-right, label and sublabel bottom-left, and a small muted arrow bottom-right. Each card carries one categorical series hue (§2) placed warm/cool checkerboard so neighbouring cards contrast; border, background, chip fill and graphic are fixed opaque colour-mix tints of that hue (the §1.1 ladder: 38% border, 8% background, 24% chip fill, 46% graphic, mixed with `--border`/`--bg-surface`/`--bg-surface-2` as applicable), while the chip glyph uses the full hue. Featured styling applies to dashboard shortcut cards only — no other surface inherits the 16/12px radii or tinted washes.

Capture and Stream share the 16:9 letterboxed stage, with independent audio channels underneath and source, preset and task controls alongside. On narrow screens these controls stack. Keep the primary action in the header. A recording belongs to the app across workspace changes.

### 4.3 Utility workspaces

Library displays up to 25 recordings per page in five desktop columns with smaller responsive grids. Settings groups preferences into expandable categories. System Health labels host measurements and encoder diagnostics separately. Starship Control shows observed companion task outcomes. Production streaming destinations require verified receiver playback. Preserve the existing drawers, confirmation dialogs and recording HUD.

### 4.4 Advanced surfaces (Phase 17 — planned, not yet designed)

`ADVANCED-PLAN.md` will add panes/screens over Phases 1–9: **Video** (codec/rate/resolution — A1), **Overlays** (§5.4 layers), **Streaming** presets/vault/multi-destination (A6), **Cursor** effects (A7), **Screenshots** (A3.1), **Schedule** (A3.2), **Export** (trim/clips/audio — A4), and **Scenes** workspace (A8). This note schedules nothing visually: **each new pane or screen is an additive DESIGN revision requiring the user's approval before coding** (one-screen mock first; ADVANCED-PLAN recipe R4). Token law, spacing, radii, and the `check:linear` gate above apply unchanged to every Advanced surface — no exceptions are granted by this note.

## 5. Accessibility, Motion & Verification Law

- **Motion:** `150ms ease-out` (`cubic-bezier(0, 0, 0.2, 1)`) everywhere; reduced to `0.01ms` via `@media (prefers-reduced-motion: reduce)` and `<MotionConfig reducedMotion="user">`.
- **Focus:** `2px solid var(--primary-text)` outline with `2px` offset (`box-shadow` focus glows removed).
- **Hit Targets:** Primary controls maintain `>= 36px` (`h-9` / `min-h-9`) touch/pointer targets; Primary Record CTA is `40px`/`48px`.
- **Governance Gate (`npm run check:linear`):** Blur, Tailwind opacity modifiers, palette utility classes, retired palette values, non-token shadows, macOS CSD dots, disallowed pills, or raw colors outside the two palette files fail CI. Alpha functions are allowed only on `--scrim`, `--chart-fade-up`, `--chart-fade-down`, and `--shadow-card`; the single derived-tint exception is the gated featured-card colour-mix token mixes (§1.1/§4.2) — unapproved colour-mix derivations fail CI; the HUD window backing stays natively transparent while its visible bar remains opaque.
