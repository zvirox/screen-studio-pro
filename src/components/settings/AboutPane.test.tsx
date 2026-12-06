import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import AboutPane from "./AboutPane";
import { useSspStore } from "../../lib/store";

/* §6.4 Settings — About pane: read-only app/version/capabilities info. */

describe("AboutPane (§6.4 / 6.1)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSspStore.setState({
      capabilities: {
        encoders: [
          { backend: "vaapi", isHardware: true, available: true },
          { backend: "x264", isHardware: false, available: true },
        ],
        portal: {
          screencast: true,
          globalShortcuts: "partial",
          compositor: "kwin_wayland",
          windowCapture: true,
        },
        version: { app: "0.1.0-beta.6", ipcContract: "1.11.0" },
      },
    });
  });

  it("renders app name and version", () => {
    render(<AboutPane />);
    expect(screen.getByText("Screen Studio Pro")).toBeInTheDocument();
    expect(screen.getByText("0.1.0-beta.6")).toBeInTheDocument();
  });

  it("renders IPC contract version", () => {
    render(<AboutPane />);
    expect(screen.getAllByText("1.11.0").length).toBeGreaterThanOrEqual(2);
  });

  it("renders capability matrix", () => {
    render(<AboutPane />);
    expect(screen.getByText("Screencast")).toBeInTheDocument();
    expect(screen.getByText("Available")).toBeInTheDocument();
    expect(screen.getByText("Global shortcuts")).toBeInTheDocument();
    expect(screen.getByText("partial")).toBeInTheDocument();
    expect(screen.getByText("Compositor")).toBeInTheDocument();
    expect(screen.getByText("kwin_wayland")).toBeInTheDocument();
  });

  it("shows no telemetry notice", () => {
    render(<AboutPane />);
    expect(screen.getByText(/No servers, no cloud, no telemetry/)).toBeInTheDocument();
  });
});
