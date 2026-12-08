import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { RestoreOperations } from "../components/RestoreOperations";
import { acknowledgeRestoreOperation, listRestoreOperations, subscribeEvent } from "../types/ipc";

vi.mock("../types/ipc", () => ({
  IPC_EVENTS: { RESTORE_OPERATIONS_CHANGED: "changed" },
  acknowledgeRestoreOperation: vi.fn(),
  listRestoreOperations: vi.fn(),
  subscribeEvent: vi.fn(),
}));

describe("restore operation notices", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    await i18n.changeLanguage("en");
    vi.mocked(subscribeEvent).mockResolvedValue(() => {});
  });

  it("shows unresolved destinations and dismisses only after acknowledgement", async () => {
    const active = { id: "two", kind: "game", source: "archive2", target: "target2", startedAt: "2026-12-08T10:00:00Z", active: true };
    vi.mocked(listRestoreOperations).mockResolvedValueOnce([
      { id: "one", kind: "save", source: "archive", target: "target", startedAt: "2026-12-08T10:00:00Z", active: false },
      active,
    ]).mockResolvedValueOnce([active]);
    vi.mocked(acknowledgeRestoreOperation).mockResolvedValue();
    render(<RestoreOperations />);
    expect(await screen.findByText(/destination may be partial/)).toBeInTheDocument();
    expect(screen.getByText(/does not provide resume or rollback/)).toBeInTheDocument();
    expect(screen.getByText(/still running/)).toBeInTheDocument();
    const buttons = screen.getAllByRole("button", { name: /I reviewed this destination/ });
    expect(buttons).toHaveLength(1);
    fireEvent.click(buttons[0]);
    await waitFor(() => expect(acknowledgeRestoreOperation).toHaveBeenCalledWith("one"));
    await waitFor(() => expect(screen.queryByText("Destination: target")).not.toBeInTheDocument());
    expect(screen.getByText("Destination: target2")).toBeInTheDocument();
  });

  it("reports a failed operation-list request", async () => {
    vi.mocked(listRestoreOperations).mockRejectedValue(new Error("storage unavailable"));
    render(<RestoreOperations />);
    expect(await screen.findByRole("alert")).toHaveTextContent("storage unavailable");
  });
});
