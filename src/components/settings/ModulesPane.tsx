import { useSspStore } from "../../lib/store";
import { Switch } from "../ui/switch";
import type { ModuleParamView } from "../../types/ipc";

/* 14.1 Settings — Modules pane. Lists each enabled dynamic-module directory
   (settings `[modules]`) with its resolved parameters as Linear controls:
   Float/Int → a --primary range slider, Bool → the shared Switch. Values
   persist through `module_params_set` (module_params_set store action). The
   registry itself (which dirs load) is TOML-only by design. */

const SLIDER_CLASS =
  "h-9 w-full cursor-pointer appearance-none rounded-xs bg-transparent accent-[var(--primary)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus [&::-moz-range-thumb]:h-4 [&::-moz-range-thumb]:w-3 [&::-moz-range-thumb]:rounded-xs [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-[var(--primary)] [&::-moz-range-track]:h-1.5 [&::-moz-range-track]:rounded-xs [&::-moz-range-track]:bg-solid [&::-webkit-slider-runnable-track]:h-1.5 [&::-webkit-slider-runnable-track]:rounded-xs [&::-webkit-slider-runnable-track]:bg-solid [&::-webkit-slider-thumb]:mt-[-5px] [&::-webkit-slider-thumb]:h-4 [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-xs [&::-webkit-slider-thumb]:bg-[var(--primary)]";

function controlId(dir: string, name: string): string {
  return `module-${dir.replace(/[^a-zA-Z0-9]/g, "-")}-${name}`;
}

function ParamRow({ dir, param }: { dir: string; param: ModuleParamView }) {
  const setModuleParam = useSspStore((s) => s.setModuleParam);
  const id = controlId(dir, param.name);
  const numeric = typeof param.value === "number" ? param.value : param.default;

  if (param.kind === "bool") {
    return (
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0">
        <label htmlFor={id} className="flex min-w-0 flex-col">
          <span className="text-body-sm font-medium text-ink">{param.name}</span>
          <span className="text-label text-ink-secondary">Default {String(param.default)}</span>
        </label>
        <Switch
          id={id}
          aria-label={param.name}
          checked={Boolean(param.value)}
          onCheckedChange={(checked) => void setModuleParam(dir, param.name, checked)}
        />
      </div>
    );
  }

  const step = param.kind === "int" ? 1 : (param.max - param.min) / 100 || 0.01;
  return (
    <div className="flex min-w-0 flex-col gap-1.5 py-3 first:pt-0 last:pb-0">
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 text-label">
        <label htmlFor={id} className="font-medium text-ink-secondary">
          {param.name}
        </label>
        <span className="font-mono text-mono-sm text-ink">{numeric}</span>
      </div>
      <input
        id={id}
        type="range"
        min={param.min}
        max={param.max}
        step={step}
        value={numeric}
        aria-label={param.name}
        onChange={(e) => void setModuleParam(dir, param.name, Number(e.target.value))}
        className={SLIDER_CLASS}
      />
    </div>
  );
}

export default function ModulesPane() {
  const modules = useSspStore((s) => s.settings.modules);
  const loading = useSspStore((s) => s.settings.modulesLoading);

  return (
    <section>
      <p className="mt-2 max-w-md text-body-sm text-ink-secondary">
        Dynamic video filters loaded from the enabled module directories. Adjust a parameter to
        persist it; values are snapshotted when a recording starts. Add or remove directories in the
        settings file. Enabling a directory records SHA-256 trust pins for its files; a file whose
        hash changes stops loading until it is trusted again.
      </p>

      {loading && modules.length === 0 ? (
        <p className="mt-6 text-body-sm text-ink-secondary">Loading modules…</p>
      ) : modules.length === 0 ? (
        <p className="mt-6 max-w-md text-body-sm text-ink-secondary">
          No enabled modules. Add a directory to the modules registry in the settings file to load a
          filter.
        </p>
      ) : (
        <div className="mt-6 flex flex-col gap-6">
          {modules.map((module) => (
            <div key={module.dir} className="rounded-md border border-subtle bg-raised p-4">
              <h2 className="min-w-0 wrap-anywhere font-mono text-mono-sm text-ink">
                {module.dir}
              </h2>
              {module.error ? (
                <p className="mt-2 text-label text-error" role="alert">
                  {module.error}
                </p>
              ) : null}
              {module.files && module.files.length > 0 ? (
                <ul className="mt-2 flex flex-col gap-1" aria-label={`Files in ${module.dir}`}>
                  {module.files.map((file) => (
                    <li
                      key={file.name}
                      className="flex items-center justify-between gap-2 font-mono text-label text-ink-secondary"
                    >
                      <span className="min-w-0 truncate">{file.name}</span>
                      <span className="shrink-0">
                        sha256 {file.sha256.slice(0, 8)}… ·{" "}
                        {file.trusted ? "Trusted" : "Not trusted"}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
              {module.params.length === 0 ? (
                <p className="mt-2 text-label text-ink-secondary">No parameters.</p>
              ) : (
                <div className="mt-3 flex flex-col">
                  {module.params.map((param) => (
                    <ParamRow key={param.name} dir={module.dir} param={param} />
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
