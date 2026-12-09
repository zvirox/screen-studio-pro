import { AppWindow, Gamepad2, Monitor, Radio, ScreenShare, Users, Rocket } from "lucide-react";
import { useSspStore } from "../../lib/store";

const shortcuts = [
  ["Screen Capture", Monitor, "Choose a monitor for your recording."],
  ["External Monitor", ScreenShare, "Choose a connected display in the picker."],
  ["Gameplay Capture", Gamepad2, "Record a game window or display."],
  ["Streaming", Radio, "Open the broadcast workspace."],
  ["Meeting", Users, "Prepare microphone and desktop audio."],
  ["Starship Control", Rocket, "Review companion activity."],
] as const;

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
      <h1 className="text-display-md">Dashboard</h1>
      <div className="grid gap-4 min-[620px]:grid-cols-2 min-[960px]:grid-cols-3">
        {shortcuts.map(([name, Icon, detail]) => (
          <button
            key={name}
            onClick={() => void prepare(name)}
            className="group overflow-hidden rounded-md border border-subtle bg-solid text-left hover:border-border-strong focus-visible:outline-accent"
          >
            <span className="flex h-24 items-center justify-center border-b border-subtle bg-raised text-accent min-[960px]:h-32">
              <Icon size={42} strokeWidth={1.3} />
            </span>
            <span className="block p-4">
              <strong className="block text-heading">{name}</strong>
              <span className="text-body-sm text-ink-secondary">{detail}</span>
            </span>
          </button>
        ))}
      </div>
      {session === "recording" && (
        <button onClick={() => useSspStore.getState().setView("record")}>
          <AppWindow size={16} />
          Return to recording
        </button>
      )}
    </section>
  );
}
