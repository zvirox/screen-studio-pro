import { useEffect, useState } from "react";
import { systemHealth, companionHistory } from "../../lib/ipc";
import type { HostHealth as Health, CompanionHistory as History } from "../../types/ipc";
import { listen } from "@tauri-apps/api/event";
import TelemetryDeck from "../record/TelemetryDeck";

function HealthView() {
  const [sample, setSample] = useState<Health | null>(null);
  const [error, setError] = useState(false);
  const [cpu, setCpu] = useState<number | null>(null);
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    let prior: Health["cpu"] = null;
    async function refresh() {
      try {
        const next = await systemHealth();
        if (!active) return;
        const total = next.cpu && prior ? next.cpu[0] - prior[0] : 0;
        setCpu(
          next.cpu && prior && total > 0
            ? Math.round(100 * (1 - (next.cpu[1] - prior[1]) / total))
            : null,
        );
        prior = next.cpu;
        setSample(next);
        setError(false);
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
  const rows = sample
    ? [
        ["CPU usage", cpu === null ? "Unavailable" : cpu + "%"],
        [
          "Memory",
          sample.ramUsed !== null && sample.ramTotal !== null
            ? gib(sample.ramUsed * 1024) + " / " + gib(sample.ramTotal * 1024)
            : "Unavailable",
        ],
        [
          "Recording volume · " + sample.path,
          sample.disk
            ? gib(sample.disk[0]) + " used · " + gib(sample.disk[1]) + " free"
            : "Unavailable",
        ],
        ...(sample.gpus.length
          ? sample.gpus.map((g) => ["GPU · " + g.name, g.value + "%"])
          : [["GPU usage", "Unavailable"]]),
        ...(sample.temperatures.length
          ? sample.temperatures.map((t) => [t.name, t.value.toFixed(1) + " °C"])
          : [["Temperature sensors", "Unavailable"]]),
      ]
    : [];
  return (
    <section className="space-y-4">
      <h1 className="text-display-md">System Health</h1>
      {error ? (
        <p role="alert">System measurements are unavailable. Retrying…</p>
      ) : sample ? (
        <p>Sampled at {new Date(sample.at).toLocaleTimeString()}</p>
      ) : (
        <p>Reading sensors…</p>
      )}
      <dl className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
        {rows.map(([name, value], i) => (
          <div key={name + i} className="rounded-md border border-subtle bg-solid p-4">
            <dt className="break-words text-label text-ink-secondary">{name}</dt>
            <dd className="mt-2 font-mono text-heading">{value}</dd>
          </div>
        ))}
      </dl>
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
    const listener = listen("companion-history-changed", () => void refresh());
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
