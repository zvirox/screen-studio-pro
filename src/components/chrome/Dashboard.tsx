import {
  AppWindow,
  ArrowRight,
  Gamepad2,
  Monitor,
  Radio,
  Rocket,
  ScreenShare,
  Users,
} from "lucide-react";
import { useSspStore } from "../../lib/store";

/* Dashboard shortcuts (DESIGN v7.6 §4.2: six featured cards, two rows of
   three on desktop; shortcuts prepare the workspace, starting a session
   requires an explicit action). Featured-card anatomy (user-approved
   2026-12-09, VoiceStudio-card reference): one categorical series hue
   per card, warm/cool checkerboard placement, fixed opaque colour-mix
   tint ladder (§1.1) for border/background/chip/graphic, full hue for
   the chip glyph. Geometry: 192px min-height, 20px padding, 16px card
   and 12px chip radii, 44px chips, 160x80 faint graphics. */

const shortcuts = [
  {
    name: "Screen Capture",
    Icon: Monitor,
    detail: "Choose a monitor for your recording.",
    hue: "--pink",
    Graphic: ScreenGraphic,
  },
  {
    name: "External Monitor",
    Icon: ScreenShare,
    detail: "Choose a connected display in the picker.",
    hue: "--sky-text",
    Graphic: ExternalGraphic,
  },
  {
    name: "Gameplay Capture",
    Icon: Gamepad2,
    detail: "Record a game window or display.",
    hue: "--amber",
    Graphic: GameGraphic,
  },
  {
    name: "Streaming",
    Icon: Radio,
    detail: "Open the broadcast workspace.",
    hue: "--purple",
    Graphic: StreamGraphic,
  },
  {
    name: "Meeting",
    Icon: Users,
    detail: "Prepare microphone and desktop audio.",
    hue: "--red-text",
    Graphic: MeetingGraphic,
  },
  {
    name: "Starship Control",
    Icon: Rocket,
    detail: "Review companion activity.",
    hue: "--blue",
    Graphic: StarshipGraphic,
  },
] as const;

/* Per-card corner graphics (ALP-style): distinct line-art motifs in the
   top-right, deliberately NOT the chip icon enlarged. currentColor picks
   up each card's token color; stroke-only, aria-hidden decoration. */
function ScreenGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      aria-hidden="true"
    >
      <rect x="34" y="8" width="54" height="38" rx="4" />
      <rect x="42" y="15" width="38" height="24" rx="3" />
      <path d="M58 23v8M54 27h8" />
      <path d="M8 14h14M8 28h10M14 42h12" strokeLinecap="round" />
    </svg>
  );
}
function ExternalGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      aria-hidden="true"
    >
      <rect x="30" y="14" width="44" height="28" rx="4" />
      <path d="M52 28h14M62 21l7 7-7 7" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M14 20h10M14 28h7M14 36h10" strokeLinecap="round" />
    </svg>
  );
}
function GameGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      aria-hidden="true"
    >
      <rect x="26" y="10" width="62" height="36" rx="7" />
      <path d="M52 20l14 8-14 8z" strokeLinejoin="round" />
      <path d="M6 22h14M2 30h12M6 38h14" strokeLinecap="round" />
    </svg>
  );
}
function StreamGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      aria-hidden="true"
    >
      <circle cx="34" cy="28" r="3.5" fill="currentColor" stroke="none" />
      <path d="M46 16a17 17 0 0 1 0 24" />
      <path d="M58 9a27 27 0 0 1 0 38" />
      <path d="M70 3a37 37 0 0 1 0 50" />
      <path d="M8 28h12" />
    </svg>
  );
}
function MeetingGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="3"
      strokeLinecap="round"
      aria-hidden="true"
    >
      <path d="M14 20v16" />
      <path d="M26 11v34" />
      <path d="M38 17v22" />
      <path d="M50 7v42" />
      <path d="M62 15v26" />
      <path d="M74 21v14" />
      <path d="M86 25v6" />
    </svg>
  );
}
function StarshipGraphic() {
  return (
    <svg
      viewBox="0 0 96 56"
      className="h-20 w-40 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      aria-hidden="true"
    >
      <circle cx="48" cy="28" r="15" />
      <ellipse cx="48" cy="28" rx="42" ry="16" transform="rotate(-18 48 28)" />
      <circle cx="82" cy="14" r="2" fill="currentColor" stroke="none" />
      <circle cx="16" cy="40" r="2" fill="currentColor" stroke="none" />
      <circle cx="48" cy="28" r="3" fill="currentColor" stroke="none" />
    </svg>
  );
}

