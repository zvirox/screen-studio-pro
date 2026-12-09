import { render, screen, fireEvent } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import SettingsView from "./SettingsView";
import { useSspStore } from "../../lib/store";

/* DESIGN.md v6.2 §4.3 / §6.0 — Settings shell law: a real 200px rail with
   all eight sections, one content scroll owner, no nested <main>, and the
   compact rail declared as a horizontal scroller. */

describe("SettingsView shell (§4.3 / §6.0)", () => {
  beforeEach(() => {
    useSspStore.setState({
      view: "settings",
      settingsSection: "camera",
      loadCaptureSettings: vi.fn().mockResolvedValue(undefined),
      loadFilesSettings: vi.fn().mockResolvedValue(undefined),
      loadShortcutsSettings: vi.fn().mockResolvedValue(undefined),
      loadModules: vi.fn().mockResolvedValue(undefined),
      loadFirstRunCompleted: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("exposes ten keyboard-accessible categories and switches the expanded pane", () => {
    render(<SettingsView/>);
    expect(document.querySelectorAll("button[aria-expanded]")).toHaveLength(10);
    const camera = screen.getByRole("button",{name:"Camera PiP"});
    expect(camera).toHaveAttribute("aria-expanded","true");
    const audio = screen.getByRole("button",{name:"Audio"});
    fireEvent.click(audio);
    expect(audio).toHaveAttribute("aria-expanded","true");
    expect(camera).toHaveAttribute("aria-expanded","false");
    expect(screen.getByRole("switch",{name:"Microphone enabled"})).toBeVisible();
    fireEvent.click(audio);
    expect(audio).toHaveAttribute("aria-expanded","false");
  });
});
