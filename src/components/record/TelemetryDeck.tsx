import { useEffect, useState } from "react";
import { Activity, Cpu, Film, Gauge, MemoryStick, Volume2 } from "lucide-react";
import { useSspStore } from "../../lib/store";
import { LinearCard, ProgressRow, StatCard, StatusPill } from "../linear";

/* DESIGN.md v7.0 §4.2 — Right-rail telemetry stack.
   Feeds strictly from live session.stats samples + capabilities (zero
   fabricated data): fps/bitrate sparklines are flat polylines over the
   0.5 Hz stats history kept in this component; RSS is the additive
   v1.12.0 `rssBytes` field. No charts library. */

function Sparkline({ points, stroke }: { points: number[]; stroke: string }) {
  if (points.length < 2) return null;
  const min = Math.min(...points);
  const max = Math.max(...points);
  const span = max - min || 1;
  const pts = points
    .map(
      (v, i) =>
        `${((i / (points.length - 1)) * 200).toFixed(1)},${(30 - ((v - min) / span) * 26).toFixed(1)}`,
    )
    .join(" ");
  return (
    <svg
      className="mt-1 h-6 w-full"
      viewBox="0 0 200 32"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <polyline points={pts} fill="none" stroke={stroke} strokeWidth="2" strokeLinejoin="round" />
    </svg>
  );
}

export default function TelemetryDeck() {
  const session = useSspStore((s) => s.session);
  const capabilities = useSspStore((s) => s.capabilities);
  const [fpsHist, setFpsHist] = useState<number[]>([]);
  const [brHist, setBrHist] = useState<number[]>([]);

  useEffect(() => {
    if (!session.stats) return;
    setFpsHist((h) => [...h.slice(-27), session.stats!.fps]);
    setBrHist((h) => [...h.slice(-27), session.stats!.bitrateKbps]);
  }, [session.stats]);

  const activeEncoder = (
    session.encoderBackend ??
    capabilities?.encoders[0]?.backend ??
    "x264"
  ).toUpperCase();
  const isHw = activeEncoder !== "X264" && activeEncoder !== "AUTO";

  const fpsVal = session.stats ? Math.round(session.stats.fps) : "—";
  const bitrateVal = session.stats ? session.stats.bitrateKbps : "—";
  const droppedVal = session.stats ? session.stats.droppedFrames : 0;
  const encodeMs = session.stats ? `${session.stats.encodeTimeMs.toFixed(1)} ms` : "Ready";
  const encodeLoad = session.stats
    ? Math.min(100, Math.round((session.stats.encodeTimeMs / 16.6) * 100))
    : 0;
  const rssVal =
    session.stats?.rssBytes != null ? `${Math.round(session.stats.rssBytes / 1048576)} MiB` : "—";
  const lufsVal = session.stats?.lufs != null ? `${session.stats.lufs.toFixed(1)} LUFS` : "—";
  const latencyVal = session.stats
    ? `${(session.stats.encodeLatencyUs / 1000).toFixed(1)} ms`
    : "—";
  const dropBanner =
    session.stats && session.stats.dropClass !== "none" && session.stats.dropRatio > 0
      ? session.stats.dropClass === "encoder"
        ? "Encoder overloaded"
        : "Capture starvation"
      : null;

  return (
    <section aria-label="Capture telemetry" className="flex min-w-0 flex-col gap-2.5">
      <div className="flex min-w-0 flex-col gap-1">
        <StatCard
          title="Frame Rate"
          value={fpsVal}
          unit={session.stats ? "fps" : undefined}
          icon={<Gauge size={16} aria-hidden="true" />}
          iconBgColor="bg-[var(--chip-sky)]"
          iconColor="text-[var(--sky-text)]"
        />
        <Sparkline points={fpsHist} stroke="var(--primary-text)" />
      </div>
      <div className="flex min-w-0 flex-col gap-1">
        <StatCard
          title="Bitrate"
          value={bitrateVal}
          unit={session.stats ? "kbps" : undefined}
          icon={<Activity size={16} aria-hidden="true" />}
          iconBgColor="bg-[var(--primary-tint)]"
          iconColor="text-[var(--primary-text)]"
        />
        <Sparkline points={brHist} stroke="var(--sky-text)" />
      </div>
      <StatCard
        title="Dropped"
        value={droppedVal}
        unit="frames"
        icon={<Film size={16} aria-hidden="true" />}
        iconBgColor={droppedVal > 0 ? "bg-[var(--chip-red)]" : "bg-[var(--bg-surface-2)]"}
        iconColor={droppedVal > 0 ? "text-[var(--red-text)]" : "text-[var(--text-muted)]"}
      />

      {dropBanner && (
        <p
          role="alert"
          className="rounded-sm border border-subtle border-l-4 border-l-[var(--amber)] bg-surface px-3 py-2 text-body-sm text-ink"
        >
          <span className="font-semibold text-[var(--amber)]">{dropBanner}</span>
          <span className="text-ink-secondary">
            {" "}
            — this drop tier dominates the current window.
          </span>
        </p>
      )}

      <LinearCard level={1} className="flex flex-col gap-3 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <h3 className="text-body-sm font-semibold text-[var(--text)]">Encoder Budget</h3>
            <StatusPill
              label={session.status === "recording" ? "Live" : "Idle"}
              status={session.status === "recording" ? "online" : "idle"}
              monoValue={encodeMs}
            />
          </div>
          <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
            <Cpu size={14} aria-hidden="true" />
            {isHw ? activeEncoder : "CPU x264"}
          </span>
        </div>
        <ProgressRow
          label="Frame time (16.6 ms budget)"
          value={encodeLoad}
          displayValue={encodeMs}
          color={encodeLoad > 85 ? "var(--red)" : "var(--primary)"}
        />
        <div className="flex flex-col gap-1 border-t border-subtle pt-2 text-body-sm">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-ink-secondary">
              <MemoryStick size={14} aria-hidden="true" /> Memory (RSS)
            </span>
            <span className="font-mono tabular-nums text-ink">{rssVal}</span>
          </div>
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-ink-secondary">
              <Volume2 size={14} aria-hidden="true" /> Loudness
            </span>
            <span className="font-mono tabular-nums text-ink">{lufsVal}</span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-ink-secondary">Encode latency</span>
            <span className="font-mono tabular-nums text-ink">{latencyVal}</span>
          </div>
        </div>
      </LinearCard>
    </section>
  );
}
