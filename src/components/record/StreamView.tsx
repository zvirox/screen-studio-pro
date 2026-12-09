import { useState, useEffect } from "react";
import { streamStatus, streamStart, streamStop } from "../../lib/ipc";
import type { BroadcastStatus as Status } from "../../types/ipc";
import SourceDeck from "./SourceDeck";
import AudioMixerDeck from "./AudioMixerDeck";
import { useSspStore } from "../../lib/store";
import { formatElapsed } from "../../lib/format";

export const activeBroadcast = (status: Status | null) =>
  !!status && status.phase !== "idle" && status.phase !== "failed";

export function useBroadcast(visible: boolean) {
  const [status, setStatus] = useState<Status | null>(null);
  const [refresh, update] = useState(0);
  const active = activeBroadcast(status);
  useEffect(() => {
    let mounted = true;
    let timer: ReturnType<typeof setTimeout>;
    async function sample() {
      try {
        const next = await streamStatus();
        if (mounted) setStatus(next ?? null);
      } catch {
        if (mounted) setStatus(null);
      }
      if (mounted && (visible || active)) timer = setTimeout(sample, 500);
    }
    void sample();
    return () => {
      mounted = false;
      clearTimeout(timer);
    };
  }, [active, visible, refresh]);
  return { status, refresh: () => update((n) => n + 1) };
}

export default function StreamView({ broadcast }: { broadcast: ReturnType<typeof useBroadcast> }) {
  const { status, refresh } = broadcast;
  const source = useSspStore((s) => s.source);
  const recording = useSspStore((s) => s.session.status);
  const presets = useSspStore((s) => s.presets.presets);
  const loadPresets = useSspStore((s) => s.loadPresets);
  useEffect(() => {
    void loadPresets();
  }, [loadPresets]);
  const [endpoint, setEndpoint] = useState("");
  const [key, setKey] = useState("");
  const [profile, setProfile] = useState("youtube");
  const [kbps, setKbps] = useState(4000);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const active = activeBroadcast(status);
  async function act() {
    setPending(true);
    setError("");
    try {
      if (active) await streamStop();
      else await streamStart(endpoint, key, profile, kbps);
      refresh();
    } catch (e) {
      setError((e as { userMessage?: string })?.userMessage ?? "Broadcast request failed.");
    } finally {
      setPending(false);
    }
  }
  const field = "block h-10 w-full rounded-sm border border-subtle bg-raised px-2";
  return (
    <section className="space-y-4">
      <header className="flex items-center justify-between gap-3">
        <h1 className="text-display-md">Stream</h1>
        <button
          className="rounded-sm bg-primary px-4 py-2 text-primary-fg disabled:opacity-50"
          disabled={
            pending ||
            status?.phase === "stopping" ||
            (!active &&
              (!status ||
                source.status !== "live" ||
                recording !== "idle" ||
                !endpoint ||
                !key ||
                kbps < 500 ||
                kbps > 20000 ||
                !presets.length))
          }
          onClick={() => void act()}
        >
          {active ? "Stop broadcast" : "Go live"}
        </button>
      </header>
      <div className="grid items-start gap-4 min-[1000px]:grid-cols-[minmax(0,1fr)_300px]">
        <div className="min-w-0 space-y-4">
          <fieldset disabled={active || pending}>
            <SourceDeck />
          </fieldset>
          <AudioMixerDeck />
        </div>
        <section className="space-y-4 rounded-md border border-subtle bg-solid p-4">
          <h2 className="text-heading">Broadcast destination</h2>
          <fieldset className="space-y-3" disabled={active || pending}>
            <label className="block">
              Custom RTMP / RTMPS server
              <input
                className={field}
                type="url"
                placeholder="rtmps://host/live"
                value={endpoint}
                onChange={(e) => setEndpoint(e.target.value)}
              />
              {endpoint.startsWith("rtmp://") && (
                <span className="mt-1 block text-label text-[var(--amber)]">
                  Plaintext RTMP — your stream key is sent unencrypted. Prefer an rtmps:// endpoint.
                </span>
              )}
            </label>
            <label className="block">
              Stream key
              <input
                className={field}
                type="password"
                autoComplete="off"
                value={key}
                onChange={(e) => setKey(e.target.value)}
              />
            </label>
            <label className="block">
              Stream profile
              <select
                className={field}
                value={profile}
                onChange={(e) => setProfile(e.target.value)}
              >
                {presets.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="block">
              Target bitrate (kbps)
              <input
                className={field}
                type="number"
                min="500"
                max="20000"
                value={kbps}
                onChange={(e) => setKbps(e.target.valueAsNumber || 0)}
              />
            </label>
          </fieldset>
          <p role="status">
            {recording !== "idle"
              ? "Stop recording to broadcast."
              : status?.phase === "failed"
                ? status.reason
                  ? `Connection failed (${status.reason}). Check the server and key, then try again.`
                  : "Connection failed. Check the server and key, then try again."
                : (status?.phase ?? "Publisher unavailable")}
          </p>
          {active && (
            <p className="font-mono">
              {formatElapsed(status!.elapsedMs)} · {status?.bitrateKbps ?? "—"} kbps ·{" "}
              {status?.droppedFrames ?? "—"} dropped
            </p>
          )}
          {error && <p role="alert">{error}</p>}
        </section>
      </div>
    </section>
  );
}
