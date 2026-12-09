import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { SaveSelector, type SaveSelection } from "../components/archive-wizard/SaveSelector";
import { GameSaveBackups } from "../components/GameSaveBackups";
import { SaveRestore } from "../components/SaveRestore";
import { mockIpc } from "../test/ipcMocks";
import * as ipc from "../types/ipc";

vi.mock("../types/ipc", async (importOriginal) => ({
  IPC_EVENTS: {
    RESTORE_OPERATIONS_CHANGED: "coldshelf://restore-operations-changed",
    TASK_PROGRESS: "coldshelf://task-progress",
  },
  subscribeEvent: vi.fn(async () => () => {}),
  formatBytes: (await importOriginal<typeof ipc>()).formatBytes,
  discoverSaveCandidates: vi.fn(),
  updateSaveLocationDatabase: vi.fn(),
  inspectArchiveExtraPaths: vi.fn(),
  pickArchiveExtraFiles: vi.fn(),
  pickArchiveExtraFolder: vi.fn(),
  listSaveSets: vi.fn(),
  createOriginalSaveDirectory: vi.fn(),
  pickArchiveOutputDir: vi.fn(),
  previewSaveRestore: vi.fn(),
  restoreSaveSet: vi.fn(),
  listVerifiedSaveLocations: vi.fn(),
  addVerifiedSaveLocation: vi.fn(),
  removeVerifiedSaveLocation: vi.fn(),
  createSaveBackup: vi.fn(),
  listSaveBackups: vi.fn(),
  createOriginalSaveBackupDirectory: vi.fn(),
  previewSaveBackupRestore: vi.fn(),
  restoreSaveBackup: vi.fn(),
  deleteSaveBackup: vi.fn(),
}));

function SaveSelectorHarness() {
  const [selection, setSelection] = useState<SaveSelection>({ items: [], confirmed: false });
  return <SaveSelector game={mockIpc.getUnifiedLibrary()[0].installedGame!} selection={selection} onChange={setSelection} disabled={false} />;
}

function report(candidates: ipc.SaveCandidate[] = []): ipc.SaveDiscoveryReport {
  return {
    candidates,
    database: { origin: "bundled", revision: "test", gameCount: 1, updatedAt: null },
    matchedGame: "Test game",
    warnings: [],
  };
}

function sampleRecovery(overrides: Partial<ipc.RestoreRecoveryPreflight> = {}): ipc.RestoreRecoveryPreflight {
  return {
    destination: "C:\\target",
    destinationExists: true,
    filesystemType: "NTFS",
    sameFilesystemStaging: true,
    supportsRollback: true,
    supportsResume: true,
    supportsHardLinks: true,
    requiredBytes: 1024,
    availableBytes: 10_000_000,
    hasSufficientSpace: true,
    conflictBytes: 512,
    recommendedStrategy: "backup_and_rollback",
    unsupportedReason: null,
    ...overrides,
  };
}

