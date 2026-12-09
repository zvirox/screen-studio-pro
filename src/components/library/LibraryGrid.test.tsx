import { render, screen, fireEvent } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import LibraryGrid from "./LibraryGrid";
import { useSspStore, type LibrarySlice } from "../../lib/store";
import type * as ipcModule from "../../lib/ipc";

vi.mock("../../lib/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof ipcModule>()),
  libraryList: vi.fn().mockResolvedValue({ items: [], total: 0, page: { limit: 50, offset: 0 } }),
  libraryDelete: vi.fn().mockResolvedValue({ ok: true }),
}));

import { libraryList } from "../../lib/ipc";
const mockLibraryList = vi.mocked(libraryList);

const EMPTY_LIBRARY: LibrarySlice = {
  status: "ready",
  error: null,
  items: [],
  total: 0,
  limit: 50,
  offset: 0,
  filter: {},
  sort: { field: "created_at", direction: "desc" },
  selectedRecording: null,
  drawerOpen: false,
};

const RECORDING = {
  id: 17,
  path: "/home/z/Videos/SSP/screen-2026-11-01-1412.mp4",
  fileName: "screen-2026-11-01-1412.mp4",
  kind: "recording",
  container: "mp4",
  status: "ready" as const,
  durationMs: 102550,
  width: 2560,
  height: 1440,
  fps: 60,
  sizeBytes: 147174400,
  encoder: "vaapi",
  isHwEncoder: true,
  audioJson: null,
  chapterJson: null,
  thumbPath: "/home/z/.local/share/screen-studio-pro/thumbs/screen-2026-11-01-1412.png",
  deletedAt: null,
  createdAt: "2026-11-01T14:05:00Z",
  updatedAt: "2026-11-01T14:05:00Z",
};

const MISSING_RECORDING = {
  ...RECORDING,
  id: 18,
  fileName: "screen-2026-11-01-1413.mp4",
  status: "missing" as const,
};

describe("LibraryGrid (§5.5 / §6.3)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(console, "error").mockImplementation((msg: unknown) => {
      if (typeof msg === "string" && msg.includes("not wrapped in act")) {
        return;
      }
      console.error(msg);
    });
    useSspStore.setState({ library: EMPTY_LIBRARY });
  });

  it("shows empty state with Go to Record chip", async () => {
    render(<LibraryGrid />);
    expect(
      await screen.findByRole("heading", { name: "Nothing recorded yet" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Choose a source on the Record tab, then hit Record. Your clips will land here.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Go to Record/ })).toBeInTheDocument();
  });

  it("shows search empty state with Clear search chip", async () => {
    mockLibraryList.mockResolvedValue({ items: [], total: 0, page: { limit: 50, offset: 0 } });
    useSspStore.setState({
      library: { ...EMPTY_LIBRARY, items: [], total: 0, status: "idle" } as LibrarySlice,
    });
    render(<LibraryGrid />);
    // Wait for loadLibrary() to complete before searching
    await vi.waitFor(() => expect(mockLibraryList).toHaveBeenCalled());
    const searchInput = screen.getByLabelText("Search recordings");
    expect(searchInput).toHaveAttribute("type", "search");
    fireEvent.change(searchInput, {
      target: { value: "demo" },
    });
    await vi.waitFor(() =>
      expect(mockLibraryList).toHaveBeenLastCalledWith(
        50,
        0,
        { search: "demo" },
        { field: "created_at", direction: "desc" },
      ),
    );
    expect(await screen.findByText("No recordings match “demo”")).toHaveClass("wrap-anywhere");
    expect(screen.getByRole("button", { name: /Clear search/ })).toBeInTheDocument();
  });

  it("shows skeleton grid while loading", () => {
    useSspStore.setState({ library: { ...EMPTY_LIBRARY, status: "loading" } as LibrarySlice });
    render(<LibraryGrid />);
    const container = screen.getByTestId("library-grid");
    // 8 skeleton cards × 3 pulse elements each (thumb + 2 meta lines)
    expect(container.querySelectorAll(".animate-pulse")).toHaveLength(24);
  });

  it("shows error state with retry", async () => {
    const err = {
      kind: "disk" as const,
      code: "disk.write_failed" as const,
      userMessage: "Disk write failed.",
      details: null,
      retryable: true,
    };
    mockLibraryList.mockRejectedValue(err);
    useSspStore.setState({ library: { ...EMPTY_LIBRARY, status: "idle" } as LibrarySlice });
    render(<LibraryGrid />);
    await vi.waitFor(() =>
      expect(
        screen.getByRole("heading", { name: "Could not load recordings" }),
      ).toBeInTheDocument(),
    );
    expect(screen.getByText("Disk write failed.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Try again/ }));
    await vi.waitFor(() => expect(mockLibraryList).toHaveBeenCalledTimes(2));
  });

  it("shows missing-file chip on missing recording card", () => {
    useSspStore.setState({
      library: { ...EMPTY_LIBRARY, items: [MISSING_RECORDING] } as LibrarySlice,
    });
    render(<LibraryGrid />);
    expect(screen.getByText("File missing")).toBeInTheDocument();
    expect(screen.getByText("screen-2026-11-01-1413.mp4")).toBeInTheDocument();
  });

  it("renders recording cards normally", () => {
    useSspStore.setState({ library: { ...EMPTY_LIBRARY, items: [RECORDING] } as LibrarySlice });
    render(<LibraryGrid />);
    expect(screen.getByText("screen-2026-11-01-1412.mp4")).toBeInTheDocument();
    expect(screen.getByText("1:42")).toBeInTheDocument();
    expect(screen.getByText(/140\.4 MB/)).toBeInTheDocument();
  });

  it("keeps card actions available without making the article a nested button", () => {
    useSspStore.setState({ library: { ...EMPTY_LIBRARY, items: [RECORDING] } as LibrarySlice });
    render(<LibraryGrid />);

    const card = screen.getByRole("article");
    expect(card).not.toHaveAttribute("role", "button");
    expect(card).not.toHaveAttribute("tabindex");
    expect(
      screen.getByRole("button", { name: `Open recording ${RECORDING.fileName}` }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open recording" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy path" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Delete recording" })).toBeInTheDocument();
    expect(screen.getByText("1:42")).toHaveClass("bg-[var(--hero-canvas-bg)]", "text-ink");
    expect(screen.getByText(/140\.4 MB/)).toHaveClass("text-ink-secondary");
  });
});
