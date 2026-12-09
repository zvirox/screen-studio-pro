import {
  Activity,
  Clapperboard,
  Film,
  LayoutDashboard,
  Radio,
  Rocket,
  Settings,
} from "lucide-react";
import { useSspStore, type ViewId } from "../../lib/store";

const destinations: Array<[ViewId, string, typeof Film]> = [
  ["dashboard", "Dashboard", LayoutDashboard],
  ["record", "Capture", Clapperboard],
  ["stream", "Stream", Radio],
  ["library", "Library", Film],
  ["settings", "Settings", Settings],
  ["starship", "Starship Control", Rocket],
  ["health", "System Health", Activity],
];

export default function Sidebar() {
  const view = useSspStore((s) => s.view);
  const setView = useSspStore((s) => s.setView);
  return (
    <aside
      aria-label="Workspace sidebar"
      className="w-14 shrink-0 overflow-y-auto border-r border-subtle bg-surface min-[821px]:w-[194px]"
    >
      <nav
        role="tablist"
        aria-label="Views"
        aria-orientation="vertical"
        className="flex min-h-full flex-col gap-1 p-2"
      >
        {destinations.map(([id, label, Icon], index) => (
          <button
            key={id}
            id={`view-tab-${id}`}
            role="tab"
            aria-selected={view === id}
            tabIndex={view === id ? 0 : -1}
            aria-controls="main-workspace"
            aria-label={label}
            title={label}
            onClick={() => setView(id)}
            onKeyDown={(event) => {
              const n = destinations.length;
              const next = {
                ArrowDown: (index + 1) % n,
                ArrowUp: (index + n - 1) % n,
                Home: 0,
                End: n - 1,
              }[event.key];
              if (next === undefined) return;
              event.preventDefault();
              setView(destinations[next][0]);
              document.getElementById("view-tab-" + destinations[next][0])?.focus();
            }}
            className={`flex min-h-10 items-center justify-center gap-3 rounded-sm px-2 text-body-sm focus-visible:outline-accent min-[821px]:justify-start ${index === 4 ? "mt-auto" : ""} ${view === id ? "bg-active font-medium text-ink" : "text-ink-secondary hover:bg-surface-hover"}`}
          >
            <Icon size={17} aria-hidden="true" />
            <span className="hidden min-[821px]:inline">{label}</span>
          </button>
        ))}
      </nav>
    </aside>
  );
}
