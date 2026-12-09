import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import DeleteConfirm from "./DeleteConfirm";
import type * as ipcModule from "../../lib/ipc";

vi.mock("../../lib/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof ipcModule>()),
  libraryDelete: vi.fn(),
}));

import { libraryDelete } from "../../lib/ipc";
const mockLibraryDelete = vi.mocked(libraryDelete);

/* Covers destructive confirmation, close behavior, and dialog semantics. */
describe("DeleteConfirm (§5.1 / §5.7 / §5.4)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders confirmation copy", () => {
    render(
      <DeleteConfirm
        open={true}
        recordingName="screen-2026-11-01.mp4"
        recordingId={17}
        onConfirm={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(screen.getByText("Delete “screen-2026-11-01.mp4”?")).toBeInTheDocument();
    expect(screen.getByText(/Moving to trash frees disk space/)).toBeInTheDocument();
  });

  it("does not render when closed", () => {
    const { container } = render(
      <DeleteConfirm
        open={false}
        recordingName="test.mp4"
        recordingId={17}
        onConfirm={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(container.querySelector("[role=dialog]")).not.toBeInTheDocument();
  });

  it("calls onConfirm with recording id and closes on Confirm", async () => {
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <DeleteConfirm
        open={true}
        recordingName="test.mp4"
        recordingId={17}
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Move to trash/ }));
    await waitFor(() => expect(onConfirm).toHaveBeenCalledWith(17));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("calls onClose on Cancel without confirming", () => {
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <DeleteConfirm
        open={true}
        recordingName="test.mp4"
        recordingId={17}
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Cancel/ }));
    expect(onConfirm).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("danger button has error styling", () => {
    render(
      <DeleteConfirm
        open={true}
        recordingName="test.mp4"
        recordingId={17}
        onConfirm={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    const danger = screen.getByRole("button", { name: /Move to trash/ });
    expect(danger).toHaveClass("border-error");
    expect(danger).toHaveClass("text-error");
  });

  it("trash confirm deletes with trash mode exactly once and closes", async () => {
    mockLibraryDelete.mockResolvedValue({ ok: true, freedBytes: 4096, trashed: true });
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <DeleteConfirm
        open={true}
        recordingName="screen-2026-11-01.mp4"
        recordingId={17}
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Move to trash/ }));
    await waitFor(() => expect(mockLibraryDelete).toHaveBeenCalledWith(17, "trash"));
    expect(mockLibraryDelete).toHaveBeenCalledTimes(1);
    expect(onConfirm).toHaveBeenCalledWith(17);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("library-only confirm keeps files (mode library)", async () => {
    mockLibraryDelete.mockResolvedValue({ ok: true, freedBytes: 0, trashed: false });
    const onClose = vi.fn();
    render(
      <DeleteConfirm
        open={true}
        recordingName="screen-2026-11-01.mp4"
        recordingId={17}
        onConfirm={vi.fn()}
        onClose={onClose}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Remove from library only/ }));
    await waitFor(() => expect(mockLibraryDelete).toHaveBeenCalledWith(17, "library"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
