import { useEffect, useState } from "react";
import { CircuitBoard, Cpu, HardDrive, MemoryStick, Thermometer, Zap } from "lucide-react";
import { systemHealth, companionHistory } from "../../lib/ipc";
import { useSspStore } from "../../lib/store";
import { LinearCard, StatCard } from "../linear";
import type { HostHealth as Health, CompanionHistory as History } from "../../types/ipc";
import { listen } from "@tauri-apps/api/event";
import TelemetryDeck from "../record/TelemetryDeck";

function HealthView() {
  const [sample, setSample] = useState<Health | null>(null);
  const [error, setError] = useState(false);
  const [cpu, setCpu] = useState<number | null>(null);
  const [history, setHistory] = useState<Array<{ cpu: number | null; ram: number | null }>>([]);
  const capabilities = useSspStore((s) => s.capabilities);
  const session = useSspStore((s) => s.session);
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    let prior: Health["cpu"] = null;
    async function refresh() {
      try {
        const next = await systemHealth();
        if (!active) return;
        const total = next.cpu && prior ? next.cpu[0] - prior[0] : 0;
        const cpuNow =
          next.cpu && prior && total > 0
            ? Math.round(100 * (1 - (next.cpu[1] - prior[1]) / total))
            : null;
        prior = next.cpu;
        setCpu(cpuNow);
        setSample(next);
        setError(false);
        const ramPct =
          next.ramUsed !== null && next.ramTotal !== null && next.ramTotal > 0
            ? Math.round((next.ramUsed / next.ramTotal) * 100)
            : null;
        setHistory((h) => [...h.slice(-119), { cpu: cpuNow, ram: ramPct }]);
      } catch {
        if (active) setError(true);
      }
      if (active) timer = setTimeout(refresh, 1000);
    }
    void refresh();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, []);
  const gib = (n: number) => (n / 2 ** 30).toFixed(1) + " GiB";
  const ramPct =
    sample && sample.ramUsed !== null && sample.ramTotal !== null && sample.ramTotal > 0
      ? Math.round((sample.ramUsed / sample.ramTotal) * 100)
      : null;
  const diskUsedPct =
    sample?.disk && sample.disk[0] + sample.disk[1] > 0
      ? Math.round((sample.disk[0] / (sample.disk[0] + sample.disk[1])) * 100)
      : null;
  const maxTemp = sample?.temperatures.length
    ? sample.temperatures.reduce((a, b) => (a.value >= b.value ? a : b))
    : null;
  const gpu0 = sample?.gpus[0] ?? null;
  const encoderName = (
    session.encoderBackend ??
    capabilities?.encoders.find((e) => e.available)?.backend ??
    "x264"
  ).toUpperCase();
  const encoderHw = capabilities?.encoders.find((e) => e.backend === encoderName.toLowerCase());
  const tone = (v: number | null): "sky" | "amber" | "red" =>
    v === null ? "sky" : v >= 90 ? "red" : v >= 70 ? "amber" : "sky";
  const status =
    error && !sample
      ? { label: "Unavailable", tone: "text-[var(--text-muted)]", dot: "bg-[var(--text-muted)]" }
      : (cpu ?? 0) >= 90 || (maxTemp?.value ?? 0) >= 85 || (diskUsedPct ?? 0) >= 95
        ? { label: "Attention", tone: "text-[var(--amber)]", dot: "bg-[var(--amber)]" }
        : { label: "Normal", tone: "text-[var(--sky-text)]", dot: "bg-[var(--sky)]" };
  const cards = [
    {
      title: "CPU load",
      value: cpu === null ? "—" : cpu,
      unit: cpu === null ? undefined : "%",
      icon: <Cpu size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--chip-sky)]",
      iconColor: "text-[var(--sky-text)]",
      bar: cpu,
      barTone: tone(cpu),
      sublabel: cpu === null ? "Unavailable" : `Live · last ${history.length}s of samples`,
    },
    {
      title: "RAM used",
      value: ramPct === null ? "—" : ramPct,
      unit: ramPct === null ? undefined : "%",
      icon: <MemoryStick size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--primary-tint)]",
      iconColor: "text-[var(--primary-text)]",
      bar: ramPct,
      barTone: tone(ramPct),
      sublabel:
        sample?.ramUsed != null && sample?.ramTotal != null
          ? `${gib(sample.ramUsed * 1024)} / ${gib(sample.ramTotal * 1024)}`
          : "Unavailable",
    },
    {
      title: "Disk free",
      value: sample?.disk ? gib(sample.disk[1]).replace(" GiB", "") : "—",
      unit: sample?.disk ? "GiB" : undefined,
      icon: <HardDrive size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--chip-red)]",
      iconColor: "text-[var(--red-text)]",
      bar: diskUsedPct,
      barTone: tone(diskUsedPct),
      sublabel: sample?.disk ? `${diskUsedPct}% used · ${sample.path}` : "Unavailable",
    },
    {
      title: "GPU",
      value: gpu0 ? gpu0.value : sample ? "Detected" : "—",
      unit: gpu0 ? "%" : undefined,
      icon: <CircuitBoard size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--primary-tint)]",
      iconColor: "text-[var(--primary-text)]",
      bar: gpu0?.value ?? null,
      barTone: tone(gpu0?.value ?? null),
      sublabel: gpu0 ? gpu0.name : sample ? "DRM accelerator" : "Unavailable",
    },
    {
      title: "CPU temp",
      value: maxTemp ? Math.round(maxTemp.value) : "—",
      unit: maxTemp ? "°C" : undefined,
      icon: <Thermometer size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--chip-sky)]",
      iconColor: "text-[var(--sky-text)]",
      bar: maxTemp ? Math.min(100, maxTemp.value) : null,
      barTone: tone(maxTemp ? Math.min(100, maxTemp.value) : null),
      sublabel: maxTemp
        ? maxTemp.value >= 85
          ? `${maxTemp.name} · hot`
          : "Within limits"
        : "Unavailable",
    },
    {
      title: "Encoder",
      value: encoderName,
      unit: undefined,
      icon: <Zap size={16} aria-hidden="true" />,
      iconBgColor: "bg-[var(--bg-surface-2)]",
      iconColor: "text-[var(--text)]",
      bar: null,
      barTone: "sky" as const,
      sublabel: encoderHw?.isHardware ? "Hardware encoder" : "Software fallback",
    },
  ];
  const chartPoints = (key: "cpu" | "ram") => {
    const win = 120;
    let last = 0;
    return history
      .map((h, i) => {
        const v = h[key];
        if (v !== null) last = v;
        const x = ((win - history.length + i) / (win - 1)) * 600;
        const y = 168 - (Math.max(0, Math.min(100, last)) / 100) * 150;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  };
  return (
    <section className="space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-display-md">System Health</h1>
          <p className="mt-1 text-body-sm text-ink-secondary">
            Live CPU, memory, thermal, GPU and disk measurements.
          </p>
          <p className="mt-1 font-mono text-label text-ink-secondary">
            {error ? (
              <span role="alert">Measurements unavailable — retrying…</span>
            ) : sample ? (
              `Sampled ${new Date(sample.at).toLocaleTimeString()} · ${sample.path}`
            ) : (
              "Reading sensors…"
            )}
          </p>
        </div>
        <span
          className={`inline-flex items-center gap-1.5 rounded-xs border border-subtle bg-solid px-2 py-1 text-label font-medium ${status.tone}`}
          role="status"
        >
          <span
            className={`size-1.5 rounded-full ${status.dot}`} /* linear-exception: dot */
            aria-hidden="true"
          />
          {status.label}
        </span>
      </div>

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-3 2xl:grid-cols-6">
        {cards.map((c) => (
          <StatCard key={c.title} {...c} />
        ))}
      </div>

      <LinearCard level={1} className="p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-heading font-semibold">Live telemetry</h2>
            <p className="text-label text-ink-secondary">
              Continuous 1 Hz readings · last {history.length}s
            </p>
          </div>
          <div className="flex items-center gap-3 text-label text-ink-secondary">
            <span className="inline-flex items-center gap-1.5">
              <span className="size-2 rounded-[2px] bg-[var(--sky)]" aria-hidden="true" /> CPU load
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="size-2 rounded-[2px] bg-[var(--primary)]" aria-hidden="true" />{" "}
              Memory used
            </span>
          </div>
        </div>
        {history.length < 2 ? (
          <p className="mt-4 text-body-sm text-ink-secondary">Collecting samples…</p>
        ) : (
          <svg
            viewBox="0 0 600 190"
            preserveAspectRatio="none"
            className="mt-3 h-44 w-full"
            role="img"
            aria-label={`Live CPU and memory history, last ${history.length} seconds`}
          >
            {[0, 25, 50, 75, 100].map((v) => {
              const y = 168 - (v / 100) * 150;
              return (
                <g key={v}>
                  <line x1="34" x2="600" y1={y} y2={y} stroke="var(--border)" strokeWidth="1" />
                  <text x="0" y={y + 3} fontSize="10" fill="var(--text-muted)">
                    {v}%
                  </text>
                </g>
              );
            })}
            <polyline
              points={chartPoints("cpu")}
              fill="none"
              stroke="var(--sky)"
              strokeWidth="2"
              strokeLinejoin="round"
            />
            <polyline
              points={chartPoints("ram")}
              fill="none"
              stroke="var(--primary)"
              strokeWidth="2"
              strokeLinejoin="round"
            />
            <text x="34" y="186" fontSize="10" fill="var(--text-muted)">
              -2m
            </text>
            <text x="290" y="186" fontSize="10" fill="var(--text-muted)">
              -1m
            </text>
            <text x="574" y="186" fontSize="10" fill="var(--text-muted)">
              now
            </text>
          </svg>
        )}
      </LinearCard>

      <LinearCard level={1} className="p-4">
        <h2 className="text-heading font-semibold">Host measurements</h2>
        <dl className="mt-2 divide-y divide-subtle">
          {[
            ["CPU usage", cpu === null ? "Unavailable" : cpu + "%"],
            [
              "Memory",
              sample?.ramUsed != null && sample?.ramTotal != null
                ? gib(sample.ramUsed * 1024) + " / " + gib(sample.ramTotal * 1024)
                : "Unavailable",
            ],
            [
              "Recording volume · " + (sample?.path ?? "—"),
              sample?.disk
                ? gib(sample.disk[0]) + " used · " + gib(sample.disk[1]) + " free"
                : "Unavailable",
            ],
            ...(sample?.gpus.length
              ? sample.gpus.map((g) => ["GPU · " + g.name, g.value + "%"] as [string, string])
              : [["GPU usage", "Unavailable"] as [string, string]]),
            ...(sample?.temperatures.length
              ? sample.temperatures.map(
                  (t) => [t.name, t.value.toFixed(1) + " °C"] as [string, string],
                )
              : [["Temperature sensors", "Unavailable"] as [string, string]]),
          ].map(([name, value], i) => (
            <div key={name + i} className="flex items-center justify-between gap-4 py-2">
              <dt className="min-w-0 truncate text-body-sm text-ink-secondary">{name}</dt>
              <dd className="shrink-0 font-mono text-mono-sm tabular-nums text-ink">{value}</dd>
            </div>
          ))}
        </dl>
      </LinearCard>

      <h2 className="text-heading">Encoder diagnostics</h2>
      <TelemetryDeck />
    </section>
  );
}

function CompanionView() {
  const [history, setHistory] = useState<History | null>(null);
  const [error, setError] = useState(false);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    let active = true,
      revision = 0;
    async function refresh() {
      const id = ++revision;
      try {
        const h = await companionHistory();
        if (active && id === revision) {
          setHistory(h);
          setError(false);
        }
      } catch {
        if (active && id === revision) setError(true);
      }
    }
    const listener = listen("companion/history-changed", () => void refresh());
    void listener
      .then(() => {
        if (active) void refresh();
      })
      .catch(() => {
        if (active) setError(true);
      });
    void refresh();
    return () => {
      active = false;
      void listener.then((fn) => fn()).catch(() => {});
    };
  }, [attempt]);
  return (
    <section className="space-y-4">
      <h1 className="text-display-md">Starship Control</h1>
      {error ? (
        <button onClick={() => retry((n) => n + 1)}>Task history unavailable · Retry</button>
      ) : history ? (
        <>
          <p>{history.listening ? "Local bridge listening" : "Local bridge offline"}</p>
          <h2 className="text-heading">Companion task history</h2>
          {history.tasks.length === 0 ? (
            <p>No companion tasks received this session.</p>
          ) : (
            <ol className="divide-y divide-subtle">
              {history.tasks.map((t) => (
                <li key={t.id} className="flex flex-wrap gap-4 py-3">
                  <time>{new Date(t.received).toLocaleTimeString()}</time>
                  <strong>{t.tool}</strong>
                  <span>{t.status}</span>
                  <span>{t.result}</span>
                </li>
              ))}
            </ol>
          )}
        </>
      ) : (
        <p>Loading task history…</p>
      )}
    </section>
  );
}
export default function MonitorView({ view }: { view: "health" | "starship" }) {
  return view === "health" ? <HealthView /> : <CompanionView />;
}
