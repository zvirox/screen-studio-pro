import { useEffect } from "react";
import { ChevronDown } from "lucide-react";
import { ThemeToggle } from "../linear/TitleBar";
import { useSspStore } from "../../lib/store";
import AudioPane from "./AudioPane";
import CapturePane from "./CapturePane";
import FilesPane from "./FilesPane";
import CameraPane from "./CameraPane";
import ShortcutsPane from "./ShortcutsPane";
import AboutPane from "./AboutPane";
import FirstRunPane from "./FirstRunPane";
import ModulesPane from "./ModulesPane";

function Appearance() {
  return (
    <div className="flex items-center gap-4">
      Window theme <ThemeToggle />
    </div>
  );
}
function Streaming() {
  return (
    <button onClick={() => useSspStore.getState().setView("stream")}>
      Configure broadcast destination
    </button>
  );
}
function Companion() {
  return (
    <button onClick={() => useSspStore.getState().setView("starship")}>
      Open Starship Control
    </button>
  );
}
function About() {
  return (
    <>
      <AboutPane />
      <FirstRunPane />
    </>
  );
}
const categories = [
  ["appearance", "Appearance", Appearance],
  ["capture", "Capture", CapturePane],
  ["camera", "Camera PiP", CameraPane],
  ["audio", "Audio", AudioPane],
  ["files", "Encoding & Output", FilesPane],
  ["stream", "Streaming", Streaming],
  ["modules", "Modules", ModulesPane],
  ["shortcuts", "Shortcuts", ShortcutsPane],
  ["remote", "Companion", Companion],
  ["about", "About / First Run", About],
] as const;

export default function SettingsView() {
  const section = useSspStore((s) => s.settingsSection);
  const active = section === "firstRun" ? "about" : section;
  const setSection = useSspStore((s) => s.setSettingsSection);
  useEffect(() => {
    const s = useSspStore.getState();
    if (["camera", "audio", "capture"].includes(active)) void s.loadCaptureSettings();
    if (active === "files") void s.loadFilesSettings();
    if (active === "modules") void s.loadModules();
    if (active === "shortcuts") void s.loadShortcutsSettings();
    if (active === "about") void s.loadFirstRunCompleted();
  }, [active]);
  return (
    <section className="h-full overflow-y-auto p-4 min-[720px]:p-6">
      <div className="mx-auto max-w-[800px]">
        <h1 className="mb-5 text-display-md">Settings</h1>
        <div className="divide-y divide-subtle overflow-hidden rounded-md border border-subtle bg-solid">
          {categories.map(([id, label, Pane]) => (
            <section key={id}>
              <h2>
                <button
                  className="flex min-h-12 w-full items-center justify-between px-4 text-left font-medium hover:bg-surface-hover focus-visible:outline-accent"
                  aria-expanded={active === id}
                  aria-controls={"prefs-" + id}
                  onClick={() => setSection(active === id ? "" : id)}
                >
                  {label}
                  <ChevronDown size={16} className={active === id ? "rotate-180" : ""} />
                </button>
              </h2>
              <div id={"prefs-" + id} hidden={active !== id} className="px-4 pb-5">
                {active === id && <Pane />}
              </div>
            </section>
          ))}
        </div>
      </div>
    </section>
  );
}
