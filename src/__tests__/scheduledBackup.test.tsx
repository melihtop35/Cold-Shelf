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
  getScheduledBackupStatus: vi.fn(),
  pickArchiveOutputDir: vi.fn(),
  saveSettings: vi.fn(),
  subscribeEvent: vi.fn(),
}));

describe("scheduled backups", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, error: null });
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
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: null, lastAt: null, error: "disk full" });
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
    vi.mocked(ipc.getScheduledBackupStatus).mockResolvedValue({ lastPath: "C:\\backups\\new.backup", lastAt: null, error: null });
    await act(async () => { notify?.(); });
    expect(await screen.findByText(/C:\\backups\\new\.backup/)).toBeInTheDocument();
    unmount();
    expect(stop).toHaveBeenCalledTimes(1);
  });
});
