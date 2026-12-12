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
  pickArchiveOutputDir: vi.fn(),
  createApplicationBackup: vi.fn(),
  inspectApplicationBackup: vi.fn(),
  rehearseApplicationBackup: vi.fn(),
  scheduledApplicationRestore: vi.fn(),
  applicationRestoreResult: vi.fn(),
  scheduleApplicationRestore: vi.fn(),
  cancelScheduledApplicationRestore: vi.fn(),
  clearApplicationRestoreResult: vi.fn(),
}));

function makePreview(overrides: Partial<ipc.BackupPreview> = {}): ipc.BackupPreview {
  return {
    formatVersion: 1,
    encryptionState: "unencrypted",
    fileCount: 2,
    personalArtworkCount: 0,
    totalBytes: 123,
    inaccessiblePaths: [],
    sourceBlake3: "hash",
    ...overrides,
  };
}

describe("application backups", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.subscribeEvent).mockResolvedValue(() => {});
    vi.mocked(ipc.scheduledApplicationRestore).mockResolvedValue(false);
    vi.mocked(ipc.applicationRestoreResult).mockResolvedValue(null);
    await i18n.changeLanguage("en");
  });

  it("clearly distinguishes application data from game archives, saves, account links, and unencrypted storage", () => {
    render(<ApplicationBackupSettings />);
    expect(screen.getByText("Unencrypted (v1)")).toBeInTheDocument();
    expect(screen.getByText(/Application backups are NOT encrypted/)).toBeInTheDocument();
    expect(screen.getByText(/SQLite catalog & shelf index/)).toBeInTheDocument();
    expect(screen.getByText(/Game files & physical game archives, game saves & standalone save backups, store account links/)).toBeInTheDocument();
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
      .mockResolvedValueOnce(makePreview({ inaccessiblePaths: ["X:\\missing"] }))
      .mockRejectedValueOnce(new Error("checksum mismatch"));
    const user = userEvent.setup();
    render(<ApplicationBackupSettings />);
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    expect(await screen.findByText("X:\\missing")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("checksum mismatch"));
    expect(screen.queryByText("X:\\missing")).not.toBeInTheDocument();
  });

  it("rehearses recovery in an isolated sandbox and to an empty folder without touching live data", async () => {
    vi.mocked(ipc.pickApplicationBackup).mockResolvedValue("C:\\backup.coldshelf-backup");
    const preview = makePreview({ personalArtworkCount: 3, sourceBlake3: "expected-hash" });
    vi.mocked(ipc.inspectApplicationBackup).mockResolvedValue(preview);
    vi.mocked(ipc.rehearseApplicationBackup)
      .mockResolvedValueOnce({
        preview,
        sqliteIntegrityOk: true,
        catalogSchemaCompatible: true,
        catalogGameCount: 12,
        shelfArchiveCount: 4,
        personalGameCount: 5,
        verifiedSaveLocationCount: 2,
        printDesignCount: 1,
        personalArtworkVerifiedCount: 3,
        settingsValid: true,
        accountsExcluded: true,
        schedulingDisabledAfterRestore: true,
        liveDataUntouched: true,
        rehearsalOutputDir: null,
        liveDataFreeBytes: 2048,
        estimatedRestoreRequiredBytes: 1024,
        sufficientSpaceForRestore: true,
        warnings: [],
      })
      .mockResolvedValueOnce({
        preview,
        sqliteIntegrityOk: true,
        catalogSchemaCompatible: true,
        catalogGameCount: 12,
        shelfArchiveCount: 4,
        personalGameCount: 5,
        verifiedSaveLocationCount: 2,
        printDesignCount: 1,
        personalArtworkVerifiedCount: 3,
        settingsValid: true,
        accountsExcluded: true,
        schedulingDisabledAfterRestore: true,
        liveDataUntouched: true,
        rehearsalOutputDir: "D:\\rehearsal-empty",
        liveDataFreeBytes: 512,
        estimatedRestoreRequiredBytes: 1024,
        sufficientSpaceForRestore: false,
        warnings: ["Insufficient space warning"],
      });
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("D:\\rehearsal-empty");

    const user = userEvent.setup();
    render(<ApplicationBackupSettings />);
    await user.click(screen.getByRole("button", { name: "Inspect backup" }));
    expect(await screen.findByText(/3 personal artwork file/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Rehearse recovery" }));
    expect(ipc.rehearseApplicationBackup).toHaveBeenCalledWith("C:\\backup.coldshelf-backup", null);
    expect(await screen.findByText(/live application data was not modified/)).toBeInTheDocument();
    expect(screen.getByText(/12 owned games, 4 shelf archives, 5 personal records/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Rehearse to empty folder" }));
    expect(ipc.rehearseApplicationBackup).toHaveBeenCalledWith("C:\\backup.coldshelf-backup", "D:\\rehearsal-empty");
    expect(await screen.findByText(/D:\\rehearsal-empty/)).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(/512 B free/);
  });

  it("requires a restore confirmation and binds it to the inspected content", async () => {
    vi.mocked(ipc.pickApplicationBackup).mockResolvedValue("C:\\backup.coldshelf-backup");
    const preview = makePreview({ sourceBlake3: "expected-hash" });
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
