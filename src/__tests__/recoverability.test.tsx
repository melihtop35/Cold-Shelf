import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GameDetailModal } from "../components/GameDetailModal";
import { GameRecoverabilityOverview } from "../components/GameRecoverabilityOverview";
import { RecoverabilityOverview } from "../components/RecoverabilityOverview";
import { ArchiveFoldersSettings } from "../components/settings/ArchiveFoldersSettings";
import { mockIpc } from "../test/ipcMocks";
import {
  analyzeArchiveMetadataCompleteness,
  analyzeGameMetadataCompleteness,
  clearSessionVerification,
  getSessionVerification,
  recordSessionVerification,
  resetSessionVerifications,
} from "../utils/recoverability";
import {
  discoverSiblingVolumes,
  findArchiveCopies,
  getOfflinePlayAttestation,
  inspectColdShelfMedia,
  lastArchiveVerification,
  listSaveBackups,
  listSaveSets,
  listVerifiedSaveLocations,
  setOfflinePlayAttestation,
  type ArchiveCopySearchResult,
  type ArchiveManifest,
  type SaveSetSummary,
  type UnifiedGameEntry,
} from "../types/ipc";

vi.mock("../types/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../types/ipc")>();
  return {
    ...actual,
    discoverSiblingVolumes: vi.fn(),
    findArchiveCopies: vi.fn(),
    listSaveSets: vi.fn(),
    lastArchiveVerification: vi.fn(),
    getOfflinePlayAttestation: vi.fn(),
    setOfflinePlayAttestation: vi.fn(),
    inspectColdShelfMedia: vi.fn(),
    listSaveBackups: vi.fn(),
    listVerifiedSaveLocations: vi.fn(),
  };
});

function makeManifest(overrides: Partial<ArchiveManifest> = {}): ArchiveManifest {
  return {
    spec_version: "1.0",
    archive_id: "archive-1",
    created_at: "2026-12-08T10:00:00Z",
    created_by: "coldshelf-core/0.61.0",
    game: {
      title: "Sample Game",
      store: "steam",
      store_app_id: "620",
      build_version: "100",
      executable_rel_path: "game.exe",
      original_install_dir: "Sample Game",
      platform: "windows",
    },
    archive: {
      original_size_bytes: 1000,
      compressed_size_bytes: 500,
      file_count: 10,
      compression_algo: "zstd",
      compression_level: 6,
      checksum_algo: "blake3",
      stream_blake3: "a".repeat(64),
      read_only: false,
    },
    volume: {
      index: 1,
      total: 1,
      media_preset: "single_drive",
      chunks: [],
    },
    store_manifest: {
      format: "steam_acf",
      snapshot_files: ["appmanifest_620.acf"],
      metadata: {},
    },
    ...overrides,
  };
}

function makeUnifiedGame(overrides: Partial<UnifiedGameEntry> = {}): UnifiedGameEntry {
  return {
    title: "Sample Game",
    store: "steam",
    storeAppId: "620",
    buildVersion: "100",
    installPath: "C:\\Games\\Sample",
    installDirName: "Sample",
    executableRelPath: "game.exe",
    sizeBytes: 1000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: null,
    metadata: {
      gameKey: "steam:620",
      title: "Sample Game",
      description: null,
      developer: null,
      publisher: null,
      releaseYear: null,
      genres: [],
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "steam",
      matchConfidence: 0.99,
      userLocked: true,
      schemaVersion: 3,
      updatedAt: "2026-12-08T10:00:00Z",
    },
    ...overrides,
  };
}

