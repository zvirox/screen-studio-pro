import { describe, expect, it } from "vitest";
import { formatStats } from "./format";
import type { RecordingStatsEvt } from "../types/ipc";

function stats(overrides: Partial<RecordingStatsEvt> = {}): RecordingStatsEvt {
  return {
    fps: 59.8,
    droppedFrames: 12,
    bitrateKbps: 12_100,
    encodeTimeMs: 5.2,
    lufs: null,
    truePeak: 0,
    dropClass: "none",
    dropRatio: 0,
    encodeLatencyUs: 0,
    rssBytes: null,
    ...overrides,
  };
}

describe("formatStats overload banners (12.1)", () => {
  it("renders the encoder banner when encoder drops dominate", () => {
    const line = formatStats(stats({ dropClass: "encoder", dropRatio: 0.8 }));
    expect(line).toContain("Encoder overloaded");
  });

  it("renders the capture banner when capture drops dominate", () => {
    const line = formatStats(stats({ dropClass: "capture", dropRatio: 0.5 }));
    expect(line).toContain("Capture starvation");
  });

  it("omits the banner below the dominance threshold", () => {
    const line = formatStats(stats({ dropClass: "encoder", dropRatio: 0.49 }));
    expect(line).not.toContain("overloaded");
    expect(line).not.toContain("starvation");
  });

  it("omits the banner when no tier dominates (class none)", () => {
    const line = formatStats(stats({ dropClass: "none", dropRatio: 0.9 }));
    expect(line).not.toContain("overloaded");
    expect(line).not.toContain("starvation");
  });
});

describe("formatStats loudness (11.4)", () => {
  it("renders LUFS and true-peak dBFS when present", () => {
    const line = formatStats(stats({ lufs: -23.04, truePeak: 0.5 }));
    expect(line).toContain("-23.0 LUFS");
    expect(line).toContain("-6.0 dBFS TP");
  });

  it("omits LUFS/TP before the meter gates", () => {
    const line = formatStats(stats());
    expect(line).not.toContain("LUFS");
    expect(line).not.toContain("dBFS TP");
  });
});
