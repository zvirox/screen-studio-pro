import SourceDeck from "./SourceDeck";
import AudioMixerDeck from "./AudioMixerDeck";
import CaptureInspector from "./CaptureInspector";
import ActionRow from "./ActionRow";
import { useSspStore } from "../../lib/store";

export default function RecordView() {
  const session = useSspStore(s => s.session);
  const {pauseRecording, resumeRecording, saveReplay} = useSspStore.getState();
  return <section className="space-y-4">
    <header className="flex flex-wrap items-center justify-between gap-3"><h1 className="text-display-md">Capture</h1><ActionRow/></header>
    <div className="grid min-w-0 items-start gap-4 min-[1000px]:grid-cols-[minmax(0,1fr)_300px]">
      <div className="min-w-0 space-y-4"><SourceDeck hideHeaderChips/><AudioMixerDeck/></div>
      <div className="min-w-0 space-y-3"><CaptureInspector/>
        <section className="space-y-2 rounded-md border border-subtle bg-solid p-4"><h2 className="text-heading">Session</h2>
          <p role="status">{session.fault?.userMessage ?? (session.paused ? "Paused" : session.status)}</p>
          {session.status === "recording" && <div className="flex flex-wrap gap-3"><button onClick={()=>void (session.paused ? resumeRecording() : pauseRecording())}>{session.paused ? "Resume" : "Pause"}</button><button onClick={()=>void saveReplay()}>Save replay</button></div>}
        </section></div>
    </div>
  </section>;
}
