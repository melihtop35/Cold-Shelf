import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ArchiveHealthDashboard } from "../components/ArchiveHealthDashboard";
import { discoverSiblingVolumes, lastArchiveVerification, scanShelfHealth, type ShelfArchiveRecord } from "../types/ipc";

vi.mock("../types/ipc", () => ({
  discoverSiblingVolumes: vi.fn(),
  lastArchiveVerification: vi.fn(),
  scanShelfHealth: vi.fn(),
}));

const archive: ShelfArchiveRecord = {
  archiveId: "one", store: "steam", storeAppId: "123", title: "Game", buildVersion: "1",
  mediaLabel: "USB", shelfId: null, volumeCount: 2, originalSizeBytes: 1, compressedSizeBytes: 1,
  archivePath: "archive", archivedAt: "2026-12-08T10:00:00Z",
};

describe("archive health overview", () => {
  beforeEach(async () => { vi.resetAllMocks(); await i18n.changeLanguage("en"); });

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
});
