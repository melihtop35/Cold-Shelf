import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ArchiveHealthDashboard } from "../components/ArchiveHealthDashboard";
import {
  discoverSiblingVolumes,
  getPeriodicVerificationStatus,
  lastArchiveVerification,
  repairShelfVolume,
  scanShelfHealth,
  subscribeEvent,
  verifyArchive,
  type ShelfArchiveRecord,
} from "../types/ipc";

const taskProgressHandlers = new Set<(payload: unknown) => void>();

vi.mock("../types/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../types/ipc")>();
  return {
    IPC_EVENTS: actual.IPC_EVENTS,
    formatBytes: actual.formatBytes,
    subscribeEvent: vi.fn(),
    discoverSiblingVolumes: vi.fn(),
    getPeriodicVerificationStatus: vi.fn(),
    lastArchiveVerification: vi.fn(),
    repairShelfVolume: vi.fn(),
    scanShelfHealth: vi.fn(),
    verifyArchive: vi.fn(),
  };
});

const archive: ShelfArchiveRecord = {
  archiveId: "one", store: "steam", storeAppId: "123", title: "Game", buildVersion: "1",
  mediaLabel: "USB", shelfId: null, volumeCount: 2, originalSizeBytes: 1, compressedSizeBytes: 1,
  archivePath: "archive", archivedAt: "2026-12-08T10:00:00Z",
};

