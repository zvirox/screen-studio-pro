import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import Sidebar from "./Sidebar";
import { useSspStore, INITIAL_SESSION, INITIAL_SOURCE } from "../../lib/store";

/* DESIGN v7.0 §4.2 — sidebar shell: workspace tabs, menu deep-links into
   settings sections, capture inspector host, persisted collapse. */

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ minimize: vi.fn().mockResolvedValue(undefined) }),
}));

describe("Sidebar (DESIGN v7.0)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    useSspStore.setState({
      view: "record",
      settingsSection: "camera",
      source: INITIAL_SOURCE,
      session: INITIAL_SESSION,
    });
  });

  it("opens all seven workspaces by keyboard",()=>{
    render(<Sidebar/>);
    expect(screen.getAllByRole("tab")).toHaveLength(7);
    fireEvent.keyDown(screen.getByRole("tab",{name:"Capture"}),{key:"End"});
    expect(useSspStore.getState().view).toBe("health");
    fireEvent.keyDown(screen.getByRole("tab",{name:"System Health"}),{key:"Home"});
    expect(screen.getByRole("tab",{name:"Dashboard"})).toHaveFocus();
  });
});
