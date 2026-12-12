import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { PeriodicVerificationSettings } from "../components/settings/PeriodicVerificationSettings";
import { mockIpc } from "../test/ipcMocks";
import * as ipc from "../types/ipc";

vi.mock("../types/ipc", () => ({
  IPC_EVENTS: {
    PERIODIC_VERIFICATION_STATUS: "coldshelf://periodic-verification-status",
  },
  getPeriodicVerificationStatus: vi.fn(),
  runPeriodicVerificationNow: vi.fn(),
  saveSettings: vi.fn(),
  subscribeEvent: vi.fn(),
}));

function makeStatus(
  overrides: Partial<ipc.PeriodicVerificationStatus> = {},
): ipc.PeriodicVerificationStatus {
  return {
    enabled: false,
    running: false,
    intervalDays: 30,
    maxArchivesPerRun: 3,
    includeParityScan: false,
    lastRunAt: null,
    lastAttemptAt: null,
    nextDueAt: null,
    deferredReason: null,
    checkedCount: 0,
    healthyCount: 0,
    verifiedNoParityCount: 0,
    unavailableCount: 0,
    missingVolumesCount: 0,
    repairableCount: 0,
    unrepairableCount: 0,
    failedCount: 0,
    deferredCount: 0,
    entries: [],
    error: null,
    ...overrides,
  };
}

describe("periodic verification settings", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.getPeriodicVerificationStatus).mockResolvedValue(makeStatus());
    vi.mocked(ipc.subscribeEvent).mockResolvedValue(() => {});
    await i18n.changeLanguage("en");
  });

  it("is opt-in by default and displays resource and media availability expectations", async () => {
    const settings = mockIpc.getSettings();
    expect(settings.periodicVerification.enabled).toBe(false);

    render(<PeriodicVerificationSettings settings={settings} onSettingsSaved={vi.fn()} />);

    expect(await screen.findByText("Disabled (opt-in)")).toBeInTheDocument();
    expect(
      screen.getByText("Resource & media availability expectations"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Disconnected drives are flagged as unavailable and never marked healthy/i),
    ).toBeInTheDocument();
  });

  it("requires explicit confirmation before enabling periodic verification", async () => {
    const settings = mockIpc.getSettings();
    vi.mocked(ipc.saveSettings).mockImplementation(async (updated) => updated);
    const onSaved = vi.fn();
    const user = userEvent.setup();

    render(<PeriodicVerificationSettings settings={settings} onSettingsSaved={onSaved} />);

    const intervalInput = screen.getByLabelText("Verification interval (days, 1–365)");
    const batchInput = screen.getByLabelText("Max archives per batch (1–50)");
    await user.clear(intervalInput);
    await user.type(intervalInput, "14");
    await user.clear(batchInput);
    await user.type(batchInput, "5");
    await user.click(
      screen.getByLabelText(/Also scan Reed-Solomon parity on folder volumes/i),
    );

    await user.click(screen.getByRole("button", { name: "Enable periodic verification" }));
    expect(ipc.saveSettings).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Confirm & enable" }));

    expect(ipc.saveSettings).toHaveBeenCalledWith({
      ...settings,
      periodicVerification: {
        enabled: true,
        intervalDays: 14,
        maxArchivesPerRun: 5,
        includeParityScan: true,
      },
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
  });

  it("runs a verification batch on demand and surfaces unavailable, missing, repairable, unrepairable and failed counts", async () => {
    const settings = mockIpc.getSettings();
    vi.mocked(ipc.runPeriodicVerificationNow).mockResolvedValue(
      makeStatus({
        lastRunAt: 1_700_000_000,
        checkedCount: 5,
        healthyCount: 1,
        verifiedNoParityCount: 1,
        unavailableCount: 1,
        missingVolumesCount: 1,
        repairableCount: 1,
        unrepairableCount: 1,
        failedCount: 1,
        deferredCount: 2,
        entries: [
          {
            archiveId: "offline-1",
            title: "Offline Copy",
            archivePath: "/mnt/usb/offline",
            mediaLabel: "USB-1",
            outcome: "unavailable_media",
            checkedAt: 1_700_000_000,
            lastVerifiedAt: "2026-01-01T00:00:00Z",
            missingVolumes: [],
            detail: null,
          },
          {
            archiveId: "multi-2",
            title: "Disc Set",
            archivePath: "/mnt/usb/disc1",
            mediaLabel: "DISC-1",
            outcome: "missing_volumes",
            checkedAt: 1_700_000_000,
            lastVerifiedAt: null,
            missingVolumes: [2],
            detail: null,
          },
        ],
      }),
    );

    const user = userEvent.setup();
    render(<PeriodicVerificationSettings settings={settings} onSettingsSaved={vi.fn()} />);

    await user.click(await screen.findByRole("button", { name: "Run verification batch now" }));

    expect(await screen.findByText("Unavailable: 1")).toBeInTheDocument();
    expect(screen.getByText("Missing volumes: 1")).toBeInTheDocument();
    expect(screen.getByText("Repairable: 1")).toBeInTheDocument();
    expect(screen.getByText("Unrepairable: 1")).toBeInTheDocument();
    expect(screen.getByText("Failed / changed: 1")).toBeInTheDocument();
    expect(screen.getByText("Deferred for next batch: 2")).toBeInTheDocument();
    expect(screen.getByText("Offline Copy · USB-1")).toBeInTheDocument();
    expect(screen.getByText("Not found in conventional sibling locations: 2")).toBeInTheDocument();
  });

  it("subscribes to periodic verification status events and cleans up on unmount", async () => {
    const unlisten = vi.fn();
    let handler: ((payload: unknown) => void) | undefined;
    vi.mocked(ipc.subscribeEvent).mockImplementation(async (event, cb) => {
      if (event === ipc.IPC_EVENTS.PERIODIC_VERIFICATION_STATUS) {
        handler = cb;
      }
      return unlisten;
    });

    const { unmount } = render(
      <PeriodicVerificationSettings settings={mockIpc.getSettings()} onSettingsSaved={vi.fn()} />,
    );

    await waitFor(() => expect(handler).toBeDefined());

    act(() => {
      handler?.(
        makeStatus({
          enabled: true,
          deferredReason: "active_jobs",
          healthyCount: 2,
        }),
      );
    });

    expect(
      await screen.findByText(/Deferred because an archive or restore job was active/i),
    ).toBeInTheDocument();

    unmount();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
