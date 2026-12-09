import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { RestoreOperations } from "../components/RestoreOperations";
import {
  acknowledgeRestoreOperation,
  listRestoreOperations,
  resumeRestoreOperation,
  rollbackRestoreOperation,
  subscribeEvent,
  type RestoreOperation,
} from "../types/ipc";

vi.mock("../types/ipc", () => ({
  IPC_EVENTS: {
    RESTORE_OPERATIONS_CHANGED: "changed",
    TASK_PROGRESS: "coldshelf://task-progress",
  },
  formatBytes: (bytes: number) => `${bytes} B`,
  acknowledgeRestoreOperation: vi.fn(),
  listRestoreOperations: vi.fn(),
  rollbackRestoreOperation: vi.fn(),
  resumeRestoreOperation: vi.fn(),
  subscribeEvent: vi.fn(),
}));

function makeOperation(overrides: Partial<RestoreOperation> = {}): RestoreOperation {
  return {
    id: "op-1",
    kind: "save",
    source: "archive",
    target: "target",
    startedAt: "2026-12-08T10:00:00Z",
    active: false,
    updatedAt: "2026-12-08T10:00:01Z",
    stage: "installing",
    strategy: "backup_and_rollback",
    archiveId: "arch-1",
    saveSetIndex: null,
    saveSourceKind: null,
    workspaceDir: "target/.coldshelf-op-1",
    safetyDir: null,
    destinationExistedBefore: true,
    verifyExtractedFiles: true,
    registerWithStore: false,
    totalFiles: 3,
    stagedFiles: 3,
    installedFiles: 1,
    backedUpFiles: 1,
    filesystemType: "NTFS",
    recoverySupported: true,
    unsupportedReason: null,
    lastError: null,
    canRollback: true,
    rollbackReason: null,
    canResume: true,
    resumeReason: null,
    ...overrides,
  };
}