describe("archive recoverability", () => {
  beforeEach(async () => {
    vi.resetAllMocks();
    resetSessionVerifications();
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
      copies: [
        {
          path: "copy",
          lastVerifiedAt: null,
          verificationStatus: "never_verified",
          location: {
            storageKind: "local_fixed_folder",
            volumeMount: "C:\\",
            volumeLabel: "Local",
            syncProvider: null,
            isNetworkPath: false,
            remoteVerified: false,
          },
        },
      ],
      errors: [{ folder: "offline", message: "unavailable" }],
      summary: {
        totalCopies: 1,
        distinctMountedVolumes: 1,
        removableDeviceCopies: 0,
        localSyncFolderCopies: 0,
        sameVolumeCopies: 0,
        staleOrUnverifiedCopies: 1,
        remoteCopyVerified: false,
      },
    });

    const inspect = vi.fn();
    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} onInspectCopy={inspect} />);
    fireEvent.click(screen.getByRole("button", { name: "Find archive locations" }));
    fireEvent.click(await screen.findByRole("button", { name: "copy" }));
    expect(inspect).toHaveBeenCalledWith("copy");
    expect(screen.getByRole("alert")).toHaveTextContent("Could not scan offline: unavailable");
    expect(findArchiveCopies).toHaveBeenCalledWith("one");
  });

  it("warns when copies share one volume or sit in a local sync folder and renders folder boundary note", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(findArchiveCopies).mockResolvedValue({
      copies: [
        {
          path: "D:\\Nextcloud\\ColdShelf\\game",
          lastVerifiedAt: "2025-01-01T00:00:00Z",
          verificationStatus: "stale_historical",
          location: {
            storageKind: "local_sync_folder",
            volumeMount: "D:\\",
            volumeLabel: "Data",
            syncProvider: "Nextcloud / ownCloud",
            isNetworkPath: false,
            remoteVerified: false,
          },
        },
        {
          path: "D:\\Archives\\game",
          lastVerifiedAt: "2026-12-10T00:00:00Z",
          verificationStatus: "verified_historical",
          location: {
            storageKind: "local_fixed_folder",
            volumeMount: "D:\\",
            volumeLabel: "Data",
            syncProvider: null,
            isNetworkPath: false,
            remoteVerified: false,
          },
        },
        {
          path: "E:\\ColdShelf\\game",
          lastVerifiedAt: "2026-12-10T00:00:00Z",
          verificationStatus: "verified_historical",
          location: {
            storageKind: "removable_device",
            volumeMount: "E:\\",
            volumeLabel: "Shelf USB",
            syncProvider: null,
            isNetworkPath: false,
            remoteVerified: false,
          },
        },
      ],
      errors: [],
      summary: {
        totalCopies: 3,
        distinctMountedVolumes: 2,
        removableDeviceCopies: 1,
        localSyncFolderCopies: 1,
        sameVolumeCopies: 2,
        staleOrUnverifiedCopies: 1,
        remoteCopyVerified: false,
      },
    });

    render(<RecoverabilityOverview path="archive" archiveId="one" store="steam" verified={false} onInspectCopy={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Find archive locations" }));
    expect(await screen.findByText(/Found 3 copy location\(s\) across 2 mounted volume\(s\)/)).toBeInTheDocument();
    expect(screen.getByText(/2 copy location\(s\) share the same mounted volume/)).toBeInTheDocument();
    expect(screen.getByText(/At least one copy sits inside a local sync folder/)).toBeInTheDocument();
    expect(screen.getByText("E:\\ (Shelf USB)")).toBeInTheDocument();

    cleanup();
    render(<ArchiveFoldersSettings settings={mockIpc.getSettings()} onSettingsSaved={vi.fn()} />);
    expect(
      await screen.findByText(/direct NAS\/SMB\/NFS shares are not supported as archive write targets/),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Add folder" })).toBeEnabled());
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
    resolveSearch({
      copies: [
        {
          path: "old-copy",
          lastVerifiedAt: null,
          verificationStatus: "never_verified",
          location: {
            storageKind: "local_fixed_folder",
            volumeMount: "C:\\",
            volumeLabel: null,
            syncProvider: null,
            isNetworkPath: false,
            remoteVerified: false,
          },
        },
      ],
      errors: [],
      summary: {
        totalCopies: 1,
        distinctMountedVolumes: 1,
        removableDeviceCopies: 0,
        localSyncFolderCopies: 0,
        sameVolumeCopies: 0,
        staleOrUnverifiedCopies: 1,
        remoteCopyVerified: false,
      },
    });
    await waitFor(() => expect(screen.queryByText("old-copy")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Find archive locations" })).toBeEnabled();
  });

  it("identifies incomplete archive and game metadata fields", () => {
    expect(
      analyzeArchiveMetadataCompleteness({
        archive_id: "partial-1",
        game: {
          title: "",
          store: "steam",
          store_app_id: "",
          build_version: "unknown",
          original_install_dir: "",
          platform: "windows",
        },
        archive: {
          original_size_bytes: 100,
          compressed_size_bytes: 50,
          file_count: 1,
          compression_algo: "zstd",
          compression_level: 1,
          checksum_algo: "blake3",
          stream_blake3: "",
          read_only: false,
        },
        store_manifest: {
          format: "steam_acf",
          snapshot_files: [],
          metadata: {},
        },
      }),
    ).toEqual([
      "missingTitle",
      "missingStoreAppId",
      "missingBuildVersion",
      "missingInstallDir",
      "missingStoreSnapshot",
      "missingStreamChecksum",
    ]);

    expect(
      analyzeArchiveMetadataCompleteness(
        makeManifest({
          game: {
            title: "Manual Tool",
            store: "manual",
            store_app_id: "manual-1",
            build_version: "1.0",
            executable_rel_path: undefined,
            original_install_dir: "Manual Tool",
            platform: "windows",
          },
          store_manifest: { format: "manual_none", snapshot_files: [], metadata: {} },
        }),
      ),
    ).toEqual(["missingManualExecutable"]);

    expect(
      analyzeGameMetadataCompleteness(
        makeUnifiedGame({
          store: "manual",
          storeAppId: "",
          buildVersion: "",
          executableRelPath: null,
          metadata: {
            gameKey: "manual:1",
            title: "Sample",
            description: null,
            developer: null,
            publisher: null,
            releaseYear: null,
            genres: [],
            coverPath: null,
            heroPath: null,
            logoPath: null,
            iconPath: null,
            galleryAssets: [],
            source: "search",
            matchConfidence: 0.72,
            userLocked: false,
            schemaVersion: 3,
            updatedAt: "2026-12-08T10:00:00Z",
          },
        }),
      ),
    ).toEqual(["missingBuildVersion", "missingManualExecutable", "unconfirmedMetadataMatch"]);

    expect(
      analyzeGameMetadataCompleteness(
        makeUnifiedGame({ store: "epic", storeAppId: "", buildVersion: "unknown", metadata: null }),
      ),
    ).toEqual(["missingStoreAppId", "missingBuildVersion", "missingRichMetadata"]);
  });

  it("renders 5 distinct archive recoverability sections, incomplete metadata notes, and offline badge state", async () => {
    vi.mocked(listSaveSets).mockResolvedValue([
      { source: "C:\\Saves\\Profile1", isDirectory: true, fileCount: 3 },
    ]);
    vi.mocked(setOfflinePlayAttestation)
      .mockResolvedValueOnce("2026-12-08T12:00:00Z")
      .mockResolvedValueOnce(null);

    const incompleteManifest = makeManifest({
      game: {
        title: "Incomplete Steam Game",
        store: "steam",
        store_app_id: "620",
        build_version: "unknown",
        executable_rel_path: undefined,
        original_install_dir: "",
        platform: "windows",
      },
      volume: { index: 1, total: 3, media_preset: "dvd5", chunks: [] },
      store_manifest: { format: "steam_acf", snapshot_files: [], metadata: {} },
    });

    const { container } = render(
      <RecoverabilityOverview
        path="E:\\ColdShelf\\incomplete"
        archiveId="archive-1"
        store="steam"
        verified={false}
        manifest={incompleteManifest}
      />,
    );

    const sections = container.querySelectorAll("[data-recoverability-section]");
    expect(Array.from(sections).map((el) => el.getAttribute("data-recoverability-section"))).toEqual([
      "integrity",
      "saves",
      "dependencies",
      "restore-steps",
      "offline-play",
    ]);

    expect(await screen.findByText(/Total saved files in listed sets: 3/)).toBeInTheDocument();
    expect(screen.getByText(/C:\\Saves\\Profile1 \(3 file\(s\)\)/)).toBeInTheDocument();

    const note = screen.getByRole("note");
    expect(note).toHaveTextContent("Incomplete or unconfirmed metadata detected:");
    expect(note).toHaveTextContent(/Build\/version metadata is missing or unknown/);
    expect(note).toHaveTextContent(/Original install directory name is missing/);
    expect(note).toHaveTextContent(/Store manifest snapshot files are absent/);
    expect(screen.getByText(/This archive spans 3 volumes/)).toBeInTheDocument();
    expect(screen.getByText(/Because store snapshot files are missing/)).toBeInTheDocument();

    const offlineSection = container.querySelector('[data-recoverability-section="offline-play"]') as HTMLElement;
    expect(within(offlineSection).getByText("Not verified")).toBeInTheDocument();

    fireEvent.click(within(offlineSection).getByRole("checkbox"));
    fireEvent.click(within(offlineSection).getByRole("button", { name: "Record my offline test" }));
    expect(await within(offlineSection).findByText("User-reported (unverified)")).toBeInTheDocument();

    fireEvent.click(within(offlineSection).getByRole("button", { name: "Remove my report" }));
    expect(await within(offlineSection).findByText("Not verified")).toBeInTheDocument();
  });

  it("stays collapsed without firing IPC calls until expanded, and distinguishes copies and archives", async () => {
    vi.mocked(listSaveBackups).mockResolvedValue([
      {
        backupId: "bkp-1",
        backupPath: "C:\\Backups\\bkp-1",
        gameKey: "steam:620",
        gameTitle: "Portal 2",
        store: "steam",
        storeAppId: "620",
        createdAt: "2026-12-08T09:00:00Z",
        label: "Pre-mod",
        saveSets: [{ source: "C:\\Saves\\Portal2", isDirectory: true, fileCount: 2 }],
        totalFiles: 2,
        totalBytes: 2048,
      },
    ]);
    vi.mocked(listVerifiedSaveLocations).mockResolvedValue([
      {
        gameKey: "steam:620",
        path: "C:\\Saves\\Portal2",
        verifiedAt: "2026-12-08T08:00:00Z",
        exists: true,
        isDirectory: true,
        fileCount: 2,
        sizeBytes: 2048,
      },
    ]);

    const steamCopy = makeUnifiedGame({
      title: "Portal 2",
      store: "steam",
      storeAppId: "620",
      shelfArchives: [],
    });

    const gogCopy = makeUnifiedGame({
      title: "Portal 2",
      store: "gog",
      storeAppId: "1455200",
      buildVersion: "unknown",
      status: { installed: false, archivedOnShelf: true, ownedCloudOnly: false },
      metadata: null,
      shelfArchives: [
        {
          archiveId: "arch-good",
          store: "gog",
          storeAppId: "1455200",
          title: "Portal 2",
          buildVersion: "1.0",
          mediaLabel: "USB_32GB",
          shelfId: "S-1",
          volumeCount: 2,
          originalSizeBytes: 1000,
          compressedSizeBytes: 500,
          archivePath: "F:\\ColdShelf\\portal2-good",
          archivedAt: "2026-12-01T10:00:00Z",
        },
        {
          archiveId: "arch-offline",
          store: "gog",
          storeAppId: "1455200",
          title: "Portal 2",
          buildVersion: "1.0",
          mediaLabel: "BD_25",
          shelfId: "S-2",
          volumeCount: 1,
          originalSizeBytes: 1000,
          compressedSizeBytes: 500,
          archivePath: "Z:\\ColdShelf\\portal2-missing",
          archivedAt: "2026-11-20T10:00:00Z",
        },
        {
          archiveId: "arch-mismatch",
          store: "gog",
          storeAppId: "1455200",
          title: "Portal 2",
          buildVersion: "1.0",
          mediaLabel: "USB_64GB",
          shelfId: "S-3",
          volumeCount: 1,
          originalSizeBytes: 1000,
          compressedSizeBytes: 500,
          archivePath: "G:\\ColdShelf\\portal2-swapped",
          archivedAt: "2026-11-10T10:00:00Z",
        },
      ],
    });

    vi.mocked(inspectColdShelfMedia).mockImplementation(async (path: string) => {
      if (path === "F:\\ColdShelf\\portal2-good") {
        return makeManifest({
          archive_id: "arch-good",
          game: {
            title: "Portal 2",
            store: "gog",
            store_app_id: "1455200",
            build_version: "1.0",
            executable_rel_path: undefined,
            original_install_dir: "Portal 2",
            platform: "windows",
          },
          volume: { index: 1, total: 2, media_preset: "dvd5", chunks: [] },
        });
      }
      if (path === "Z:\\ColdShelf\\portal2-missing") {
        throw new Error("Drive disconnected");
      }
      return makeManifest({ archive_id: "different-archive-id" });
    });
    vi.mocked(lastArchiveVerification).mockResolvedValue("2026-12-08T10:00:00Z");
    vi.mocked(listSaveSets).mockResolvedValue([
      { source: "C:\\Saves\\GOG", isDirectory: true, fileCount: 4 },
    ]);
    vi.mocked(getOfflinePlayAttestation).mockResolvedValue("2026-12-08T11:00:00Z");

    const onInspectArchivePath = vi.fn();
    const { rerender } = render(
      <GameRecoverabilityOverview
        game={steamCopy}
        copiesCount={2}
        otherCopiesHaveArchives
        onInspectArchivePath={onInspectArchivePath}
      />,
    );

    expect(inspectColdShelfMedia).not.toHaveBeenCalled();
    expect(listSaveBackups).not.toHaveBeenCalled();
    expect(listVerifiedSaveLocations).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Show recoverability details" }));

    expect(await screen.findByText("No cataloged ColdShelf archive exists for this copy yet.")).toBeInTheDocument();
    expect(screen.getByText(/another store copy of this game has one/)).toBeInTheDocument();
    expect(screen.getByText("Standalone versioned save backups for this copy: 1.")).toBeInTheDocument();
    expect(screen.getByText("User-verified save locations for this copy: 1.")).toBeInTheDocument();

    vi.mocked(listSaveBackups).mockResolvedValue([]);
    vi.mocked(listVerifiedSaveLocations).mockResolvedValue([]);
    rerender(
      <GameRecoverabilityOverview
        game={gogCopy}
        copiesCount={2}
        otherCopiesHaveArchives={false}
        onInspectArchivePath={onInspectArchivePath}
      />,
    );

    expect(await screen.findByText(/Total saved files in listed sets: 4/)).toBeInTheDocument();
    expect(await screen.findByText(/This historical result does not guarantee current integrity/)).toBeInTheDocument();
    expect(await screen.findByText(/You reported a successful offline-play test/)).toBeInTheDocument();
    expect(screen.getByText(/This archive spans 2 volumes/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Open in Storage & Media to verify" }));
    expect(onInspectArchivePath).toHaveBeenCalledWith("F:\\ColdShelf\\portal2-good");

    const archiveSelect = screen.getByRole("combobox", { name: "Archive location to inspect" });
    fireEvent.change(archiveSelect, { target: { value: "arch-offline" } });
    expect(
      await screen.findByText(/Archive unavailable at Z:\\ColdShelf\\portal2-missing.*Drive disconnected/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Archive save sets could not be read/)).toBeInTheDocument();

    fireEvent.change(archiveSelect, { target: { value: "arch-mismatch" } });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Archive identity mismatch: expected arch-mismatch, found different-archive-id.",
    );
    expect(screen.queryByText(/Total saved files in listed sets: 4/)).not.toBeInTheDocument();
    expect(screen.queryByText(/You reported a successful offline-play test/)).not.toBeInTheDocument();
  });

  it("ignores stale copy responses and shows GameRecoverabilityOverview inside GameDetailModal", async () => {
    let resolveSlowBackups!: (value: never[]) => void;
    vi.mocked(listSaveBackups)
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSlowBackups = resolve as (value: never[]) => void; }))
      .mockResolvedValueOnce([]);
    vi.mocked(listVerifiedSaveLocations).mockResolvedValue([]);

    const steamCopy = makeUnifiedGame({
      title: "Multi Store Game",
      store: "steam",
      storeAppId: "100",
      archivalBlockedReason: null,
      gamePassCatalog: false,
    });
    const xboxCopy = makeUnifiedGame({
      title: "Multi Store Game",
      store: "xbox",
      storeAppId: "9XYZ",
      archivalBlockedReason: "protected_xbox_package",
      gamePassCatalog: true,
      status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    });

    const { rerender } = render(
      <GameDetailModal
        group={{
          groupId: "multi-store",
          primary: steamCopy,
          copies: [steamCopy, xboxCopy],
          storeBadges: [],
          hasInstalledCopy: true,
          hasArchivedCopy: false,
        }}
        onClose={vi.fn()}
        onArchiveGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onFixMatch={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Show recoverability details" }));
    fireEvent.click(screen.getByRole("tab", { name: /Xbox/i }));

    expect(await screen.findByText(/protected WindowsApps or encrypted container/)).toBeInTheDocument();
    expect(screen.getByText(/Game Pass catalog metadata/)).toBeInTheDocument();

    resolveSlowBackups([]);
    await waitFor(() => {
      expect(screen.getByText("No standalone versioned save backups recorded for this copy.")).toBeInTheDocument();
    });

    const psGame = makeUnifiedGame({
      title: "Console Catalog Game",
      store: "playstation",
      storeAppId: "PPSA001",
      status: { installed: false, archivedOnShelf: false, ownedCloudOnly: true },
    });
    rerender(
      <GameRecoverabilityOverview game={psGame} defaultExpanded />,
    );
    expect(await screen.findByText(/PlayStation entries are console catalog records only/)).toBeInTheDocument();
    expect(screen.getByText(/ColdShelf archival and restoration are not supported for this entry/)).toBeInTheDocument();
  });

  it("retains Verified this session state across components in the same session and clears on invalidation", async () => {
    recordSessionVerification("F:\\ColdShelf\\20xx", {
      archiveId: "arch-20xx",
      gameTitle: "20XX",
      volumeCount: 1,
      verifiedChunks: 1,
      verifiedFiles: 120,
      streamBlake3Valid: true,
    });
    expect(getSessionVerification("F:\\ColdShelf\\20xx\\", "arch-20xx")?.report.verifiedFiles).toBe(120);

    const game = makeUnifiedGame({
      title: "20XX",
      store: "epic",
      storeAppId: "94476",
      shelfArchives: [
        {
          archiveId: "arch-20xx",
          store: "epic",
          storeAppId: "94476",
          title: "20XX",
          buildVersion: "1.42",
          mediaLabel: "USB_32GB",
          shelfId: null,
          volumeCount: 1,
          originalSizeBytes: 1_550_000_000,
          compressedSizeBytes: 679_000_000,
          archivePath: "F:\\ColdShelf\\20xx",
          archivedAt: "2026-12-11T10:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });
    vi.mocked(inspectColdShelfMedia).mockResolvedValue(
      makeManifest({
        archive_id: "arch-20xx",
        game: {
          title: "20XX",
          store: "epic",
          store_app_id: "94476",
          build_version: "1.42",
          original_install_dir: "20XX",
          platform: "windows",
        },
      }),
    );
    vi.mocked(lastArchiveVerification).mockResolvedValue("2026-12-11T15:27:42Z");
    vi.mocked(listSaveSets).mockResolvedValue([]);
    vi.mocked(listSaveBackups).mockResolvedValue([]);
    vi.mocked(listVerifiedSaveLocations).mockResolvedValue([]);

    render(<GameRecoverabilityOverview game={game} />);

    // Collapsed badge immediately reflects current-session verification
    expect(screen.getByText("Verified this session")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Show recoverability details" }));
    const integritySection = document.querySelector('[data-recoverability-section="integrity"]') as HTMLElement;
    await waitFor(() => {
      expect(within(integritySection).getByText("Verified this session")).toBeInTheDocument();
      expect(
        within(integritySection).getByText(/game payload was verified during this session/i),
      ).toBeInTheDocument();
    });

    clearSessionVerification("F:\\ColdShelf\\20xx", "arch-20xx");
    expect(getSessionVerification("F:\\ColdShelf\\20xx", "arch-20xx")).toBeNull();
  });
});