describe("save protection", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    vi.mocked(ipc.subscribeEvent).mockResolvedValue(() => {});
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report());
    vi.mocked(ipc.listVerifiedSaveLocations).mockResolvedValue([]);
    vi.mocked(ipc.listSaveBackups).mockResolvedValue([]);
    await i18n.changeLanguage("en");
  });

  it("uses an explicitly preview-only report and rejects updates in the browser", async () => {
    const actual = await vi.importActual<typeof ipc>("../types/ipc");
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    expect(await actual.discoverSaveCandidates(game)).toEqual({
      candidates: [],
      database: { origin: "bundled", revision: "preview", gameCount: 0, updatedAt: null },
      matchedGame: null,
      warnings: ["unmatched_game"],
    });
    await expect(actual.updateSaveLocationDatabase()).rejects.toThrow("requires the desktop application");
  });

  it("does not select discovered paths and requires an explicit selection confirmation", async () => {
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    const item = { path: "C:\\saves", fileName: "saves", sizeBytes: 12, isDir: true, fileCount: 1, category: "folder" };
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([{ path: item.path, source: "steam_userdata_remote", confidence: "candidate" }]));
    vi.mocked(ipc.inspectArchiveExtraPaths).mockResolvedValue([item]);
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    expect(screen.getByText("No save locations selected")).toBeInTheDocument();
    await user.click(screen.getByText(`Save files: ${game.title}`));
    const candidatePath = await screen.findByText("C:\\saves");
    expect(ipc.discoverSaveCandidates).toHaveBeenCalledTimes(1);
    expect(ipc.updateSaveLocationDatabase).not.toHaveBeenCalled();
    const row = candidatePath.closest("li");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add: C:\\saves" }));
    expect(screen.getByText("1 selected location(s) not confirmed")).toBeInTheDocument();
    expect(screen.getAllByText("C:\\saves")).toHaveLength(1);
    expect(screen.getByText("C:\\saves").closest("li")).toBe(row);
    const confirmation = await screen.findByRole("checkbox");
    expect(confirmation).not.toBeChecked();
    await user.click(confirmation);
    expect(confirmation).toBeChecked();
    expect(screen.getByText("1 selected location(s) confirmed")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove: C:\\saves" }));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add: C:\\saves" }).closest("li")).toBe(row);
  });

  it("merges Windows path variants and manual selections into the same row", async () => {
    const path = "C:\\Games\\Test\\saves";
    const item = { path, fileName: "saves", sizeBytes: 12, isDir: true, fileCount: 1, category: "folder" };
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path, source: "game_directory", confidence: "candidate" },
      { path: "c:/games/test/saves/", source: "game_directory", confidence: "candidate" },
    ]));
    vi.mocked(ipc.pickArchiveExtraFolder).mockResolvedValue(item);
    vi.mocked(ipc.pickArchiveExtraFiles).mockResolvedValue([{ ...item, path: "c:/GAMES/Test/saves/" }]);
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText(path);
    await user.click(screen.getByRole("button", { name: "Choose save folder" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /^Add:/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Choose save files" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByText("1 selected location(s) not confirmed")).toBeInTheDocument();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: `Remove: ${path}` }));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByRole("button", { name: `Add: ${path}` })).toBeEnabled();
    expect(screen.getByText("No save locations selected")).toBeInTheDocument();
  });

  it("keeps case-sensitive Linux locations separate", async () => {
    const paths = ["/home/player/Game/saves", "/home/player/game/saves"];
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report(paths.map((path) => ({
      path, source: "game_directory", confidence: "candidate",
    }))));
    vi.mocked(ipc.inspectArchiveExtraPaths).mockImplementation(async ([path]) => [{
      path, fileName: "saves", sizeBytes: 1, isDir: true, fileCount: 1, category: "folder",
    }]);
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText(paths[0]);
    for (const path of paths) await user.click(screen.getByRole("button", { name: `Add: ${path}` }));
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByText("2 selected location(s) not confirmed")).toBeInTheDocument();
  });

  it("keeps a failed candidate unselected and reports the inspection error", async () => {
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path: "C:\\saves", source: "game_directory", confidence: "candidate" },
    ]));
    vi.mocked(ipc.inspectArchiveExtraPaths).mockRejectedValue(new Error("Access denied"));
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText("C:\\saves");
    await user.click(screen.getByRole("button", { name: "Add: C:\\saves" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Access denied");
    expect(screen.getByRole("button", { name: "Add: C:\\saves" })).toBeEnabled();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("ignores stale scans after the game changes", async () => {
    let finishFirst!: (result: ipc.SaveDiscoveryReport) => void;
    vi.mocked(ipc.discoverSaveCandidates)
      .mockImplementationOnce(() => new Promise((resolve) => { finishFirst = resolve; }))
      .mockResolvedValueOnce(report([{ path: "C:\\new", source: "ludusavi_manifest", confidence: "candidate" }]));
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    const props = { selection: { items: [], confirmed: false }, onChange: vi.fn(), disabled: false };
    const { rerender } = render(<SaveSelector game={game} {...props} />);
    rerender(<SaveSelector game={{ ...game, installPath: "C:\\other", title: "Other game" }} {...props} />);
    await userEvent.click(screen.getByText(/^Save files:/));
    expect(await screen.findByText("C:\\new")).toBeInTheDocument();
    finishFirst(report([{ path: "C:\\old", source: "game_directory", confidence: "candidate" }]));
    await waitFor(() => expect(screen.queryByText("C:\\old")).not.toBeInTheDocument());
    expect(screen.getByText("Database candidate (Ludusavi / PCGamingWiki)")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("updates only on request, rescans, and preserves confirmed selections", async () => {
    const path = "C:\\saves";
    const item = { path, fileName: "saves", sizeBytes: 12, isDir: true, fileCount: 1, category: "folder" };
    const initial = report([{ path, source: "ludusavi_manifest", confidence: "candidate" }]);
    const updated = { ...initial, database: { ...initial.database, origin: "updated", revision: "new" }, warnings: ["unsupported_entries" as const] };
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValueOnce(initial).mockResolvedValueOnce(updated);
    vi.mocked(ipc.updateSaveLocationDatabase).mockResolvedValue(updated.database);
    vi.mocked(ipc.inspectArchiveExtraPaths).mockResolvedValue([item]);
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText(path);
    await user.click(screen.getByRole("button", { name: `Add: ${path}` }));
    await user.click(screen.getByRole("checkbox"));
    expect(ipc.updateSaveLocationDatabase).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Update database manually (Internet required)" }));
    await waitFor(() => expect(ipc.discoverSaveCandidates).toHaveBeenCalledTimes(2));
    expect(ipc.updateSaveLocationDatabase).toHaveBeenCalledTimes(1);
    expect(await screen.findByText(/registry entries or unsupported paths/)).toBeInTheDocument();
    expect(screen.getByRole("checkbox")).toBeChecked();
    expect(screen.getByText(/Manually updated, revision new/)).toBeInTheDocument();
  });

  it("surfaces update errors without replacing earlier results", async () => {
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([{ path: "C:\\saves", source: "game_directory", confidence: "candidate" }]));
    vi.mocked(ipc.updateSaveLocationDatabase).mockRejectedValue(new Error("Offline"));
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText("C:\\saves");
    await user.click(screen.getByRole("button", { name: "Update database manually (Internet required)" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Offline");
    expect(screen.getByText("C:\\saves")).toBeInTheDocument();
    expect(ipc.discoverSaveCandidates).toHaveBeenCalledTimes(1);
  });

  it("preserves results when the rescan after an update fails", async () => {
    const initial = report([{ path: "C:\\saves", source: "game_directory", confidence: "candidate" }]);
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValueOnce(initial).mockRejectedValueOnce(new Error("Scan failed"));
    vi.mocked(ipc.updateSaveLocationDatabase).mockResolvedValue(initial.database);
    const user = userEvent.setup();
    render(<SaveSelectorHarness />);
    await user.click(screen.getByText(/^Save files:/));
    await screen.findByText("C:\\saves");
    await user.click(screen.getByRole("button", { name: "Update database manually (Internet required)" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Scan failed");
    expect(screen.getByText("C:\\saves")).toBeInTheDocument();
  });

  it("ignores a scan completed while disabled and scans again when enabled", async () => {
    let finishFirst!: (result: ipc.SaveDiscoveryReport) => void;
    vi.mocked(ipc.discoverSaveCandidates)
      .mockImplementationOnce(() => new Promise((resolve) => { finishFirst = resolve; }))
      .mockResolvedValueOnce(report([{ path: "C:\\new", source: "game_directory", confidence: "candidate" }]));
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    const props = { game, selection: { items: [], confirmed: false }, onChange: vi.fn() };
    const { rerender } = render(<SaveSelector {...props} disabled={false} />);
    rerender(<SaveSelector {...props} disabled />);
    finishFirst(report([{ path: "C:\\old", source: "game_directory", confidence: "candidate" }]));
    rerender(<SaveSelector {...props} disabled={false} />);
    await userEvent.click(screen.getByText(/^Save files:/));
    expect(await screen.findByText("C:\\new")).toBeInTheDocument();
    expect(screen.queryByText("C:\\old")).not.toBeInTheDocument();
  });

  it("previews conflicts and restores only after explicit confirmation", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\new");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\old", target: "C:\\new", files: ["slot.sav"], conflicts: ["slot.sav"], steamCloudPath: true, token: "verified", recovery: sampleRecovery({ destination: "C:\\new" }) });
    vi.mocked(ipc.restoreSaveSet).mockResolvedValue({ safetyDirectory: "C:\\new\\safety", restoredFiles: 1 });
    const user = userEvent.setup();
    render(<SaveRestore path={"C:\\archive"} disabled={false} />);
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(await screen.findByText("Existing files to replace: 1")).toBeInTheDocument();
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    expect(screen.getByText(/Cloud synchronization status and cloud saves are not checked/)).toBeInTheDocument();
    expect(screen.getByText(/destination matches this game's Steam userdata remote folder layout/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    await user.click(screen.getByRole("button", { name: "Confirm save restore" }));
    expect(ipc.restoreSaveSet).toHaveBeenCalledWith("C:\\archive", 0, "C:\\new", "verified");
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("C:\\new\\safety"));
  });

  it("offers the archived folder as a destination without restoring until confirmed", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\Documents\\20XX", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.createOriginalSaveDirectory).mockResolvedValue("C:\\Documents\\20XX");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\Documents\\20XX", target: "C:\\Documents\\20XX", files: ["slot.sav"], conflicts: ["slot.sav"], steamCloudPath: false, token: "verified", recovery: sampleRecovery({ destination: "C:\\Documents\\20XX" }) });
    vi.mocked(ipc.restoreSaveSet).mockResolvedValue({ safetyDirectory: "C:\\Documents\\20XX\\safety", restoredFiles: 1 });
    const user = userEvent.setup();
    render(<SaveRestore path={"C:\\archive"} expectedArchiveId="archive-id" disabled={false} />);
    await user.click(await screen.findByRole("radio"));
    expect(ipc.listSaveSets).toHaveBeenCalledWith("C:\\archive", "archive-id");
    expect(ipc.createOriginalSaveDirectory).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Use original folder (create if missing)" }));
    expect(ipc.createOriginalSaveDirectory).toHaveBeenCalledWith("C:\\archive", 0, "archive-id");
    expect(await screen.findByText("Destination: C:\\Documents\\20XX")).toBeInTheDocument();
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    expect(await screen.findByText("Existing files to replace: 1")).toBeInTheDocument();
    expect(ipc.previewSaveRestore).toHaveBeenCalledWith("C:\\archive", 0, "C:\\Documents\\20XX");
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    await user.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    await user.click(screen.getByRole("button", { name: "Confirm save restore" }));
    expect(ipc.restoreSaveSet).toHaveBeenCalledWith("C:\\archive", 0, "C:\\Documents\\20XX", "verified");
  });

  it("does not offer a file path as an original destination folder", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\Documents\\slot.sav", isDirectory: false, fileCount: 1 }]);
    render(<SaveRestore path="C:\\archive" expectedArchiveId="archive-id" disabled={false} />);
    await userEvent.click(await screen.findByRole("radio"));
    expect(screen.queryByRole("button", { name: "Use original folder (create if missing)" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose destination folder" })).toBeEnabled();
  });

  it("requires a decision for each save set and allows an explicit skip", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([
      { source: "C:\\first", isDirectory: true, fileCount: 1 },
      { source: "C:\\second", isDirectory: true, fileCount: 1 },
    ]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\target");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\first", target: "C:\\target", files: ["slot.sav"], conflicts: [], steamCloudPath: false, token: "verified", recovery: sampleRecovery() });
    vi.mocked(ipc.restoreSaveSet).mockResolvedValue({ safetyDirectory: null, restoredFiles: 1 });
    const onPendingChange = vi.fn();
    const user = userEvent.setup();
    render(<SaveRestore path="C:\\archive" disabled={false} onPendingChange={onPendingChange} />);
    const radios = await screen.findAllByRole("radio");
    await waitFor(() => expect(onPendingChange).toHaveBeenLastCalledWith(true));
    await user.click(radios[0]);
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(await screen.findByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    await user.click(screen.getByRole("button", { name: "Confirm save restore" }));
    await screen.findByText(/Restored 1 file/);
    expect(onPendingChange).toHaveBeenLastCalledWith(true);
    await user.click(screen.getByRole("button", { name: "Skip remaining save sets" }));
    await waitFor(() => expect(onPendingChange).toHaveBeenLastCalledWith(false));
    expect(ipc.restoreSaveSet).toHaveBeenCalledTimes(1);
  });

  it("keeps a failed preview pending until explicitly skipped", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\saves", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\target");
    vi.mocked(ipc.previewSaveRestore).mockRejectedValue(new Error("Access denied"));
    const onPendingChange = vi.fn();
    const user = userEvent.setup();
    render(<SaveRestore path="C:\\archive" disabled={false} onPendingChange={onPendingChange} />);
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Access denied");
    expect(onPendingChange).toHaveBeenLastCalledWith(true);
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Skip remaining save sets" }));
    await waitFor(() => expect(onPendingChange).toHaveBeenLastCalledWith(false));
  });

  it("reports archive inspection errors instead of showing stale save sets", async () => {
    vi.mocked(ipc.listSaveSets)
      .mockResolvedValueOnce([{ source: "C:\\old", isDirectory: true, fileCount: 1 }])
      .mockRejectedValueOnce(new Error("Archive changed"));
    const user = userEvent.setup();
    render(<SaveRestore path="C:\\archive" disabled={false} />);
    await screen.findByRole("radio");
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Archive changed");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });

  it("requires cloud-risk confirmation again for each preview", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\new");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\old", target: "C:\\new", files: ["slot.sav"], conflicts: [], steamCloudPath: false, token: "verified", recovery: sampleRecovery({ destination: "C:\\new" }) });
    const user = userEvent.setup();
    render(<SaveRestore path="C:\\archive" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(screen.queryByText(/destination matches this game's Steam userdata remote folder layout/)).not.toBeInTheDocument();
    await user.click(await screen.findByRole("checkbox"));
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(await screen.findByRole("checkbox")).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();
  });

  it("labels installation-folder candidates as unverified without calling them Steam cache", async () => {
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([{ path: "C:\\game\\Saves", source: "game_directory", confidence: "candidate" }]));
    const user = userEvent.setup();
    render(<SaveSelector game={game} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    await user.click(screen.getByText(`Save files: ${game.title}`));
    expect(await screen.findByText(/unverified candidates/)).toBeInTheDocument();
    expect(screen.queryByText(/Steam userdata remote cache/)).not.toBeInTheDocument();
  });

  it("shows missing verified locations, unverified candidates and absent saves while collapsed", async () => {
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    const { rerender } = render(<SaveSelector game={game} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    expect(await screen.findByText("No save locations found")).toBeInTheDocument();

    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path: "C:\\Ubisoft\\savegames\\user\\5059", source: "ubisoft_savegames", confidence: "candidate" },
    ]));
    rerender(<SaveSelector game={{ ...game, store: "ubisoft", storeAppId: "5059" }} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    expect(await screen.findByText("1 unverified candidate(s) found")).toBeInTheDocument();

    vi.mocked(ipc.listVerifiedSaveLocations).mockResolvedValue([{
      gameKey: "gog:116",
      path: "C:\\Missing\\Saves",
      verifiedAt: "2026-12-08T10:00:00Z",
      exists: false,
      isDirectory: true,
      fileCount: 0,
      sizeBytes: 0,
    }]);
    rerender(<SaveSelector game={{ ...game, store: "gog", storeAppId: "116" }} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    expect(await screen.findByText("1 verified location(s) missing on disk")).toBeInTheDocument();
    await userEvent.click(screen.getByText(/^Save files:/));
    expect(await screen.findByText("Missing on disk")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add: C:\\Missing\\Saves" })).toBeDisabled();
  });

  it("remembers and forgets verified non-Steam locations and renders non-Steam sources as unverified", async () => {
    const game = { ...mockIpc.getUnifiedLibrary()[0].installedGame!, store: "gog" as const, storeAppId: "77" };
    const candidatePath = "C:\\Users\\demo\\Saved Games\\Sample";
    const verifiedEntry: ipc.VerifiedSaveLocation = {
      gameKey: "gog:77",
      path: candidatePath,
      verifiedAt: "2026-12-08T10:00:00Z",
      exists: true,
      isDirectory: true,
      fileCount: 3,
      sizeBytes: 420,
    };
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path: candidatePath, source: "saved_games", confidence: "candidate" },
    ]));
    vi.mocked(ipc.listVerifiedSaveLocations)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([verifiedEntry])
      .mockResolvedValueOnce([]);
    vi.mocked(ipc.addVerifiedSaveLocation).mockResolvedValue(verifiedEntry);
    vi.mocked(ipc.removeVerifiedSaveLocation).mockResolvedValue(true);

    const user = userEvent.setup();
    render(<SaveSelector game={game} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    await user.click(screen.getByText(/^Save files:/));
    expect(await screen.findByText("Unverified candidate — Saved Games folder")).toBeInTheDocument();
    expect(screen.getByText("Unverified candidate")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: `Verify & remember: ${candidatePath}` }));
    expect(ipc.addVerifiedSaveLocation).toHaveBeenCalledWith("gog:77", candidatePath);
    expect(await screen.findByText("Verified")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: `Forget: ${candidatePath}` }));
    expect(ipc.removeVerifiedSaveLocation).toHaveBeenCalledWith("gog:77", candidatePath);
    expect(await screen.findByText("Unverified candidate")).toBeInTheDocument();
  });

  it("supports independent versioned save backups, version switching, conflict preview, cloud-risk confirmation and deletion", async () => {
    const unified = mockIpc.getUnifiedLibrary()[1];
    const candidatePath = "C:\\GOG\\Sample\\Saves";
    const verifiedEntry: ipc.VerifiedSaveLocation = {
      gameKey: "amazon:sample-b",
      path: candidatePath,
      verifiedAt: "2026-12-08T10:00:00Z",
      exists: true,
      isDirectory: true,
      fileCount: 2,
      sizeBytes: 128,
    };
    const v1: ipc.SaveBackupVersionSummary = {
      backupId: "b1",
      backupPath: "C:\\backups\\v1",
      gameKey: "amazon:sample-b",
      gameTitle: unified.title,
      store: "amazon",
      storeAppId: "sample-b",
      createdAt: "2026-12-08T10:00:00Z",
      label: "Before boss",
      saveSets: [{ source: candidatePath, isDirectory: true, fileCount: 2 }],
      totalFiles: 2,
      totalBytes: 128,
    };
    const v2: ipc.SaveBackupVersionSummary = {
      ...v1,
      backupId: "b2",
      backupPath: "C:\\backups\\v2",
      createdAt: "2026-12-08T11:00:00Z",
      label: "After boss",
      totalFiles: 3,
    };

    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path: candidatePath, source: "documents_game", confidence: "candidate" },
    ]));
    vi.mocked(ipc.listVerifiedSaveLocations)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([verifiedEntry])
      .mockResolvedValueOnce([verifiedEntry])
      .mockResolvedValueOnce([verifiedEntry]);
    vi.mocked(ipc.listSaveBackups)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([v2, v1])
      .mockResolvedValueOnce([v2]);
    vi.mocked(ipc.addVerifiedSaveLocation).mockResolvedValue(verifiedEntry);
    vi.mocked(ipc.createSaveBackup).mockResolvedValue(v2);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\restore_v1");
    vi.mocked(ipc.previewSaveBackupRestore).mockResolvedValue({
      source: candidatePath,
      target: "C:\\restore_v1",
      files: ["slot1.sav"],
      conflicts: ["slot1.sav"],
      steamCloudPath: false,
      token: "tok-v1",
      recovery: sampleRecovery({ destination: "C:\\restore_v1" }),
    });
    vi.mocked(ipc.restoreSaveBackup).mockResolvedValue({
      safetyDirectory: "C:\\restore_v1\\safety",
      restoredFiles: 1,
    });
    vi.mocked(ipc.deleteSaveBackup).mockResolvedValue(undefined);

    const user = userEvent.setup();
    render(<GameSaveBackups game={unified} />);

    // Lazy-loaded only after opening the collapsible panel.
    expect(ipc.discoverSaveCandidates).not.toHaveBeenCalled();
    await user.click(screen.getByText("Independent versioned save backups"));

    expect(await screen.findByText("Unverified candidate")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: `Verify & remember: ${candidatePath}` }));
    expect(await screen.findByText("Verified")).toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: `Include in backup: ${candidatePath}` }));
    await user.type(screen.getByPlaceholderText("e.g. Before final boss"), "After boss");
    const createBtn = screen.getByRole("button", { name: "Create versioned save backup" });
    expect(createBtn).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /I reviewed these verified paths/ }));
    await user.click(createBtn);
    expect(ipc.createSaveBackup).toHaveBeenCalledWith(unified.installedGame, [candidatePath], "After boss");

    expect(await screen.findByText("Before boss")).toBeInTheDocument();
    const versionRadios = screen.getAllByRole("radio");
    await user.click(versionRadios[1]);
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));

    expect(await screen.findByText("Existing files to replace: 1")).toBeInTheDocument();
    expect(screen.getByText(/Cloud synchronization status and cloud saves are not checked/)).toBeInTheDocument();
    const restoreBtn = screen.getByRole("button", { name: "Confirm save restore" });
    expect(restoreBtn).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    await user.click(restoreBtn);
    expect(ipc.restoreSaveBackup).toHaveBeenCalledWith("C:\\backups\\v1", 0, "C:\\restore_v1", "tok-v1");
    expect(await screen.findByRole("status")).toHaveTextContent("C:\\restore_v1\\safety");

    const deleteButtons = screen.getAllByRole("button", { name: "Delete version" });
    await user.click(deleteButtons[1]);
    await user.click(screen.getByRole("button", { name: "Confirm delete" }));
    expect(ipc.deleteSaveBackup).toHaveBeenCalledWith("C:\\backups\\v1", "b1");
  });

  it("renders Xbox, EA and Epic save discovery sources as unverified candidates", async () => {
    const baseGame = mockIpc.getUnifiedLibrary()[0].installedGame!;
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue(report([
      { path: "C:\\Users\\demo\\AppData\\Local\\Packages\\Studio.Game_123\\SystemAppData\\wgs", source: "xbox_wgs", confidence: "candidate" },
      { path: "C:\\Users\\demo\\Documents\\Electronic Arts\\The Sims 4", source: "documents_ea", confidence: "candidate" },
      { path: "C:\\Users\\demo\\AppData\\Local\\EpicGamesLauncher\\Saved\\Saves\\AlanWake2", source: "epic_launcher_saves", confidence: "candidate" },
    ]));
    const user = userEvent.setup();
    render(
      <SaveSelector
        game={{ ...baseGame, store: "xbox", storeAppId: "9TESTXBOX" }}
        selection={{ items: [], confirmed: false }}
        onChange={vi.fn()}
        disabled={false}
      />,
    );
    await user.click(screen.getByText(/^Save files:/));
    expect(await screen.findByText("Unverified candidate — Xbox / Gaming Services (wgs)")).toBeInTheDocument();
    expect(screen.getByText("Unverified candidate — Documents/Electronic Arts")).toBeInTheDocument();
    expect(screen.getByText("Unverified candidate — Epic Games Launcher saves")).toBeInTheDocument();
    expect(screen.getAllByText("Unverified candidate").length).toBeGreaterThanOrEqual(3);
  });

  it("renders local cloud conflict signals, evidence, honest remote disclosure, and supports choosing a separate folder", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\Steam\\userdata\\1\\620\\remote", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir)
      .mockResolvedValueOnce("C:\\Steam\\userdata\\1\\620\\remote")
      .mockResolvedValueOnce("D:\\SafeSeparateSaves");
    vi.mocked(ipc.previewSaveRestore)
      .mockResolvedValueOnce({
        source: "C:\\Steam\\userdata\\1\\620\\remote",
        target: "C:\\Steam\\userdata\\1\\620\\remote",
        files: ["slot1.sav"],
        conflicts: ["slot1.sav"],
        steamCloudPath: true,
        token: "tok-cloud",
        recovery: sampleRecovery({ destination: "C:\\Steam\\userdata\\1\\620\\remote" }),
        cloudReport: {
          riskLevel: "high",
          remoteServerChecked: false,
          cloudClientRunning: "Steam Client",
          signals: [
            {
              kind: "steam_remote_cache",
              severity: "high",
              storeOrProvider: "Steam Cloud",
              summaryKey: "saveCloudConflict.signal.steam_remote_cache",
              evidence: [{ label: "remotecache.vdf (1 tracked)", path: "C:\\Steam\\userdata\\1\\620\\remotecache.vdf", detail: "Account 1, app 620" }],
              affectedFiles: ["slot1.sav"],
            },
            {
              kind: "steam_pending_sync",
              severity: "high",
              storeOrProvider: "Steam Cloud",
              summaryKey: "saveCloudConflict.signal.steam_pending_sync",
              evidence: [{ label: "remotecache.vdf syncstate=2", path: "C:\\Steam\\userdata\\1\\620\\remotecache.vdf", detail: "slot1.sav" }],
              affectedFiles: ["slot1.sav"],
            },
          ],
        },
      })
      .mockResolvedValueOnce({
        source: "C:\\Steam\\userdata\\1\\620\\remote",
        target: "D:\\SafeSeparateSaves",
        files: ["slot1.sav"],
        conflicts: [],
        steamCloudPath: false,
        token: "tok-separate",
        recovery: sampleRecovery({ destination: "D:\\SafeSeparateSaves" }),
        cloudReport: {
          riskLevel: "unknown",
          remoteServerChecked: false,
          cloudClientRunning: null,
          signals: [],
        },
      });

    const user = userEvent.setup();
    render(<SaveRestore path={"A:\\arch"} disabled={false} />);
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));

    expect(await screen.findByTestId("cloud-conflict-report")).toBeInTheDocument();
    expect(screen.getByText("High local conflict risk")).toBeInTheDocument();
    expect(screen.getByText(/Remote cloud servers are not checked/)).toBeInTheDocument();
    expect(screen.getByText(/Active sync client detected: Steam Client/)).toBeInTheDocument();
    expect(screen.getByText("Files are tracked in Steam's local remotecache.vdf.")).toBeInTheDocument();
    expect(screen.getByText("Steam remotecache.vdf reports unsynced or pending syncstate.")).toBeInTheDocument();
    expect(screen.getByText(/remotecache\.vdf \(1 tracked\)/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Restore to a separate folder instead" }));
    expect(ipc.previewSaveRestore).toHaveBeenLastCalledWith("A:\\arch", 0, "D:\\SafeSeparateSaves");
    expect(await screen.findByText("No local sync signal detected")).toBeInTheDocument();
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
  });

  it("blocks save restore confirmation on unsupported hard-link filesystems or insufficient space while keeping separate target enabled", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("F:\\FAT32Saves");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({
      source: "C:\\old",
      target: "F:\\FAT32Saves",
      files: ["slot.sav"],
      conflicts: ["slot.sav"],
      steamCloudPath: false,
      token: "tok-fat32",
      recovery: sampleRecovery({
        destination: "F:\\FAT32Saves",
        filesystemType: "FAT32",
        supportsHardLinks: false,
        supportsRollback: false,
        supportsResume: false,
        hasSufficientSpace: false,
        availableBytes: 128,
        requiredBytes: 4096,
        recommendedStrategy: "direct_replace_no_rollback",
        unsupportedReason: "Target filesystem (FAT32) does not support hard links.",
      }),
    });

    const user = userEvent.setup();
    render(<SaveRestore path="A:\\arch" disabled={false} />);
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));

    expect(await screen.findByText(/Insufficient space at destination/i)).toBeInTheDocument();
    expect(screen.getByText(/FAT32.*does not support hard links/i)).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Restore to a separate folder instead" })).toBeEnabled();
  });
});