export default function Dashboard() {
  const session = useSspStore((s) => s.session.status);
  async function prepare(name: string) {
    const s = useSspStore.getState();
    if (name === "Starship Control") return s.setView("starship");
    if (name === "Streaming") return s.setView("stream");
    s.setView("record");
    if (s.session.status !== "idle" || s.source.status === "selecting") return;
    if (name === "Meeting" || name === "Gameplay Capture") {
      await s.setPreset("youtube");
      if (name === "Meeting") {
        await s.setCaptureSettings({ frameRate: 30 });
        await s.setChannelEnabled("mic", true);
        await s.setChannelEnabled("desktop", true);
      }
      if (s.capabilities?.portal.windowCapture) return s.selectWindow();
    }
    return s.selectMonitor();
  }
  return (
    <section className="mx-auto max-w-[1440px] space-y-5 p-2">
      <div>
        <h1 className="text-display-md">Dashboard</h1>
        <p className="mt-1 text-body-sm text-ink-secondary">
          Shortcuts prepare the workspace. Starting a session requires an explicit action.
        </p>
      </div>
      <div className="grid gap-5 min-[620px]:grid-cols-2 min-[960px]:grid-cols-3">
        {shortcuts.map(({ name, Icon, Graphic, detail, hue }) => {
          const borderMix = `color-mix(in srgb, var(${hue}) 38%, var(--border))`;
          const bgMix = `color-mix(in srgb, var(${hue}) 8%, var(--bg-surface))`;
          const chipMix = `color-mix(in srgb, var(${hue}) 24%, var(--bg-surface-2))`;
          const graphicMix = `color-mix(in srgb, var(${hue}) 46%, var(--bg-surface))`;
          return (
            <button
              key={name}
              onClick={() => void prepare(name)}
              style={{ borderColor: borderMix, backgroundColor: bgMix }}
              className="group flex min-h-48 min-w-0 flex-col rounded-featured border p-5 text-left focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent"
            >
              <span className="flex items-start justify-between gap-3">
                <span
                  style={{ backgroundColor: chipMix, color: `var(${hue})` }}
                  className="flex size-11 shrink-0 items-center justify-center rounded-featured-chip"
                >
                  <Icon size={22} strokeWidth={1.5} aria-hidden="true" />
                </span>
                <span style={{ color: graphicMix }} className="shrink-0" aria-hidden="true">
                  <Graphic />
                </span>
              </span>
              <span className="mt-auto flex items-end justify-between gap-3 pt-10">
                <span className="min-w-0">
                  <strong className="block text-heading">{name}</strong>
                  <span className="mt-0.5 block text-body-sm text-ink-secondary">{detail}</span>
                </span>
                <ArrowRight
                  size={16}
                  strokeWidth={1.5}
                  aria-hidden="true"
                  className="shrink-0 text-[var(--text-faint)] transition-transform group-hover:translate-x-0.5 motion-reduce:transform-none"
                />
              </span>
            </button>
          );
        })}
      </div>
      {session === "recording" && (
        <button
          onClick={() => useSspStore.getState().setView("record")}
          className="flex items-center gap-2 rounded-md border border-subtle bg-solid px-4 py-3 text-body-sm text-ink hover:bg-surface-hover focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent"
        >
          <AppWindow size={16} strokeWidth={1.5} aria-hidden="true" />
          Return to recording
          <ArrowRight
            size={16}
            strokeWidth={1.5}
            aria-hidden="true"
            className="text-ink-secondary"
          />
        </button>
      )}
    </section>
  );
}