describe("restore operation notices & recovery", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    await i18n.changeLanguage("en");
    vi.mocked(subscribeEvent).mockResolvedValue(() => {});
  });

  it("shows unresolved destinations, recovery actions, and dismisses only after acknowledgement", async () => {
    const active = makeOperation({
      id: "two",
      kind: "game",
      source: "archive2",
      target: "target2",
      active: true,
      canRollback: false,
      rollbackReason: "Operation is currently running.",
      canResume: false,
      resumeReason: "Operation is currently running.",
    });
    const interrupted = makeOperation({
      id: "one",
      kind: "save",
      source: "archive",
      target: "target",
      active: false,
      canRollback: false,
      rollbackReason: "Direct replace used without rollback backups.",
      canResume: false,
      resumeReason: "Direct replace used without rollback backups.",
      recoverySupported: false,
      unsupportedReason: "Direct replace used without rollback backups.",
    });
    vi.mocked(listRestoreOperations)
      .mockResolvedValueOnce([interrupted, active])
      .mockResolvedValueOnce([active]);
    vi.mocked(acknowledgeRestoreOperation).mockResolvedValue();

    render(<RestoreOperations />);
    expect(await screen.findByText(/destination may be partial/)).toBeInTheDocument();
    expect(screen.getByText(/roll back changes, or resume from a verified stage/i)).toBeInTheDocument();
    expect(screen.getByText(/still running/)).toBeInTheDocument();
    expect(screen.getByText(/Rollback unavailable:/)).toBeInTheDocument();

    const buttons = screen.getAllByRole("button", { name: /I reviewed this destination/ });
    expect(buttons).toHaveLength(1);
    fireEvent.click(buttons[0]);
    await waitFor(() => expect(acknowledgeRestoreOperation).toHaveBeenCalledWith("one"));
    await waitFor(() => expect(screen.queryByText("Destination: target")).not.toBeInTheDocument());
    expect(screen.getByText("Destination: target2")).toBeInTheDocument();
  });

  it("executes rollback and displays recovery outcome", async () => {
    const op = makeOperation({ id: "rb-1", kind: "game", canRollback: true, canResume: true });
    vi.mocked(listRestoreOperations)
      .mockResolvedValueOnce([op])
      .mockResolvedValueOnce([]);
    vi.mocked(rollbackRestoreOperation).mockResolvedValue({
      operationId: "rb-1",
      action: "rollback",
      kind: "game",
      destination: "D:\\Games\\Portal 2",
      restoredOriginalFiles: 2,
      removedNewFiles: 1,
      installedFiles: 0,
      cleanedWorkspace: true,
      detail: "Rolled back",
    });

    render(<RestoreOperations />);
    fireEvent.click(await screen.findByRole("button", { name: "Roll back changes" }));
    await waitFor(() => expect(rollbackRestoreOperation).toHaveBeenCalledWith("rb-1"));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Rollback complete: restored 2 original file(s) and removed 1 new file(s).",
    );
  });

  it("executes resume and retains notice on recovery failure", async () => {
    const op = makeOperation({ id: "res-1", kind: "game", canRollback: true, canResume: true });
    vi.mocked(listRestoreOperations)
      .mockResolvedValueOnce([op])
      .mockResolvedValueOnce([op])
      .mockResolvedValueOnce([]);
    vi.mocked(resumeRestoreOperation)
      .mockRejectedValueOnce(new Error("Staged file failed BLAKE3 verification"))
      .mockResolvedValueOnce({
        operationId: "res-1",
        action: "resume",
        kind: "game",
        destination: "D:\\Games\\Portal 2",
        restoredOriginalFiles: 0,
        removedNewFiles: 0,
        installedFiles: 3,
        cleanedWorkspace: true,
        detail: "Resumed",
      });

    render(<RestoreOperations />);
    fireEvent.click(await screen.findByRole("button", { name: "Resume restore" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Staged file failed BLAKE3 verification",
    );
    expect(screen.getByRole("button", { name: "Roll back changes" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Resume restore" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Resume complete: installed 3 verified file(s).",
    );
  });

  it("reports a failed operation-list request", async () => {
    vi.mocked(listRestoreOperations).mockRejectedValue(new Error("storage unavailable"));
    render(<RestoreOperations />);
    expect(await screen.findByRole("alert")).toHaveTextContent("storage unavailable");
  });

  it("streams live percentage progress bar while rolling back or resuming", async () => {
    const listeners = new Map<string, (payload: unknown) => void>();
    vi.mocked(subscribeEvent).mockImplementation(async (eventName: string, cb) => {
      listeners.set(eventName, cb as (payload: unknown) => void);
      return () => {
        listeners.delete(eventName);
      };
    });

    const op = makeOperation({ id: "rb-live", kind: "game", canRollback: true, canResume: true });
    vi.mocked(listRestoreOperations)
      .mockResolvedValueOnce([op])
      .mockResolvedValueOnce([]);

    let resolveRollback!: (val: {
      operationId: string;
      action: "rollback";
      kind: "game";
      destination: string;
      restoredOriginalFiles: number;
      removedNewFiles: number;
      installedFiles: number;
      cleanedWorkspace: boolean;
      detail: string;
    }) => void;
    vi.mocked(rollbackRestoreOperation).mockImplementation(
      () => new Promise((resolve) => { resolveRollback = resolve; }),
    );

    render(<RestoreOperations />);
    fireEvent.click(await screen.findByRole("button", { name: "Roll back changes" }));

    expect(await screen.findByRole("progressbar")).toBeInTheDocument();
    await waitFor(() => expect(listeners.has("coldshelf://task-progress")).toBe(true));

    await act(async () => {
      listeners.get("coldshelf://task-progress")?.({
        task: "restore_recovery_action",
        stage: "rolling_back",
        currentItem: "bin/game.exe",
        current: 50,
        total: 100,
        done: false,
      });
    });

    expect(await screen.findByText("Rolling back to original files")).toBeInTheDocument();
    expect(screen.getByText(/50% \(50\/100\)/)).toBeInTheDocument();

    await act(async () => {
      resolveRollback({
        operationId: "rb-live",
        action: "rollback",
        kind: "game",
        destination: "D:\\Games\\Portal 2",
        restoredOriginalFiles: 100,
        removedNewFiles: 0,
        installedFiles: 0,
        cleanedWorkspace: true,
        detail: "Rolled back",
      });
    });

    await waitFor(() => expect(screen.queryByRole("progressbar")).not.toBeInTheDocument());
  });
});
