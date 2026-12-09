import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import RecordView from "./RecordView";
import Sidebar from "../chrome/Sidebar";
import { useSspStore, INITIAL_SESSION, INITIAL_SOURCE } from "../../lib/store";
import type { SourceCapabilities, SourceSelected } from "../../types/ipc";
import type * as ipcModule from "../../lib/ipc";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ minimize: vi.fn().mockResolvedValue(undefined) }),
}));

vi.mock("../../lib/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof ipcModule>();
  return {
    ...actual,
    sourceSelect: vi.fn(),
    recordingStart: vi.fn(),
    recordingStop: vi.fn(),
  };
});

import { recordingStart, recordingStop, sourceSelect } from "../../lib/ipc";

/* DESIGN v7.0 shell: the CaptureInspector (source switcher, camera,
   presets) now lives in the Sidebar, so these tests compose
   Sidebar + RecordView the way App does.
   §6.1 Record view, 1.5 slice: source deck + audio strip + camera slab
   (4.2, PiP floats over the preview frame) + action row. The §6.3
   education slot is the first-run experience; the flow smoke below walks
   click → consent → recording → stop at the component level. */

const CAPS: SourceCapabilities = {
  fps: 60,
  width: 320,
  height: 240,
  cursor: true,
  region: true,
};

const SELECTED: SourceSelected = {
  sourceId: "src_1",
  kind: "monitor",
  label: "Monitor 1 (320×240)",
  capabilities: CAPS,
  preview: { mode: "stills_jpeg", fps: 8 },
};

describe("RecordView (§6.1 slice)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSspStore.setState({ source: INITIAL_SOURCE, session: INITIAL_SESSION });
  });

  it("composes the deck and the action row", () => {
    render(
      <>
        <Sidebar />
        <RecordView />
      </>,
    );
    expect(screen.getByRole("region", { name: "Source" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Recording controls" })).toBeInTheDocument();
    // §6.1 #4 camera slab present (idle = ghost chip)
    expect(screen.getByRole("button", { name: /Add camera/ })).toBeInTheDocument();
    // first-run education slot visible (§6.3)
    expect(screen.getByText(/Choose a source to start portal capture/)).toBeInTheDocument();
  });

  it("flow smoke: chip → consent → Record enabled → recording → stop → idle", async () => {
    vi.mocked(sourceSelect).mockResolvedValue(SELECTED);
    vi.mocked(recordingStart).mockResolvedValue({
      recordingId: "rec_1",
      status: "recording",
      encoder: { backend: "x264", isHardware: false },
      startedAt: "2026-11-02T10:00:00Z",
    });
    vi.mocked(recordingStop).mockResolvedValue({
      recording: {
        id: 0,
        path: "/home/u/Videos/SSP/first-rec.mkv",
        container: "mkv",
        durationMs: 900,
        sizeBytes: 900,
        status: "ready",
      },
    });

    render(
      <>
        <Sidebar />
        <RecordView />
      </>,
    );

    // click → consent (source_select resolves the §2.1 reply)
    fireEvent.click(screen.getByRole("button", { name: /Monitor/ }));
    expect(vi.mocked(sourceSelect)).toHaveBeenCalledWith("monitor");
    await screen.findByText("320×240 · 60fps");

    // Record enabled and armed
    const record = screen.getByRole("button", { name: /Record/ });
    await waitFor(() => expect(record).toBeEnabled());
    fireEvent.click(record);
    expect(vi.mocked(recordingStart)).toHaveBeenCalledWith({
      sourceId: "src_1",
      regionRect: null,
      audio: [],
      cameraId: null,
      presetId: null,
      outputDir: null,
    });

    // recording state: Stop & save + timer
    await screen.findByRole("button", { name: /Stop & save/ });
    expect(screen.getByRole("timer")).toBeInTheDocument();

    // stop → idle, source stays live, record re-armed
    fireEvent.click(screen.getByRole("button", { name: /Stop & save/ }));
    await waitFor(() => expect(recordingStop).toHaveBeenCalledWith("rec_1"));
    await screen.findByRole("button", { name: /Record/ });
    expect(screen.getByRole("button", { name: /Record/ })).toBeEnabled();
  });

  it("keeps source controls next to the preview and browsing in Library",()=>{
    render(<RecordView/>);
    expect(screen.getByRole("complementary",{name:"Capture Inspector"})).toBeVisible();
    expect(screen.queryByRole("complementary",{name:"Takes and Presets Gallery"})).toBeNull();
  });
});
