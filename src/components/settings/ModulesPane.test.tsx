import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import ModulesPane from "./ModulesPane";
import { useSspStore } from "../../lib/store";
import type { ModuleView } from "../../types/ipc";
import type * as ipcModule from "../../lib/ipc";

vi.mock("../../lib/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof ipcModule>()),
  modulesList: vi.fn().mockResolvedValue([]),
  moduleParamsSet: vi.fn(),
}));

import { moduleParamsSet } from "../../lib/ipc";
const mockedModuleParamsSet = vi.mocked(moduleParamsSet);

function setModules(modules: ModuleView[]) {
  useSspStore.setState({
    settings: {
      capture: null,
      captureLoading: false,
      files: null,
      filesLoading: false,
      shortcuts: null,
      shortcutsLoading: false,
      modules,
      modulesLoading: false,
    },
  });
}

/* 14.1 Settings — Modules pane: module params as Linear controls. */

describe("ModulesPane (14.1)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedModuleParamsSet.mockResolvedValue({} as never);
  });

  it("shows an empty state when no modules are enabled", () => {
    setModules([]);
    render(<ModulesPane />);
    expect(screen.getByText(/No enabled modules/i)).toBeInTheDocument();
  });

  it("renders a slider for a float param and a switch for a bool param", () => {
    setModules([
      {
        dir: "/plugins",
        enabled: true,
        error: null,
      files: [],
      params: [
          { name: "gain", kind: "float", min: 0, max: 2, default: 1, value: 1 },
          { name: "invert", kind: "bool", min: 0, max: 0, default: 0, value: false },
        ],
      },
    ]);
    render(<ModulesPane />);
    expect(screen.getByText("/plugins")).toBeInTheDocument();
    expect(screen.getByLabelText("gain")).toBeInTheDocument();
    expect(screen.getByLabelText("invert")).toBeInTheDocument();
  });

  it("persists a param change via moduleParamsSet", async () => {
    setModules([
      {
        dir: "/plugins",
        enabled: true,
        error: null,
      files: [],
      params: [{ name: "gain", kind: "float", min: 0, max: 2, default: 1, value: 1 }],
      },
    ]);
    render(<ModulesPane />);
    fireEvent.change(screen.getByLabelText("gain"), { target: { value: "1.5" } });
    await waitFor(() =>
      expect(mockedModuleParamsSet).toHaveBeenCalledWith("/plugins", { gain: 1.5 }),
    );
  });
});