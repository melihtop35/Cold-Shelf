import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ApplicationBackupSettings } from "../components/settings/ApplicationBackupSettings";
import * as ipc from "../types/ipc";

vi.mock("../types/ipc", () => ({
  IPC_EVENTS: { TASK_PROGRESS: "coldshelf://task-progress" },
  formatBytes: (n: number) => `${n} B`,
  subscribeEvent: vi.fn(async () => () => {}),
  pickApplicationBackup: vi.fn(),
  createApplicationBackup: vi.fn(),
  inspectApplicationBackup: vi.fn(),
  scheduledApplicationRestore: vi.fn(),
  applicationRestoreResult: vi.fn(),
  scheduleApplicationRestore: vi.fn(),
  cancelScheduledApplicationRestore: vi.fn(),
  clearApplicationRestoreResult: vi.fn(),
}));

describe("application backups", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.subscribeEvent).mockResolvedValue(() => {});
    vi.mocked(ipc.scheduledApplicationRestore).mockResolvedValue(false);
    vi.mocked(ipc.applicationRestoreResult).mockResolvedValue(null);
    await i18n.changeLanguage("en");
  });

  it("requires a destination and explicit confirmation before creating", async () => {
    vi.mocked(ipc.pickApplicationBackup).mockResolvedValue("C:\\backup.coldshelf-backup");
    vi.mocked(ipc.createApplicationBackup).mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<ApplicationBackupSettings />);
    await user.click(screen.getByRole("button", { name: "Create backup" }));
    expect(ipc.createApplicationBackup).not.toHaveBeenCalled();
    expect(await screen.findByText("C:\\backup.coldshelf-backup")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Confirm backup" }));
    expect(ipc.createApplicationBackup).toHaveBeenCalledWith("C:\\backup.coldshelf-backup");
    expect(await screen.findByRole("status")).toHaveTextContent("Backup created.");
  });

  it("shows failed validation and never presents an old preview as current", async () => {
    vi.mocked(ipc.pickApplicationBackup).mockResolvedValue("C:\\backup.coldshelf-backup");
    vi.mocked(ipc.inspectApplicationBackup)
      .mockResolvedValueOnce({ fileCount: 2, totalBytes: 123, inaccessiblePaths: ["X:\\missing"], sourceBlake3: "hash" })
      .mockRejectedValueOnce(new Error("checksum mismatch"));
    const user = userEvent.setup();
    render(<ApplicationBackupSettings />);
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    expect(await screen.findByText("X:\\missing")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("checksum mismatch"));
    expect(screen.queryByText("X:\\missing")).not.toBeInTheDocument();
  });

  it("requires a restore confirmation and binds it to the inspected content", async () => {
    vi.mocked(ipc.pickApplicationBackup).mockResolvedValue("C:\\backup.coldshelf-backup");
    const preview = { fileCount: 2, totalBytes: 123, inaccessiblePaths: [], sourceBlake3: "expected-hash" };
    vi.mocked(ipc.inspectApplicationBackup).mockResolvedValue(preview);
    vi.mocked(ipc.scheduleApplicationRestore).mockResolvedValue(preview);
    const user = userEvent.setup();
    render(<ApplicationBackupSettings />);
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    const restore = await screen.findByRole("button", { name: "Restore this backup" });
    await waitFor(() => expect(restore).toBeEnabled());
    await user.click(restore);
    expect(ipc.scheduleApplicationRestore).not.toHaveBeenCalled();
    expect(screen.getByText(/This replaces the catalog and settings/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Schedule restore" }));
    expect(ipc.scheduleApplicationRestore).toHaveBeenCalledWith("C:\\backup.coldshelf-backup", "expected-hash");
    expect(await screen.findByRole("button", { name: "Cancel scheduled restore" })).toBeInTheDocument();
  });
});
