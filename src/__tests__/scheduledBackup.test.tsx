import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ScheduledBackupSettings } from "../components/settings/ScheduledBackupSettings";
import { mockIpc } from "../test/ipcMocks";
import * as ipc from "../types/ipc";

vi.mock("../types/ipc", () => ({
  IPC_EVENTS: { SCHEDULED_BACKUP_STATUS: "coldshelf://scheduled-backup-status" },
  formatBytes: (bytes: number) => `${bytes} B`,
  getScheduledBackupStatus: vi.fn(),
  inspectApplicationBackup: vi.fn(),
  pickArchiveOutputDir: vi.fn(),
  saveSettings: vi.fn(),
  subscribeEvent: vi.fn(),
}));

describe("scheduled backups", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, freeBytes: null, error: null });
    vi.mocked(ipc.subscribeEvent).mockResolvedValue(() => {});
    await i18n.changeLanguage("en");
  });

  it("only enables a selected folder after confirmation and allows cancellation", async () => {
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: null };
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\backups");
    vi.mocked(ipc.saveSettings).mockImplementation(async (value) => value);
    const saved = vi.fn();
    const user = userEvent.setup();
    render(<ScheduledBackupSettings settings={settings} onSettingsSaved={saved} />);
    await user.click(screen.getByRole("button", { name: "Choose backup folder" }));
    expect(await screen.findByText("C:\\backups")).toBeInTheDocument();
    expect(ipc.saveSettings).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipc.saveSettings).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Choose backup folder" }));
    await user.click(await screen.findByRole("button", { name: "Enable schedule" }));
    expect(ipc.saveSettings).toHaveBeenCalledWith({ ...settings, scheduledBackupDir: "C:\\backups" });
    await waitFor(() => expect(saved).toHaveBeenCalledWith({ ...settings, scheduledBackupDir: "C:\\backups" }));
  });

  it("disables the schedule and displays worker errors", async () => {
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: "C:\\backups" };
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, freeBytes: null, error: "disk full" });
    vi.mocked(ipc.saveSettings).mockImplementation(async (value) => value);
    const saved = vi.fn();
    const user = userEvent.setup();
    render(<ScheduledBackupSettings settings={settings} onSettingsSaved={saved} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    await user.click(screen.getByRole("button", { name: "Disable scheduled backups" }));
    await waitFor(() => expect(saved).toHaveBeenCalledWith({ ...settings, scheduledBackupDir: null }));
  });

  it("refreshes status after a worker event and removes its listener", async () => {
    let notify: (() => void) | undefined;
    const stop = vi.fn();
    vi.mocked(ipc.subscribeEvent).mockImplementation(async (_event, handler) => {
      notify = () => handler(undefined);
      return stop;
    });
    const { unmount } = render(<ScheduledBackupSettings settings={mockIpc.getSettings()} onSettingsSaved={vi.fn()} />);
    await waitFor(() => expect(ipc.getScheduledBackupStatus).toHaveBeenCalledTimes(1));
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: "C:\\backups\\new.backup", lastAt: null, freeBytes: null, error: null });
    await act(async () => { notify?.(); });
    expect(await screen.findByText(/C:\\backups\\new\.backup/)).toBeInTheDocument();
    unmount();
    expect(stop).toHaveBeenCalledTimes(1);
  });

  it("reports low free space and does not treat an unavailable measurement as zero", async () => {
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: "C:\\backups" };
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, freeBytes: 123, error: null });
    const { rerender } = render(<ScheduledBackupSettings settings={settings} onSettingsSaved={vi.fn()} />);
    expect(await screen.findByText(/123 B available/)).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Less than 1 GiB");
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, freeBytes: null, error: null });
    rerender(<ScheduledBackupSettings settings={{ ...settings, scheduledBackupDir: "D:\\backups" }} onSettingsSaved={vi.fn()} />);
    expect(await screen.findByText(/Free space unavailable/)).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("ignores older status responses after refreshes and folder changes", async () => {
    let notify: (() => void) | undefined;
    let resolveOld!: (value: ipc.ScheduledBackupStatus) => void;
    let resolvePreviousFolder!: (value: ipc.ScheduledBackupStatus) => void;
    const old = new Promise<ipc.ScheduledBackupStatus>((resolve) => { resolveOld = resolve; });
    const previousFolder = new Promise<ipc.ScheduledBackupStatus>((resolve) => { resolvePreviousFolder = resolve; });
    vi.mocked(ipc.subscribeEvent).mockImplementation(async (_event, handler) => {
      notify = () => handler(undefined);
      return () => {};
    });
    const newer = { lastPath: null, lastAt: null, freeBytes: 2 * 1024 ** 3, error: null };
    vi.mocked(ipc.getScheduledBackupStatus).mockReturnValueOnce(old).mockResolvedValue(newer);
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: "C:\\backups" };
    const { rerender } = render(<ScheduledBackupSettings settings={settings} onSettingsSaved={vi.fn()} />);
    await waitFor(() => expect(ipc.getScheduledBackupStatus).toHaveBeenCalledTimes(1));
    await act(async () => { notify?.(); });
    expect(await screen.findByText(/2147483648 B available/)).toBeInTheDocument();
    await act(async () => { resolveOld({ ...newer, freeBytes: 1 }); await old; });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    vi.mocked(ipc.getScheduledBackupStatus).mockReturnValueOnce(previousFolder);
    await act(async () => { notify?.(); });
    rerender(<ScheduledBackupSettings settings={{ ...settings, scheduledBackupDir: "D:\\backups" }} onSettingsSaved={vi.fn()} />);
    await waitFor(() => expect(ipc.getScheduledBackupStatus).toHaveBeenCalledTimes(4));
    expect(await screen.findByText(/2147483648 B available/)).toBeInTheDocument();
    await act(async () => { resolvePreviousFolder({ ...newer, freeBytes: 1 }); await previousFolder; });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("inspects the last successful backup without scheduling a restore and reports failures", async () => {
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: "C:\\backups" };
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({
      lastPath: "C:\\backups\\last.coldshelf-backup", lastAt: 1_700_000_000, freeBytes: null, error: null,
    });
    vi.mocked(ipc.inspectApplicationBackup).mockResolvedValue({
      fileCount: 2, totalBytes: 100, inaccessiblePaths: ["C:\\missing"], sourceBlake3: "hash",
    });
    const user = userEvent.setup();
    render(<ScheduledBackupSettings settings={settings} onSettingsSaved={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "Inspect last scheduled backup" }));
    expect(ipc.inspectApplicationBackup).toHaveBeenCalledWith("C:\\backups\\last.coldshelf-backup");
    expect(await screen.findByText("C:\\missing")).toBeInTheDocument();
    vi.mocked(ipc.inspectApplicationBackup).mockRejectedValue(new Error("Backup unavailable"));
    await user.click(screen.getByRole("button", { name: "Inspect last scheduled backup" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Backup unavailable");
    expect(screen.queryByText("C:\\missing")).not.toBeInTheDocument();
  });

  it("discards an inspection when the backup folder changes", async () => {
    let finish!: (value: ipc.BackupPreview) => void;
    vi.mocked(ipc.inspectApplicationBackup).mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    vi.mocked(ipc.getScheduledBackupStatus)
      .mockResolvedValueOnce({ lastPath: "C:\\old.backup", lastAt: null, freeBytes: null, error: null })
      .mockResolvedValue({ lastPath: "D:\\new.backup", lastAt: null, freeBytes: null, error: null });
    const settings = { ...mockIpc.getSettings(), scheduledBackupDir: "C:\\backups" };
    const user = userEvent.setup();
    const { rerender } = render(<ScheduledBackupSettings settings={settings} onSettingsSaved={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "Inspect last scheduled backup" }));
    rerender(<ScheduledBackupSettings settings={{ ...settings, scheduledBackupDir: "D:\\backups" }} onSettingsSaved={vi.fn()} />);
    expect(await screen.findByText(/D:\\new\.backup/)).toBeInTheDocument();
    await act(async () => { finish({ fileCount: 1, totalBytes: 1, inaccessiblePaths: ["C:\\stale"], sourceBlake3: "hash" }); });
    expect(screen.queryByText("C:\\stale")).not.toBeInTheDocument();
  });
});