describe("archive health overview", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    taskProgressHandlers.clear();
    vi.mocked(subscribeEvent).mockImplementation(async (event, cb) => {
      if (event === "coldshelf://task-progress") {
        taskProgressHandlers.add(cb as (payload: unknown) => void);
        return () => {
          taskProgressHandlers.delete(cb as (payload: unknown) => void);
        };
      }
      return () => {};
    });
    await i18n.changeLanguage("en");
    vi.mocked(getPeriodicVerificationStatus).mockResolvedValue({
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
    });
  });

  it("reports history, missing volumes and on-demand parity without implying full health", async () => {
    vi.mocked(lastArchiveVerification).mockResolvedValue("2026-12-08T10:00:00Z");
    vi.mocked(discoverSiblingVolumes).mockResolvedValue({
      archiveId: "one", total: 2, notDiscovered: [2], issues: [],
    });
    vi.mocked(scanShelfHealth).mockResolvedValue({
      volumeDir: "archive", status: "damaged_repairable", redundancyPct: 10,
      totalDataShards: 4, totalParityShards: 1, damagedDataShards: [1],
      damagedParityShards: [], damagedFiles: ["chunk"], message: "damage",
    });
    const inspect = vi.fn();
    render(<ArchiveHealthDashboard archives={[archive]} onInspect={inspect} />);
    expect(lastArchiveVerification).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    expect(await screen.findByText("Not found in conventional sibling locations: 2")).toBeInTheDocument();
    expect(screen.getByText(/historical result does not guarantee current integrity/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Check this volume's parity" }));
    expect(await screen.findByText(/damage appears repairable; no repair was performed/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "archive" }));
    expect(inspect).toHaveBeenCalledWith("archive");
  });

  it("reports inaccessible locations instead of calling them healthy", async () => {
    vi.mocked(lastArchiveVerification).mockRejectedValue(new Error("offline"));
    vi.mocked(discoverSiblingVolumes).mockRejectedValue(new Error("not mounted"));
    render(<ArchiveHealthDashboard archives={[archive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("not mounted");
    expect(screen.getByText(/Verification history unavailable: Error: offline/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check this volume's parity" })).toBeDisabled();
    expect(scanShelfHealth).not.toHaveBeenCalled();
  });

  it("does not display a parity result if the archive disconnects during the check", async () => {
    vi.mocked(lastArchiveVerification).mockResolvedValue(null);
    vi.mocked(discoverSiblingVolumes)
      .mockResolvedValueOnce({ archiveId: "one", total: 1, notDiscovered: [], issues: [] })
      .mockRejectedValueOnce(new Error("disconnected"));
    vi.mocked(scanShelfHealth).mockResolvedValue({
      volumeDir: "archive", status: "healthy", redundancyPct: 10, totalDataShards: 4,
      totalParityShards: 1, damagedDataShards: [], damagedParityShards: [], damagedFiles: [], message: "",
    });
    render(<ArchiveHealthDashboard archives={[archive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    fireEvent.click(await screen.findByRole("button", { name: "Check this volume's parity" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("disconnected");
    expect(screen.queryByText(/Selected volume parity: healthy/)).not.toBeInTheDocument();
  });

  it("does not offer directory parity scanning for ISO images", async () => {
    vi.mocked(lastArchiveVerification).mockResolvedValue(null);
    vi.mocked(discoverSiblingVolumes).mockResolvedValue({ archiveId: "one", total: 1, notDiscovered: [], issues: [] });
    render(<ArchiveHealthDashboard archives={[{ ...archive, archivePath: "Disk1.ISO" }]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    expect(await screen.findByText(/ISO images are not supported/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check this volume's parity" })).toBeDisabled();
  });

  it("discards checks after the catalog selection changes", async () => {
    let finish!: (value: string | null) => void;
    vi.mocked(lastArchiveVerification).mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
    const { rerender } = render(<ArchiveHealthDashboard archives={[archive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    rerender(<ArchiveHealthDashboard archives={[]} onInspect={vi.fn()} />);
    finish(null);
    await waitFor(() => expect(discoverSiblingVolumes).not.toHaveBeenCalled());
    expect(screen.queryByText("Game")).not.toBeInTheDocument();
  });

  it("renders a live byte-level progress bar while checking parity and clears on completion", async () => {
    let finishParity!: (value: unknown) => void;
    vi.mocked(lastArchiveVerification).mockResolvedValue(null);
    vi.mocked(discoverSiblingVolumes).mockResolvedValue({
      archiveId: "one", total: 1, notDiscovered: [], issues: [],
    });
    vi.mocked(scanShelfHealth).mockImplementation(
      () => new Promise((resolve) => { finishParity = resolve as (value: unknown) => void; }),
    );

    render(<ArchiveHealthDashboard archives={[archive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    const parityBtn = await screen.findByRole("button", { name: "Check this volume's parity" });
    fireEvent.click(parityBtn);

    const progressBox = await screen.findByTestId("dashboard-parity-progress");
    expect(within(progressBox).getByRole("progressbar")).toBeInTheDocument();
    expect(within(progressBox).getByText(/Scanning bit-rot parity health/i)).toBeInTheDocument();

    await waitFor(() => expect(taskProgressHandlers.size).toBeGreaterThan(0));
    act(() => {
      for (const handler of taskProgressHandlers) {
        handler({
          task: "scan_health",
          stage: "verifying_payload",
          currentItem: "payload/data.tar.zst",
          current: 52_428_800,
          total: 104_857_600,
          done: false,
        });
      }
    });

    const bar = within(progressBox).getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "50");
    expect(within(progressBox).getByText(/Verifying payload files \(BLAKE3\)/i)).toBeInTheDocument();
    expect(within(progressBox).getByText(/50% · 50\.00 MiB \/ 100 MiB · payload\/data\.tar\.zst/i)).toBeInTheDocument();

    await act(async () => {
      finishParity({
        volumeDir: "archive", status: "healthy", redundancyPct: 10,
        totalDataShards: 16, totalParityShards: 2,
        damagedDataShards: [], damagedParityShards: [], damagedFiles: [], message: "ok",
      });
    });

    await waitFor(() => {
      expect(screen.queryByTestId("dashboard-parity-progress")).not.toBeInTheDocument();
    });
    expect(await screen.findByText(/Selected volume parity: healthy/i)).toBeInTheDocument();
  });

  it("never counts unverified or un-parity-scanned archives as healthy", async () => {
    const secondArchive: ShelfArchiveRecord = {
      ...archive,
      archiveId: "two",
      title: "Verified Game",
      volumeCount: 1,
      archivePath: "archive-two",
    };
    vi.mocked(lastArchiveVerification)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("2026-12-09T10:00:00Z");
    vi.mocked(discoverSiblingVolumes)
      .mockResolvedValueOnce({ archiveId: "one", total: 1, notDiscovered: [], issues: [] })
      .mockResolvedValueOnce({ archiveId: "two", total: 1, notDiscovered: [], issues: [] });

    render(<ArchiveHealthDashboard archives={[archive, secondArchive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));

    const summary = await screen.findByTestId("dashboard-health-summary");
    expect(within(summary).getByText("Healthy: 0")).toBeInTheDocument();
    expect(within(summary).getByText("Verified (no parity): 1")).toBeInTheDocument();
    expect(within(summary).getByText("Unverified: 1")).toBeInTheDocument();
    expect(screen.getByText("Unverified archives are never counted as healthy.")).toBeInTheDocument();
    const badges = screen.getAllByTestId("archive-health-badge");
    expect(badges.map((node) => node.textContent)).toEqual([
      "Unverified",
      "Verified (no parity)",
    ]);
  });

  it("surfaces payload verification failures for a single archive without altering unrelated rows", async () => {
    const secondArchive: ShelfArchiveRecord = {
      ...archive,
      archiveId: "two",
      title: "Unrelated Game",
      volumeCount: 1,
      archivePath: "archive-two",
    };
    vi.mocked(lastArchiveVerification)
      .mockResolvedValueOnce("2026-12-08T10:00:00Z")
      .mockResolvedValueOnce("2026-12-08T10:00:00Z");
    vi.mocked(discoverSiblingVolumes)
      .mockResolvedValueOnce({ archiveId: "one", total: 1, notDiscovered: [], issues: [] })
      .mockResolvedValueOnce({ archiveId: "two", total: 1, notDiscovered: [], issues: [] });
    vi.mocked(verifyArchive).mockRejectedValueOnce(new Error("blake3 mismatch on chunk 1"));

    render(<ArchiveHealthDashboard archives={[archive, secondArchive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));

    const verifyButtons = await screen.findAllByRole("button", { name: "Verify payload" });
    fireEvent.click(verifyButtons[0]);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /Payload verification failed: Error: blake3 mismatch on chunk 1/i,
    );
    expect(verifyArchive).toHaveBeenCalledTimes(1);
    expect(verifyArchive).toHaveBeenCalledWith("archive");
    const badges = screen.getAllByTestId("archive-health-badge");
    expect(badges.map((node) => node.textContent)).toEqual([
      "Verification failed",
      "Verified (no parity)",
    ]);
  });

  it("requires confirmation to repair repairable damage and re-scans parity without touching other archives", async () => {
    const secondArchive: ShelfArchiveRecord = {
      ...archive,
      archiveId: "two",
      title: "Unrelated Game",
      volumeCount: 1,
      archivePath: "archive-two",
    };
    vi.mocked(lastArchiveVerification)
      .mockResolvedValueOnce("2026-12-08T10:00:00Z")
      .mockResolvedValueOnce("2026-12-08T10:00:00Z");
    vi.mocked(discoverSiblingVolumes).mockImplementation(async (p) => ({
      archiveId: p === "archive" ? "one" : "two",
      total: 1,
      notDiscovered: [],
      issues: [],
    }));
    vi.mocked(scanShelfHealth)
      .mockResolvedValueOnce({
        volumeDir: "archive",
        status: "damaged_repairable",
        redundancyPct: 10,
        totalDataShards: 16,
        totalParityShards: 4,
        damagedDataShards: [0],
        damagedParityShards: [],
        damagedFiles: ["payload/data.tar.zst.001"],
        message: "repairable",
      })
      .mockResolvedValueOnce({
        volumeDir: "archive",
        status: "healthy",
        redundancyPct: 10,
        totalDataShards: 16,
        totalParityShards: 4,
        damagedDataShards: [],
        damagedParityShards: [],
        damagedFiles: [],
        message: "repaired",
      });
    vi.mocked(repairShelfVolume).mockResolvedValueOnce({
      volumeDir: "archive",
      repaired: true,
      repairedDataShards: 1,
      repairedParityShards: 0,
      finalStatus: "healthy",
      message: "ok",
    });

    render(<ArchiveHealthDashboard archives={[archive, secondArchive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));

    const parityButtons = await screen.findAllByRole("button", { name: "Check this volume's parity" });
    fireEvent.click(parityButtons[0]);

    const repairBtn = await screen.findByRole("button", { name: "Repair this volume" });
    fireEvent.click(repairBtn);
    expect(repairShelfVolume).not.toHaveBeenCalled();

    fireEvent.click(await screen.findByRole("button", { name: "Confirm repair" }));

    expect(
      await screen.findByText(/Repaired 1 data shard\(s\) and 0 parity shard\(s\)/i),
    ).toBeInTheDocument();
    expect(repairShelfVolume).toHaveBeenCalledTimes(1);
    expect(repairShelfVolume).toHaveBeenCalledWith("archive");
    expect(scanShelfHealth).toHaveBeenCalledTimes(2);
    expect(scanShelfHealth).toHaveBeenNthCalledWith(1, "archive");
    expect(scanShelfHealth).toHaveBeenNthCalledWith(2, "archive");
    const badges = screen.getAllByTestId("archive-health-badge");
    expect(badges.map((node) => node.textContent)).toEqual([
      "Healthy",
      "Verified (no parity)",
    ]);
  });

  it("shows unrepairable status without offering an in-place repair button", async () => {
    vi.mocked(lastArchiveVerification).mockResolvedValue("2026-12-08T10:00:00Z");
    vi.mocked(discoverSiblingVolumes).mockResolvedValue({
      archiveId: "one",
      total: 1,
      notDiscovered: [],
      issues: [],
    });
    vi.mocked(scanShelfHealth).mockResolvedValue({
      volumeDir: "archive",
      status: "damaged_unrepairable",
      redundancyPct: 10,
      totalDataShards: 16,
      totalParityShards: 2,
      damagedDataShards: [0, 1, 2],
      damagedParityShards: [0, 1],
      damagedFiles: ["payload/data.tar.zst.001"],
      message: "too damaged",
    });

    render(<ArchiveHealthDashboard archives={[archive]} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByText("Archive health overview"));
    fireEvent.click(screen.getByRole("button", { name: "Check archive locations" }));
    fireEvent.click(await screen.findByRole("button", { name: "Check this volume's parity" }));

    expect(
      await screen.findByText(/Selected volume parity: damage is not repairable with available parity/i),
    ).toBeInTheDocument();
    expect(screen.getByTestId("archive-health-badge")).toHaveTextContent("Unrepairable");
    expect(screen.queryByRole("button", { name: "Repair this volume" })).not.toBeInTheDocument();
  });
});
