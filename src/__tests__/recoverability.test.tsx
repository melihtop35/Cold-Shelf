import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { RecoverabilityOverview } from "../components/RecoverabilityOverview";
import { discoverSiblingVolumes, findArchiveCopies, getOfflinePlayAttestation, setOfflinePlayAttestation, lastArchiveVerification, listSaveSets, type SaveSetSummary, type ArchiveCopySearchResult } from "../types/ipc";

vi.mock("../types/ipc", () => ({ discoverSiblingVolumes: vi.fn(), findArchiveCopies: vi.fn(), listSaveSets: vi.fn(), lastArchiveVerification: vi.fn(), getOfflinePlayAttestation: vi.fn(), setOfflinePlayAttestation: vi.fn() }));

describe("archive recoverability", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(lastArchiveVerification).mockResolvedValue(null);
    vi.mocked(getOfflinePlayAttestation).mockResolvedValue(null);
    await i18n.changeLanguage("en");
  });
  afterEach(cleanup);

  it("records and removes an explicitly self-reported offline test", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(setOfflinePlayAttestation)
      .mockResolvedValueOnce("2026-12-08T10:00:00Z")
      .mockResolvedValueOnce(null);
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    const confirmation = await screen.findByRole("checkbox", { name: /personally tested the game offline/ });
    await waitFor(() => expect(confirmation).toBeEnabled());
    const save = screen.getByRole("button", { name: "Record my offline test" });
    expect(save).toBeDisabled();
    fireEvent.click(confirmation);
    fireEvent.click(save);
    expect(await screen.findByText(/This is not an automatic verification/)).toBeInTheDocument();
    expect(setOfflinePlayAttestation).toHaveBeenCalledWith("archive", "one", true);
    fireEvent.click(screen.getByRole("button", { name: "Remove my report" }));
    await waitFor(() => expect(screen.queryByText(/This is not an automatic verification/)).not.toBeInTheDocument());
    expect(setOfflinePlayAttestation).toHaveBeenLastCalledWith("archive", "one", false);
  });

  it("surfaces report loading failures and does not permit overwriting unknown state", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(getOfflinePlayAttestation).mockRejectedValue(new Error("offline report unavailable"));
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("offline report unavailable");
    expect(screen.getByRole("checkbox", { name: /personally tested the game offline/ })).toBeDisabled();
  });

  it("distinguishes unverified integrity and absent structured saves from offline readiness", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    expect(screen.getByText("Archive integrity has not been verified during this session.")).toBeInTheDocument();
    expect(await screen.findByText(/No structured save sets listed/)).toBeInTheDocument();
    expect(screen.getByText("Offline play and activation: not verified.")).toBeInTheDocument();
    expect(screen.getByText(/Source: Steam/)).toBeInTheDocument();
    expect(screen.getByText(/Steam may require signing in/)).toBeInTheDocument();
  });

  it("uses source-specific instructions without claiming that restoration or activation succeeded", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    const { rerender } = render(<RecoverabilityOverview path="archive" archiveId="one" store="epic" verified={false} />);
    expect(screen.getByText(/Epic Games Launcher/)).toBeInTheDocument();
    rerender(<RecoverabilityOverview path="archive" archiveId="one" store="playstation" verified={false} />);
    expect(screen.getByText(/PlayStation titles are catalog-only/)).toBeInTheDocument();
    rerender(<RecoverabilityOverview path="archive" archiveId="one" store="gog" verified={false} />);
    expect(screen.getByText(/GOG GALAXY/)).toBeInTheDocument();
    expect(await screen.findByText(/No structured save sets listed/)).toBeInTheDocument();
  });

  it.each([
    ["amazon", "Amazon Games"],
    ["ea", "EA app"],
    ["ubisoft", "Ubisoft Connect"],
    ["xbox", "Xbox app"],
    ["manual", "executable"],
  ] as const)("shows cautious restore guidance for %s", async (store, text) => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    render(<RecoverabilityOverview path="archive" archiveId="one" store={store} verified={false} />);
    expect(screen.getByText(new RegExp(`After restoring.*${text}`))).toBeInTheDocument();
    expect(screen.getByText("Offline play and activation: not verified.")).toBeInTheDocument();
    expect(await screen.findByText(/No structured save sets listed/)).toBeInTheDocument();
  });

  it("reports selected archive save sets and a completed verification without claiming full save coverage", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([{ source: "save", isDirectory: true, fileCount: 1 }]);
    render(<RecoverabilityOverview path="archive" archiveId="one" store="gog" verified />);
    expect(screen.getByText("The game payload was verified during this session; save extras were not verified.")).toBeInTheDocument();
    expect(await screen.findByText(/1 structured save set/)).toHaveTextContent("does not establish that all saves are present");
  });

  it("does not display an old archive's late save result for a newly selected archive", async () => {
    let resolveOld!: (value: SaveSetSummary[]) => void;
    vi.mocked(listSaveSets)
      .mockImplementationOnce(() => new Promise((resolve) => { resolveOld = resolve; }))
      .mockRejectedValueOnce(new Error("Cannot read archive"));
    const { rerender } = render(<RecoverabilityOverview path="old" archiveId="one" store="steam" verified={false} />);
    rerender(<RecoverabilityOverview path="new" archiveId="two" store="gog" verified={false} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Cannot read archive");
    resolveOld([{ source: "old", isDirectory: true, fileCount: 1 }]);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("Cannot read archive"));
    expect(screen.queryByText(/1 structured save set/)).not.toBeInTheDocument();
  });

  it("reloads save information when another archive replaces the selected location", async () => {
    let resolveOld!: (value: SaveSetSummary[]) => void;
    vi.mocked(listSaveSets)
      .mockImplementationOnce(() => new Promise((resolve) => { resolveOld = resolve; }))
      .mockResolvedValueOnce([]);
    const { rerender } = render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    rerender(<RecoverabilityOverview path="archive" archiveId="two" store="steam" verified={false} />);
    expect(await screen.findByText(/No structured save sets listed/)).toBeInTheDocument();
    resolveOld([{ source: "old", isDirectory: true, fileCount: 1 }]);
    await waitFor(() => expect(screen.queryByText(/1 structured save set/)).not.toBeInTheDocument());
    expect(listSaveSets).toHaveBeenCalledTimes(2);
    expect(listSaveSets).toHaveBeenLastCalledWith("archive", "two");
  });

  it("reports an archive identity mismatch instead of showing save information", async () => {
    vi.mocked(listSaveSets).mockRejectedValue(new Error("Archive changed; inspect it again"));
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Archive changed; inspect it again");
    expect(screen.queryByText(/No structured save sets listed/)).not.toBeInTheDocument();
  });

  it("shows historical verification only for the selected archive and location", async () => {
    let resolveOld!: (value: string | null) => void;
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(lastArchiveVerification)
      .mockImplementationOnce(() => new Promise((resolve) => { resolveOld = resolve; }))
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("2026-12-08T10:00:00Z");
    const { rerender } = render(<RecoverabilityOverview path="old" archiveId="one" store="steam" verified={false} />);
    rerender(<RecoverabilityOverview path="new" archiveId="two" store="steam" verified={false} />);
    expect(await screen.findByText(/No successful game-payload verification recorded/)).toBeInTheDocument();
    resolveOld("2026-12-01T10:00:00Z");
    await waitFor(() => expect(screen.queryByText(/Last successful game-payload/)).not.toBeInTheDocument());
    rerender(<RecoverabilityOverview path="new" archiveId="two" store="steam" verified />);
    expect(await screen.findByText(/This historical result does not guarantee current integrity/)).toBeInTheDocument();
    expect(lastArchiveVerification).toHaveBeenLastCalledWith("new", "two");
  });

  it("shows matching locations and folder errors, and opens the selected location", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(findArchiveCopies).mockResolvedValue({
      copies: [{ path: "copy", lastVerifiedAt: null }],
      errors: [{ folder: "offline", message: "unavailable" }],
    });

    const inspect = vi.fn();
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} onInspectCopy={inspect} />);
    fireEvent.click(screen.getByRole("button", { name: "Find archive locations" }));
    fireEvent.click(await screen.findByRole("button", { name: "copy" }));
    expect(inspect).toHaveBeenCalledWith("copy");
    expect(screen.getByRole("alert")).toHaveTextContent("Could not scan offline: unavailable");
    expect(findArchiveCopies).toHaveBeenCalledWith("one");
  });

  it("reports undiscovered sibling volumes and mismatched candidates without claiming integrity", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(discoverSiblingVolumes).mockResolvedValue({
      archiveId: "one", total: 3, notDiscovered: [2],
      issues: [{ index: 2, path: "Disk2.iso", message: "wrong archive" }],
    });
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Check sibling volumes" }));
    expect(await screen.findByText("2 of 3 volume manifests found.")).toBeInTheDocument();
    expect(screen.getByText("Not found in conventional sibling locations: 2")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("wrong archive");
    expect(screen.getByText(/does not verify payload integrity/)).toBeInTheDocument();
  });

  it("ignores a late location search after switching archives", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    let resolveSearch!: (result: ArchiveCopySearchResult) => void;
    vi.mocked(findArchiveCopies).mockImplementationOnce(() => new Promise((resolve) => { resolveSearch = resolve; }));
    const { rerender } = render(<RecoverabilityOverview path="old" archiveId="one" store="steam" verified={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Find archive locations" }));
    rerender(<RecoverabilityOverview path="new" archiveId="two" store="steam" verified={false} />);
    resolveSearch({ copies: [{ path: "old-copy", lastVerifiedAt: null }], errors: [] });
    await waitFor(() => expect(screen.queryByText("old-copy")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Find archive locations" })).toBeEnabled();
  });
});
