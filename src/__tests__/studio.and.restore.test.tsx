import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const eventHandlers = new Map<string, (event: { payload: unknown }) => void>();
const mockInvoke = vi.fn();
const mockListen = vi.fn(
  async (eventName: string, cb: (event: { payload: unknown }) => void) => {
    eventHandlers.set(eventName, cb);
    return () => {
      if (eventHandlers.get(eventName) === cb) {
        eventHandlers.delete(eventName);
      }
    };
  },
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => cmd === "list_restore_operations_cmd" ? Promise.resolve([])
    : cmd === "get_offline_play_attestation_cmd" ? Promise.resolve(null) : mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (eventName: string, cb: (event: { payload: unknown }) => void) =>
    mockListen(eventName, cb),
}));

import { App } from "../App";
import { MediaView } from "../components/MediaView";
import { RestoreWizard } from "../components/RestoreWizard";
import { ShelfView } from "../components/ShelfView";
import { TopConsoleBar } from "../components/TopConsoleBar";
import { PrintStudioView } from "../components/print-studio/PrintStudioView";
import { SavedDesignsGallery } from "../components/print-studio/SavedDesignsGallery";
import { MediaGalleryControls } from "../components/print-studio/inspector/ArtworkFramingControls";
import { buildAutoDesign, pickBestBackTextureCandidate } from "../components/print-studio/templates";
import { resetSessionVerifications } from "../utils/recoverability";
import type { BoxArtDesign, BoxArtTemplate, SavedPrintDesign, StorageDeviceDto, UnifiedGameEntry } from "../types/ipc";

const SAMPLE_GAMES: UnifiedGameEntry[] = [
  {
    title: "Half-Life 2",
    store: "steam",
    storeAppId: "220",
    buildVersion: "8942100",
    installPath: "C:\\Steam\\steamapps\\common\\Half-Life 2",
    installDirName: "Half-Life 2",
    executableRelPath: "hl2.exe",
    sizeBytes: 7_500_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Half-Life 2",
      store: "steam",
      storeAppId: "220",
      buildVersion: "8942100",
      installPath: "C:\\Steam\\steamapps\\common\\Half-Life 2",
      installDirName: "Half-Life 2",
      executableRelPath: "hl2.exe",
      sizeBytes: 7_500_000_000,
      platform: "windows",
    },
    metadata: {
      gameKey: "steam:220",
      title: "Half-Life 2",
      description: "Sci-fi FPS landmark.",
      developer: "Valve",
      publisher: "Valve",
      franchise: "Half-Life",
      canonicalId: null,
      releaseYear: "2004",
      genres: ["Action", "FPS"],
      coverPath: null,
      coverAspect: "portrait",
      coverWidth: 600,
      coverHeight: 900,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [
        {
          id: "sgdb-cover-1",
          kind: "cover",
          provider: "steamgriddb",
          label: "Collector Vertical Poster",
          url: "https://cdn.example/hl2-alt-cover.jpg",
          localPath: null,
          width: 600,
          height: 900,
        },
        {
          id: "steam-shot-1",
          kind: "screenshot",
          provider: "steam",
          label: "City 17 Vista",
          url: "https://cdn.example/hl2-shot1.jpg",
          localPath: null,
          width: 1920,
          height: 1080,
        },
      ],
      source: "steam_store",
      matchConfidence: 0.99,
      userLocked: false,
      schemaVersion: 2,
      updatedAt: "2026-11-27T00:00:00Z",
    },
  },
];

describe("Dynamic Store Restore & Interactive 3D Box Studio", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
    resetSessionVerifications();
  });

  afterEach(() => {
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    cleanup();
  });

  it("filters by slot, ranks artwork by template fit and harvests the selected category", async () => {
    const refresh = vi.fn();
    const design = buildAutoDesign(SAMPLE_GAMES[0], "#001", "dvd_case");
    const assets = [
      { id: "wide", kind: "cover" as const, label: "Wide cover", provider: "test", url: "https://example.test/wide.jpg", width: 1920, height: 1080 },
      { id: "shot", kind: "screenshot" as const, label: "Screenshot", provider: "test", url: "https://example.test/shot.jpg", width: 1920, height: 1080 },
      { id: "portrait", kind: "cover" as const, label: "Portrait cover", provider: "test", url: "https://example.test/portrait.jpg", width: 600, height: 900 },
      { id: "unknown", kind: "cover" as const, label: "Measured cover", provider: "test", url: "https://example.test/unknown.jpg" },
    ];
    const props = {
      design,
      activeSlot: "cover" as const,
      galleryAssets: assets,
      galleryLoading: false,
      onRefreshGallery: refresh,
      onPickGalleryAsset: vi.fn(),
      onApplyToDigitalShelf: vi.fn(),
    };
    const { rerender } = render(<MediaGalleryControls {...props} />);
    expect(screen.queryByText("Screenshot")).toBeNull();
    expect(screen.getAllByRole("img").map((image) => image.getAttribute("alt"))).toEqual(["Portrait cover", "Wide cover", "Measured cover"]);
    const measured = screen.getByAltText("Measured cover");
    Object.defineProperty(measured, "naturalWidth", { value: 135 });
    Object.defineProperty(measured, "naturalHeight", { value: 183 });
    fireEvent.load(measured);
    expect(screen.getAllByRole("img")[0].getAttribute("alt")).toBe("Measured cover");
    fireEvent.click(screen.getByRole("button", { name: "Harvest All Artwork" }));
    expect(refresh).toHaveBeenLastCalledWith("cover");
    fireEvent.click(screen.getByRole("button", { name: "Screenshots" }));
    expect(screen.queryByText("Portrait cover")).toBeNull();
    expect(screen.getByText("Screenshot")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Harvest All Artwork" }));
    expect(refresh).toHaveBeenLastCalledWith("screenshot");
    fireEvent.click(screen.getByRole("button", { name: "All" }));
    expect(screen.getAllByRole("img")[0].getAttribute("alt")).toBe("Measured cover");
    fireEvent.click(screen.getByRole("button", { name: "Logos" }));
    expect(refresh).toHaveBeenLastCalledWith("logo");
    expect(screen.getByText(/No artwork found in this category/)).toBeTruthy();
    rerender(<MediaGalleryControls {...props} activeSlot="screenshot_0" />);
    expect(screen.getByText("Screenshot")).toBeTruthy();
    expect(screen.queryByText("Portrait cover")).toBeNull();
  });

  it("previews the local gallery asset rather than the active slot image", async () => {
    mockInvoke.mockImplementation(async (cmd: string) =>
      cmd === "read_local_image_data_url_cmd" ? "data:image/png;base64,local" : null,
    );
    render(<MediaGalleryControls
      design={buildAutoDesign(SAMPLE_GAMES[0], "#001")}
      activeSlot="cover"
      galleryAssets={[{ id: "local", kind: "cover", provider: "test", label: "Local cover", localPath: "C:\\art\\cover.png" }]}
      galleryLoading={false}
      onRefreshGallery={vi.fn()}
      onPickGalleryAsset={vi.fn()}
      onApplyToDigitalShelf={vi.fn()}
    />);
    expect((await screen.findByAltText("Local cover")).getAttribute("src")).toBe("data:image/png;base64,local");
  });

  it("searches a newly selected empty category after an ongoing harvest finishes", () => {
    const refresh = vi.fn();
    const props = {
      design: buildAutoDesign(SAMPLE_GAMES[0], "#001"),
      activeSlot: "cover" as const,
      galleryAssets: SAMPLE_GAMES[0].metadata?.galleryAssets ?? [],
      galleryLoading: true,
      onRefreshGallery: refresh,
      onPickGalleryAsset: vi.fn(),
      onApplyToDigitalShelf: vi.fn(),
    };
    const { rerender } = render(<MediaGalleryControls {...props} />);
    fireEvent.click(screen.getByRole("button", { name: "Logos" }));
    expect(refresh).not.toHaveBeenCalled();
    rerender(<MediaGalleryControls {...props} galleryLoading={false} />);
    expect(refresh).toHaveBeenCalledOnce();
    expect(refresh).toHaveBeenCalledWith("logo");
  });

  it("RestoreWizard dynamically resolves store libraries and lets the user switch between candidates", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "inspect_coldshelf_media":
          return {
            format: "ColdShelf-v1",
            created_at: "2026-11-26T12:00:00Z",
            game: {
              store: "steam",
              store_app_id: "620",
              title: "Portal 2",
              build_version: "14289103",
              platform: "windows",
              original_install_dir: "Portal 2",
              executable_rel_path: "portal2.exe",
              custom_launch_args: [],
            },
            archive: {
              archive_id: "arch-p2",
              codec: "zstd",
              compression_level: 10,
              original_size_bytes: 12_000_000_000,
              compressed_size_bytes: 6_500_000_000,
              solid_block_size: 67108864,
              chunk_size: 16777216,
              chunks: [],
              files: [],
            },
            redundancy: {
              scheme: "rs-shard",
              data_shards: 10,
              parity_shards: 2,
              parity_files: [],
            },
            volume: {
              index: 1,
              total: 1,
              label: "USB_32GB",
              max_volume_bytes: 32000000000,
            },
          };
        case "list_archive_extras":
        case "list_archive_extras_cmd":
          return [];
        case "preview_game_restore_cmd":
          return {
            fileCount: 2,
            conflictCount: 1,
            conflicts: ["game.dat"],
            recovery: {
              destination: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
              destinationExists: true,
              filesystemType: "NTFS",
              sameFilesystemStaging: true,
              supportsRollback: true,
              supportsResume: true,
              supportsHardLinks: true,
              requiredBytes: 12_000_000_000,
              availableBytes: 250_000_000_000,
              hasSufficientSpace: true,
              conflictBytes: 1024,
              recommendedStrategy: "backup_and_rollback",
              unsupportedReason: null,
            },
          };
        case "resolve_restore_target_cmd":
          return {
            store: "steam",
            gameFolderName: "Portal 2",
            recommendedDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
            reason: "store_library_found",
            candidates: [
              {
                libraryRoot: "D:\\SteamLibrary",
                suggestedGameDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
                source: "steam_vdf",
                exists: true,
                freeBytes: 250_000_000_000,
                isRecommended: true,
              },
              {
                libraryRoot: "C:\\Program Files (x86)\\Steam",
                suggestedGameDir: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Portal 2",
                source: "steam_vdf",
                exists: true,
                freeBytes: 64_000_000_000,
                isRecommended: false,
              },
            ],
          };
        default:
          return null;
      }
    });

    render(<RestoreWizard initialSourcePath="G:\\ColdShelf\\portal-2" />);

    const targetInput = await screen.findByPlaceholderText("/path/to/library/GameFolder");
    await waitFor(() => {
      expect((targetInput as HTMLInputElement).value).toBe(
        "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
      );
    });
    fireEvent.click(screen.getByRole("button", { name: "Preview destination conflicts" }));
    expect(await screen.findByText("game.dat")).toBeInTheDocument();
    expect(screen.getByText(/not a verified payload/)).toBeInTheDocument();
    expect(mockInvoke).toHaveBeenCalledWith("preview_game_restore_cmd", {
      path: "G:\\\\ColdShelf\\\\portal-2", target: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
    });
    fireEvent.change(targetInput, { target: { value: "Z:\\Other" } });
    expect(screen.queryByText("game.dat")).not.toBeInTheDocument();
    let finishPreview!: (value: {
      fileCount: number;
      conflictCount: number;
      conflicts: string[];
      recovery: Record<string, unknown>;
    }) => void;
    const previousInvoke = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation((cmd: string, args?: unknown) => cmd === "preview_game_restore_cmd"
      ? new Promise((resolve) => { finishPreview = resolve; })
      : previousInvoke(cmd, args));
    fireEvent.click(screen.getByRole("button", { name: "Preview destination conflicts" }));
    fireEvent.change(targetInput, { target: { value: "Z:\\Changed" } });
    await act(async () => {
      finishPreview({
        fileCount: 1,
        conflictCount: 1,
        conflicts: ["stale.dat"],
        recovery: {
          destination: "Z:\\Other",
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
        },
      });
    });
    expect(screen.queryByText("stale.dat")).not.toBeInTheDocument();

    expect(
      await screen.findByText(/Detected Steam library -> Portal 2/i),
    ).toBeTruthy();
    expect(
      screen.getByText(/Active Steam library detected on this PC/i),
    ).toBeTruthy();
    expect(screen.queryByText(/\{\{store\}\}/)).toBeNull();

    // Switch to secondary Steam library candidate
    const secondCandidate = await screen.findByRole("button", {
      name: /C:\\Program Files \(x86\)\\Steam/i,
    });
    fireEvent.click(secondCandidate);
    expect((targetInput as HTMLInputElement).value).toBe(
      "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Portal 2",
    );

    // Manually type custom path, then re-detect should restore recommendedDir
    fireEvent.change(targetInput, { target: { value: "Z:\\Custom\\Test" } });
    expect((targetInput as HTMLInputElement).value).toBe("Z:\\Custom\\Test");

    const redetectBtn = screen.getByRole("button", { name: /Re-detect Library/i });
    fireEvent.click(redetectBtn);
    await waitFor(() => {
      expect((targetInput as HTMLInputElement).value).toBe(
        "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
      );
    });
  });

  it("RestoreWizard reports insufficient space and unsupported rollback strategy before starting restore", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "preview_game_restore_cmd") {
        return {
          fileCount: 5,
          conflictCount: 2,
          conflicts: ["a.bin", "b.bin"],
          recovery: {
            destination: "N:\\Share\\Game",
            destinationExists: true,
            filesystemType: "cifs",
            sameFilesystemStaging: false,
            supportsRollback: false,
            supportsResume: false,
            supportsHardLinks: false,
            requiredBytes: 8_000_000,
            availableBytes: 1_000_000,
            hasSufficientSpace: false,
            conflictBytes: 4096,
            recommendedStrategy: "direct_replace_no_rollback",
            unsupportedReason: "Network filesystem (cifs) does not support atomic rename rollback.",
          },
        };
      }
      return null;
    });

    render(<RestoreWizard initialSourcePath="E:\\ColdShelf\\netgame" initialTargetDir="N:\\Share\\Game" />);
    expect(screen.getByText(/safe backup & rollback backs up replaced files/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Preview destination conflicts" }));

    expect(await screen.findByText(/Insufficient space at destination/i)).toBeInTheDocument();
    expect(screen.getByText(/Network filesystem \(cifs\)/i)).toBeInTheDocument();
    expect(screen.getByText(/automatic rollback is not available/i)).toBeInTheDocument();
    const safeRadio = screen.getByRole("radio", { name: /Safe backup & rollback/i });
    const directRadio = screen.getByRole("radio", { name: /Direct replace without rollback/i });
    expect(safeRadio).toBeDisabled();
    expect(directRadio).toBeChecked();

    fireEvent.click(screen.getByRole("checkbox", { name: /I understand existing files may be replaced/ }));
    expect(screen.getByRole("button", { name: "Verify & Restore to SSD" })).toBeDisabled();
  });

  it("RestoreWizard streams live game_restore_preview task progress while checking destination conflicts", async () => {
    let resolvePreview!: (value: Record<string, unknown>) => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "preview_game_restore_cmd") {
        return new Promise((resolve) => {
          resolvePreview = resolve;
        });
      }
      return Promise.resolve(null);
    });

    render(<RestoreWizard initialSourcePath="E:\\ColdShelf\\twentyxx" initialTargetDir="C:\\Games\\TwentyXX" />);
    fireEvent.click(screen.getByRole("button", { name: "Preview destination conflicts" }));

    const bar = await screen.findByRole("progressbar");
    expect(bar).toHaveAttribute("aria-label", "Checking destination…");

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://task-progress")).toBe(true);
    });

    await act(async () => {
      eventHandlers.get("coldshelf://task-progress")?.({
        payload: {
          task: "game_restore_preview",
          stage: "scanning_conflicts",
          currentItem: "bin/asset.dat",
          current: 120,
          total: 3746,
          done: false,
        },
      });
    });

    expect(await screen.findByText("Scanning destination for existing files")).toBeInTheDocument();
    expect(screen.getByText(/3% \(120\/3746\)/)).toBeInTheDocument();

    await act(async () => {
      resolvePreview({
        fileCount: 3746,
        conflictCount: 0,
        conflicts: [],
        recovery: {
          destination: "C:\\Games\\TwentyXX",
          destinationExists: true,
          filesystemType: "NTFS",
          sameFilesystemStaging: true,
          supportsRollback: true,
          supportsResume: true,
          supportsHardLinks: true,
          requiredBytes: 700_000_000,
          availableBytes: 100_000_000_000,
          hasSufficientSpace: true,
          conflictBytes: 0,
          recommendedStrategy: "backup_and_rollback",
          unsupportedReason: null,
        },
      });
    });

    await waitFor(() => {
      expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
    });
    expect(screen.getByText(/3746 files listed in the archive/)).toBeInTheDocument();
  });

  it("RestoreWizard surfaces inspect errors on mount and avoids calling list_archive_extras when inspect fails", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "inspect_coldshelf_media") {
        throw new Error("Aygıt hazır değil (E:\\ColdShelf\\20xx)");
      }
      return null;
    });

    render(<RestoreWizard initialSourcePath="E:\\ColdShelf\\20xx" />);

    expect(await screen.findByText(/Aygıt hazır değil/)).toBeInTheDocument();
    expect(mockInvoke).not.toHaveBeenCalledWith("list_archive_extras_cmd", expect.anything());
  });

  it("PrintStudioView supports multi-slot selection, gallery import, undo/redo, and 3D controls for all 6 templates", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "list_saved_print_designs_cmd":
          return [];
        case "default_print_output_dir_cmd":
        case "get_print_output_dir_cmd":
          return "C:\\ColdShelf\\PrintOut";
        case "next_catalog_number_cmd":
          return "#001";
        case "extract_box_art_palette_cmd":
          return {
            surface: "#12151C",
            accent: "#F59E0B",
            text: "#F4F4F5",
            mutedText: "#A1A1AA",
            badgeBg: "#F59E0B",
            badgeText: "#090A0D",
          };
        case "generate_qr_matrix_cmd":
          return { size: 5, darkCount: 12, modules: Array(25).fill(false) };
        case "resolve_single_game_metadata_cmd":
          return SAMPLE_GAMES[0].metadata;
        case "fetch_game_media_gallery_cmd":
          return SAMPLE_GAMES[0].metadata?.galleryAssets ?? [];
        case "cache_remote_media_asset_cmd":
          return {
            localPath: `C:\\ColdShelf\\cache\\${String(args?.slotHint ?? "asset")}.png`,
            dataUrl:
              "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=",
          };
        case "read_cached_artwork_data_url_cmd":
          return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=";
        default:
          return null;
      }
    });

    render(
      <PrintStudioView
        games={SAMPLE_GAMES}
        initialGame={SAMPLE_GAMES[0]}
      />,
    );

    // Wait for initial render
    await screen.findByText(/Auto-Design \(Smart Reset\)/i);

    // Select Screenshot #1 slot in the Images tab
    const imagesTab = screen.getByRole("button", { name: /Image Slots/i });
    fireEvent.click(imagesTab);

    const shotBtn = screen.getAllByRole("button", { name: /Screenshot #1/i })[0];
    fireEvent.click(shotBtn);

    // Switch back to Front Cover and open Media Gallery to assign Collector Vertical Poster
    const coverQuickBtn = screen.getAllByRole("button", { name: /Front Cover/i })[0];
    fireEvent.click(coverQuickBtn);

    const galleryTab = screen.getByRole("button", { name: /Media Gallery/i });
    fireEvent.click(galleryTab);

    expect(await screen.findByText("Collector Vertical Poster")).toBeTruthy();
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith(
      "fetch_game_media_gallery_cmd",
      expect.objectContaining({ preferredKind: "cover" }),
    ));
    const assignBtns = screen.getAllByRole("button", { name: /Assign to Slot/i });
    fireEvent.click(assignBtns[0]);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "cache_remote_media_asset_cmd",
        expect.objectContaining({
          gameKey: "steam:220",
          url: "https://cdn.example/hl2-alt-cover.jpg",
          slotHint: "cover",
        }),
      );
    });

    // Undo / Redo check
    const undoBtn = screen.getByRole("button", { name: /Undo/i });
    expect((undoBtn as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(undoBtn);
    const redoBtn = screen.getByRole("button", { name: /Redo/i });
    expect((redoBtn as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(redoBtn);

    // Switch to Style tab so template selector is visible, and enter 3D Folded Case mode
    const styleTab = screen.getByRole("button", { name: /Style & Finish/i });
    fireEvent.click(styleTab);

    const mode3dBtn = screen.getByRole("button", { name: "3D Folded Case" });
    fireEvent.click(mode3dBtn);

    expect(await screen.findByTestId("threejs-3d-fallback")).toBeTruthy();

    // Check contextual 3D controls for ALL 6 physical templates
    const templatesToVerify: Array<{
      tpl: BoxArtTemplate;
      expectedButtonOrText: RegExp;
    }> = [
      { tpl: "bluray_case", expectedButtonOrText: /Open Case/i },
      { tpl: "dvd_case", expectedButtonOrText: /Pop Disc Out/i },
      { tpl: "cd_jewel", expectedButtonOrText: /Open Case/i },
      { tpl: "game_card", expectedButtonOrText: /Flip Card 180°/i },
      { tpl: "papercraft_insert", expectedButtonOrText: /Fold Tray/i },
      { tpl: "sticker_sheet", expectedButtonOrText: /Applied on USB \/ SD \/ Disc/i },
    ];

    const templateSelect = screen.getAllByRole("combobox")[0] as HTMLSelectElement;
    for (const check of templatesToVerify) {
      fireEvent.change(templateSelect, { target: { value: check.tpl } });
      expect(await screen.findByText(check.expectedButtonOrText)).toBeTruthy();
    }
  });

  it("ShelfView deletes an archived game from shelf and storage when confirmed", async () => {
    const onShelfChanged = vi.fn();
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "list_saved_print_designs_cmd") return [];
      if (cmd === "delete_shelf_archive_cmd") {
        return {
          archiveId: "arch-hl2",
          removedFromCatalog: true,
          deletedFromStorage: true,
          storageWasOffline: false,
          deletedPaths: ["E:\\ColdShelf\\hl2"],
          updatedVault: false,
        };
      }
      return null;
    });

    const archivedGame: UnifiedGameEntry = {
      ...SAMPLE_GAMES[0],
      status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
      shelfArchives: [
        {
          archiveId: "arch-hl2",
          store: "steam",
          storeAppId: "220",
          title: "Half-Life 2",
          buildVersion: "8942100",
          mediaLabel: "USB_32GB",
          shelfId: "SHELF-A1",
          volumeCount: 1,
          originalSizeBytes: 7_500_000_000,
          compressedSizeBytes: 4_100_000_000,
          archivePath: "E:\\ColdShelf\\hl2",
          archivedAt: "2026-11-26T12:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    };

    render(
      <ShelfView
        games={[archivedGame]}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onInspectMediaPath={vi.fn()}
        onShelfChanged={onShelfChanged}
      />,
    );

    const spineBtn = await screen.findByRole("button", { name: "Half-Life 2" });
    fireEvent.click(spineBtn);

    const removeBtn = await screen.findByRole("button", { name: /Remove from Shelf/i });
    fireEvent.click(removeBtn);

    const deleteFilesCheckbox = await screen.findByLabelText(
      /Also permanently delete archive files on the storage device/i,
    );
    fireEvent.click(deleteFilesCheckbox);

    const confirmBtn = screen.getByRole("button", { name: /Confirm Remove/i });
    fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("delete_shelf_archive_cmd", {
        archiveId: "arch-hl2",
        deleteFilesOnStorage: true,
      });
      expect(onShelfChanged).toHaveBeenCalledTimes(1);
    });

    expect(
      await screen.findByText(/Removed 'Half-Life 2' from the Physical Shelf and deleted its archive files from storage/i),
    ).toBeTruthy();
  });

  it("ShelfView displays an inline progress bar and live file progress while deleting from shelf", async () => {
    let finishDelete!: (value: unknown) => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "list_saved_print_designs_cmd") return Promise.resolve([]);
      if (cmd === "delete_shelf_archive_cmd") {
        return new Promise((resolve) => {
          finishDelete = resolve;
        });
      }
      return Promise.resolve(null);
    });

    const archivedGame: UnifiedGameEntry = {
      ...SAMPLE_GAMES[0],
      status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
      shelfArchives: [
        {
          archiveId: "arch-hl2-prog",
          store: "steam",
          storeAppId: "220",
          title: "Half-Life 2",
          buildVersion: "8942100",
          mediaLabel: "USB_32GB",
          shelfId: "SHELF-A1",
          volumeCount: 1,
          originalSizeBytes: 7_500_000_000,
          compressedSizeBytes: 4_100_000_000,
          archivePath: "E:\\ColdShelf\\steam\\hl2",
          archivedAt: "2026-11-26T12:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    };

    render(
      <ShelfView
        games={[archivedGame]}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onInspectMediaPath={vi.fn()}
      />,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Half-Life 2" }));
    fireEvent.click(await screen.findByRole("button", { name: /Remove from Shelf/i }));

    const checkbox = await screen.findByLabelText(
      /Also permanently delete archive files on the storage device/i,
    );
    fireEvent.click(checkbox);
    fireEvent.click(screen.getByRole("button", { name: /Confirm Remove/i }));

    const progressBox = await screen.findByTestId("shelf-delete-progress");
    expect(within(progressBox).getByRole("progressbar")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Removing\.\.\./i })).toBeDisabled();
    expect(checkbox).toBeDisabled();

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://task-progress")).toBe(true);
    });

    act(() => {
      eventHandlers.get("coldshelf://task-progress")?.({
        payload: {
          task: "delete_archive",
          stage: "deleting_files",
          currentItem: "data.tar.zst.001",
          current: 2,
          total: 4,
          done: false,
        },
      });
    });

    const bar = within(progressBox).getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "50");
    expect(within(progressBox).getByText(/Deleting archive files/i)).toBeInTheDocument();
    expect(within(progressBox).getByText(/50% \(2\/4\) · data\.tar\.zst\.001/i)).toBeInTheDocument();

    await act(async () => {
      finishDelete({
        archiveId: "arch-hl2-prog",
        removedFromCatalog: true,
        deletedFromStorage: true,
        storageWasOffline: false,
        deletedPaths: ["E:\\ColdShelf\\steam\\hl2"],
        updatedVault: false,
      });
    });

    await waitFor(() => {
      expect(screen.queryByTestId("shelf-delete-progress")).not.toBeInTheDocument();
    });
    expect(
      await screen.findByText(/Removed 'Half-Life 2' from the Physical Shelf and deleted its archive files from storage/i),
    ).toBeTruthy();
  });

  it("uses the chosen archive for inspection, restore and deletion", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "list_saved_print_designs_cmd") return [];
      if (cmd === "archive_available_cmd") return true;
      if (cmd === "delete_shelf_archive_cmd") return {
        archiveId: "older", removedFromCatalog: true, deletedFromStorage: false,
        storageWasOffline: false, deletedPaths: [], updatedVault: false,
      };
      return null;
    });
    const record = {
      archiveId: "newer", store: "steam" as const, storeAppId: "220", title: "Half-Life 2",
      buildVersion: "1", mediaLabel: "USB", shelfId: "SHELF-A1", volumeCount: 1,
      originalSizeBytes: 10, compressedSizeBytes: 5, archivePath: "C:\\new",
      archivedAt: "2026-11-27T12:00:00Z", vaultId: null, vaultLabel: null,
    };
    const game: UnifiedGameEntry = {
      ...SAMPLE_GAMES[0],
      status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
      shelfArchives: [record, { ...record, archiveId: "older", archivePath: "D:\\old", archivedAt: "2026-11-26T12:00:00Z" }],
    };
    const restore = vi.fn();
    const inspect = vi.fn();
    render(<ShelfView games={[game]} soundEnabled={false} dynamicAmbientLighting={false}
      onFocusGame={vi.fn()} onRestoreArchivePath={restore} onPrintBoxArt={vi.fn()} onInspectMediaPath={inspect} />);
    fireEvent.click(await screen.findByRole("button", { name: "Half-Life 2" }));
    const select = await screen.findByRole("combobox", { name: "Archive to inspect or restore" });
    fireEvent.change(select, { target: { value: "older" } });
    fireEvent.click(screen.getByRole("button", { name: "Restore to SSD" }));
    fireEvent.click(screen.getByRole("button", { name: "Health Check" }));
    expect(restore).toHaveBeenCalledWith("D:\\old");
    expect(inspect).toHaveBeenCalledWith("D:\\old");
    fireEvent.click(screen.getByRole("button", { name: /Remove from Shelf/i }));
    expect(select).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: /Confirm Remove/i }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("delete_shelf_archive_cmd", {
      archiveId: "older", deleteFilesOnStorage: false,
    }));
  });

  it("does not apply an old verification result after an archive is inspected again", async () => {
    let finishVerification!: (value: unknown) => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "inspect_coldshelf_media") return Promise.resolve({
        archive_id: "archive-a",
        game: { title: "Game A", store: "steam" },
        archive: { compressed_size_bytes: 100 },
        volume: { index: 1, total: 1 },
      });
      if (cmd === "list_save_sets_cmd") return Promise.resolve([]);
      if (cmd === "verify_archive_cmd") return new Promise((resolve) => { finishVerification = resolve; });
      return Promise.resolve(null);
    });
    render(<MediaView devices={[]} installedGames={[]} defaultCompressionLevel={6}
      initialInspectPath="archive-a" onRefresh={vi.fn()} onRestorePath={vi.fn()} />);
    const inspect = screen.getByRole("button", { name: "Inspect" });
    fireEvent.click(inspect);
    await screen.findByText("Archive integrity has not been verified during this session.");
    fireEvent.click(screen.getByRole("button", { name: "Verify BLAKE3" }));
    fireEvent.click(inspect);
    await screen.findByText("Archive integrity has not been verified during this session.");
    await act(async () => finishVerification({
      archiveId: "archive-a", gameTitle: "Game A", volumeCount: 1,
      verifiedChunks: 1, verifiedFiles: 1, streamBlake3Valid: true,
    }));
    expect(screen.queryByText(/The game payload was verified/)).not.toBeInTheDocument();
    expect(screen.getByText("Archive integrity has not been verified during this session.")).toBeInTheDocument();
  });

  it("MediaView deletes a game directly from mounted storage and removes it from the shelf", async () => {
    const onArchiveDeleted = vi.fn();
    const onRefresh = vi.fn();
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "delete_archive_from_storage_cmd") {
        return {
          archiveId: "vault-arch-1",
          removedFromCatalog: true,
          deletedFromStorage: true,
          storageWasOffline: false,
          deletedPaths: ["E:\\ColdShelf\\games\\portal-2"],
          updatedVault: true,
        };
      }
      return null;
    });

    const devices: StorageDeviceDto[] = [
      {
        mountPath: "E:\\",
        label: "USB_VAULT",
        fileSystem: "exFAT",
        busType: "usb",
        osDriveType: "removable",
        isRemovableMedia: true,
        partitionClass: "standard_data",
        freeBytes: 80_000_000_000,
        totalBytes: 128_000_000_000,
        eligibility: "eligible_removable",
        eligibilityReason: "Eligible external removable storage (Usb)",
        manifest: null,
        manifests: [],
        vault: {
          vaultId: "v-1",
          vaultLabel: "Valve Classics",
          rootPath: "E:\\ColdShelf",
          gameCount: 1,
          totalOriginalBytes: 5_000_000_000,
          totalCompressedBytes: 2_500_000_000,
          games: [
            {
              archiveId: "vault-arch-1",
              title: "Portal 2",
              store: "steam",
              storeAppId: "620",
              buildVersion: "1.0",
              relDir: "games/portal-2",
              fullPath: "E:\\ColdShelf\\games\\portal-2",
              originalSizeBytes: 5_000_000_000,
              compressedSizeBytes: 2_500_000_000,
              archivedAt: "2026-11-26T12:00:00Z",
            },
          ],
        },
      },
    ];

    render(
      <MediaView
        devices={devices}
        installedGames={[]}
        defaultCompressionLevel={6}
        onRefresh={onRefresh}
        onRestorePath={vi.fn()}
        onArchiveDeleted={onArchiveDeleted}
      />,
    );

    const deleteBtn = await screen.findByRole("button", { name: /Delete from Storage Portal 2/i });
    fireEvent.click(deleteBtn);

    const confirmBanner = await screen.findByTestId("media-delete-confirm");
    const confirmBtn = within(confirmBanner).getByRole("button", { name: /Delete Permanently/i });
    fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("delete_archive_from_storage_cmd", {
        archivePath: "E:\\ColdShelf\\games\\portal-2",
        archiveId: "vault-arch-1",
      });
      expect(onArchiveDeleted).toHaveBeenCalledTimes(1);
    });

    expect(
      await screen.findByText(/Deleted 'Portal 2' from storage and removed it from the Physical Shelf/i),
    ).toBeTruthy();
  });

  it("App refreshes Physical Shelf automatically when coldshelf://shelf-reconciled fires", async () => {
    let archivedPresent = true;
    const makeEntry = (onShelf: boolean): UnifiedGameEntry => ({
      ...SAMPLE_GAMES[0],
      status: { installed: true, archivedOnShelf: onShelf, ownedCloudOnly: false },
      shelfArchives: onShelf
        ? [
            {
              archiveId: "arch-hl2",
              store: "steam",
              storeAppId: "220",
              title: "Half-Life 2",
              buildVersion: "8942100",
              mediaLabel: "USB_32GB",
              shelfId: "SHELF-A1",
              volumeCount: 1,
              originalSizeBytes: 7_500_000_000,
              compressedSizeBytes: 4_100_000_000,
              archivePath: "E:\\ColdShelf\\hl2",
              archivedAt: "2026-11-26T12:00:00Z",
              vaultId: null,
              vaultLabel: null,
            },
          ]
        : [],
    });

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
            platform: "windows",
          };
        case "get_settings":
          return {
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["steam", "gog", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: true,
            uiSoundEffects: false,
            dynamicAmbientLighting: false,
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            customScanPaths: [],
            manualGames: [],
            emulatorProfiles: [],
            printOutputDir: null,
          };
        case "get_grouped_library_cmd": {
          const entry = makeEntry(archivedPresent);
          return [
            {
              groupId: "steam:220",
              primary: entry,
              copies: [entry],
              storeBadges: [
                {
                  store: "steam",
                  gameKey: "steam:220",
                  status: archivedPresent ? "archived_on_shelf" : "installed",
                  isPrimary: true,
                },
              ],
              hasInstalledCopy: true,
              hasArchivedCopy: archivedPresent,
            },
          ];
        }
        case "get_catalog_stats_cmd":
          return {
            installedCount: 1,
            archivedCount: archivedPresent ? 1 : 0,
            cloudOnlyCount: 0,
            totalCompressedBytes: archivedPresent ? 4_100_000_000 : 0,
            totalOriginalBytes: 7_500_000_000,
          };
        case "list_storage_devices":
          return [];
        case "list_saved_print_designs_cmd":
          return [];
        case "has_steamgriddb_key_cmd":
          return false;
        case "start_metadata_enrichment_cmd":
          return 0;
        default:
          return null;
      }
    });

    render(<App />);
    const shelfNavBtn = await screen.findByRole("button", { name: "Physical Shelf" });
    fireEvent.click(shelfNavBtn);

    expect(await screen.findByRole("button", { name: "Half-Life 2" })).toBeTruthy();

    archivedPresent = false;
    await act(async () => {
      eventHandlers.get("coldshelf://shelf-reconciled")?.({
        payload: { prunedArchiveIds: ["arch-hl2"], prunedTitles: ["Half-Life 2"] },
      });
    });

    expect(await screen.findByText(/Physical Shelf is Empty/i)).toBeTruthy();
  });

  it("App displays active-job quit confirmation modal on coldshelf://confirm-quit-active-job and handles Keep Running vs Cancel & Quit", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.33.0",
            coreVersion: "0.33.0",
            specVersion: "1.0",
            platform: "windows",
          };
        case "get_settings":
          return {
            language: "en",
            steamPaths: [],
            gogPaths: [],
            epicPaths: [],
            amazonPaths: [],
            eaPaths: [],
            ubisoftPaths: [],
            manualGames: [],
            emulatorProfiles: [],
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["steam", "gog", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: false,
          };
        case "get_grouped_library_cmd":
        case "get_cached_grouped_library_cmd":
        case "list_storage_devices":
          return [];
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 0,
            totalOriginalBytes: 0,
            totalCompressedBytes: 0,
            totalSavedBytes: 0,
            verifiedOrParityCount: 0,
            healthPct: 100,
          };
        case "start_metadata_enrichment_cmd":
          return 0;
        default:
          return null;
      }
    });

    render(<App />);
    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://confirm-quit-active-job")).toBe(true);
    });

    await act(async () => {
      eventHandlers.get("coldshelf://confirm-quit-active-job")?.({
        payload: { activeJobCount: 2 },
      });
    });

    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText(/Active Operation in Progress/i)).toBeTruthy();
    expect(screen.getByText(/2 active operation\(s\)/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Keep Running \(Don't Quit\)/i }));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("cancel_active_jobs_and_quit", undefined);

    // Trigger again and test Turkish copy + Cancel Job & Quit
    await act(async () => {
      await i18n.changeLanguage("tr");
      eventHandlers.get("coldshelf://confirm-quit-active-job")?.({
        payload: { activeJobCount: 1 },
      });
    });

    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText(/Devam Eden İşlem Var/i)).toBeTruthy();
    expect(screen.getByText(/1 aktif işlem/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /İşi İptal Et ve Çık/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("cancel_active_jobs_and_quit", undefined);
    });
  });

  it("pickBestBackTextureCandidate prefers quality backgrounds, rejects icons/covers/small images, and only falls back to distinct non-banner hero", () => {
    const picked = pickBestBackTextureCandidate(
      [
        { id: "cover-1", kind: "cover", provider: "steam", label: "Cover", url: "https://ex/cover.jpg", width: 600, height: 900 },
        { id: "tiny-bg", kind: "background", provider: "steam", label: "Tiny", url: "https://ex/tiny.jpg", width: 200, height: 150 },
        { id: "hero-1", kind: "hero", provider: "steam", label: "Hero", url: "https://ex/hero.jpg", width: 1920, height: 1080 },
        { id: "bg-1", kind: "background", provider: "steam", label: "Steam Key Art Background", url: "https://ex/bg.jpg", width: 1920, height: 1080 },
      ],
      "bluray_case",
    );
    expect(picked?.id).toBe("bg-1");

    const heroFallback = pickBestBackTextureCandidate(
      [
        { id: "hero-dup", kind: "hero", provider: "steam", label: "Used Hero", localPath: "C:\\art\\hero.jpg", width: 1200, height: 900 },
        { id: "hero-banner", kind: "hero", provider: "steam", label: "Ultra Wide Banner", url: "https://ex/banner.jpg", width: 1920, height: 620 },
        { id: "hero-alt", kind: "hero", provider: "steamgriddb", label: "Alt Hero", url: "https://ex/alt-hero.jpg", width: 1200, height: 900 },
      ],
      "bluray_case",
      { existingHeroPath: "C:\\art\\hero.jpg" },
    );
    expect(heroFallback?.id).toBe("hero-alt");

    const none = pickBestBackTextureCandidate(
      [
        { id: "logo-1", kind: "logo", provider: "steam", label: "Logo", url: "https://ex/logo.png", width: 800, height: 400 },
        { id: "shot-1", kind: "screenshot", provider: "steam", label: "Shot", url: "https://ex/shot.jpg", width: 1920, height: 1080 },
      ],
      "bluray_case",
    );
    expect(none).toBeNull();
  });

  it("supports multiple saved designs per game, Apply action (no Duplicate), and auto-design background texture caching", async () => {
    const savedStore: SavedPrintDesign[] = [
      {
        designId: "d-other",
        gameKey: "gog:999",
        gameTitle: "Portal 2",
        templateKind: "dvd_case",
        designJson: JSON.stringify({
          ...buildAutoDesign(null, "#099", "dvd_case"),
          designId: "d-other",
          gameKey: "gog:999",
          title: "Portal 2",
          subtitle: "Collector Steel",
          finishStyle: "metallic",
          backPattern: "scanlines",
          palette: {
            surface: "#181B22",
            surfaceAlt: "#232834",
            accent: "#38BDF8",
            textPrimary: "#F8FAFC",
            textMuted: "#94A3B8",
            badgeBg: "#38BDF8",
            badgeText: "#0F172A",
          },
        }),
        pdfPath: null,
        previewThumbPath: null,
        createdAt: "2026-12-01T10:00:00Z",
        updatedAt: "2026-12-01T10:00:00Z",
      },
    ];

    const gameWithBg: UnifiedGameEntry = {
      ...SAMPLE_GAMES[0],
      metadata: {
        ...SAMPLE_GAMES[0].metadata!,
        galleryAssets: [
          ...SAMPLE_GAMES[0].metadata!.galleryAssets,
          {
            id: "steam-220-bgraw",
            kind: "background",
            provider: "steam",
            label: "Steam Key Art Background",
            url: "https://cdn.example/hl2-bgraw.jpg",
            localPath: null,
            width: 1920,
            height: 1080,
          },
        ],
      },
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "list_saved_print_designs_cmd":
          return [...savedStore].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
        case "default_print_output_dir_cmd":
        case "get_print_output_dir_cmd":
          return "C:\\ColdShelf\\PrintOut";
        case "next_catalog_number_cmd":
          return "#002";
        case "resolve_single_game_metadata_cmd":
          return gameWithBg.metadata;
        case "generate_qr_matrix_cmd":
          return { size: 5, darkCount: 12, modules: Array(25).fill(false) };
        case "cache_remote_media_asset_cmd":
          return {
            localPath: `C:\\ColdShelf\\cache\\${String(args?.slotHint ?? "asset")}.png`,
            dataUrl: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=",
          };
        case "read_cached_artwork_data_url_cmd":
          return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=";
        case "save_print_design_cmd": {
          const incoming = args?.design as BoxArtDesign;
          const id = incoming.designId ?? `d-hl2-${savedStore.length}`;
          const next: SavedPrintDesign = {
            designId: id,
            gameKey: incoming.gameKey,
            gameTitle: incoming.title,
            templateKind: incoming.template,
            designJson: JSON.stringify({ ...incoming, designId: id }),
            pdfPath: (args?.pdfPath as string | null) ?? null,
            previewThumbPath: incoming.coverImagePath ?? null,
            createdAt: "2026-12-03T12:00:00Z",
            updatedAt: new Date(Date.UTC(2026, 11, 3, 12, 0, savedStore.length)).toISOString(),
          };
          const existingIdx = savedStore.findIndex((s) => s.designId === id);
          if (existingIdx >= 0) savedStore[existingIdx] = next;
          else savedStore.unshift(next);
          return next;
        }
        default:
          return null;
      }
    });

    render(<PrintStudioView games={[gameWithBg]} initialGame={gameWithBg} />);

    // Auto-design caches the background texture for back_bg
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "cache_remote_media_asset_cmd",
        expect.objectContaining({
          gameKey: "steam:220",
          url: "https://cdn.example/hl2-bgraw.jpg",
          slotHint: "back_bg",
        }),
      );
    });

    // Save first design for Half-Life 2
    fireEvent.click(screen.getByRole("button", { name: /^Save Design$/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_print_design_cmd",
        expect.objectContaining({
          design: expect.objectContaining({
            gameKey: "steam:220",
            backBgImagePath: "C:\\ColdShelf\\cache\\back_bg.png",
          }),
        }),
      );
    });

    // Save as New Design creates a second variant for the same game (designId: null, pdfPath: null)
    const saveAsNewBtn = await screen.findByRole("button", { name: /Save as New Design/i });
    fireEvent.click(saveAsNewBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_print_design_cmd",
        expect.objectContaining({
          design: expect.objectContaining({ designId: null, gameKey: "steam:220" }),
          pdfPath: null,
        }),
      );
    });
    expect(await screen.findByText(/Game Designs \(2\)/i)).toBeTruthy();

    // Open Saved Designs tab: verify "Duplicate" is gone and "Apply" is present
    fireEvent.click(screen.getByRole("button", { name: /Saved Designs \(3\)/i }));
    expect(screen.queryByRole("button", { name: /Duplicate/i })).toBeNull();
    const applyBtns = screen.getAllByRole("button", { name: /^Apply$/i });
    expect(applyBtns.length).toBe(3);

    // Apply Portal 2's style (another game's design) onto Half-Life 2 without overwriting Half-Life 2's title
    const portalApplyBtn = applyBtns[applyBtns.length - 1];
    fireEvent.click(portalApplyBtn);
    expect(await screen.findByText(/Applied "Portal 2" style to "Half-Life 2"/i)).toBeTruthy();

    // Apply the first Half-Life 2 variant directly (same game -> activates without "(Copy)")
    const hl2ApplyBtn = screen.getAllByRole("button", { name: /^Apply$/i })[0];
    fireEvent.click(hl2ApplyBtn);
    expect(await screen.findByText(/Applied "Half-Life 2" as the active design/i)).toBeTruthy();
    expect(screen.queryByText(/\(Copy\)/i)).toBeNull();

    // Start a fresh design variant for the same game
    fireEvent.click(screen.getByRole("button", { name: /^New Design$/i }));
    expect(await screen.findByText("New Draft")).toBeTruthy();
  });

  it("SavedDesignsGallery filters by search, template, current game, PDF presence, and switches display modes", () => {
    const makeSaved = (
      designId: string,
      gameKey: string,
      title: string,
      template: BoxArtTemplate,
      updatedAt: string,
      pdfPath: string | null,
    ): SavedPrintDesign => ({
      designId,
      gameKey,
      gameTitle: title,
      templateKind: template,
      designJson: JSON.stringify({
        ...buildAutoDesign(null, `#${designId}`, template),
        designId,
        gameKey,
        title,
      }),
      pdfPath,
      previewThumbPath: null,
      createdAt: updatedAt,
      updatedAt,
    });

    const designs = [
      makeSaved("001", "steam:220", "Half-Life 2", "bluray_case", "2026-12-03T12:00:00Z", "C:\\out\\hl2.pdf"),
      makeSaved("002", "steam:220", "Half-Life 2 Alt", "dvd_case", "2026-12-02T12:00:00Z", null),
      makeSaved("003", "gog:620", "Portal 2", "cd_jewel", "2026-12-01T12:00:00Z", null),
    ];

    const onApplyDesign = vi.fn();
    render(
      <SavedDesignsGallery
        designs={designs}
        activeDesignId="001"
        selectedGameKey="steam:220"
        onOpenPdf={vi.fn()}
        onRevealFolder={vi.fn()}
        onEditDesign={vi.fn()}
        onApplyDesign={onApplyDesign}
        onDeleteDesign={vi.fn()}
      />,
    );

    expect(screen.getByText("3 / 3")).toBeTruthy();

    // Filter to This Game
    fireEvent.click(screen.getByRole("button", { name: "This Game" }));
    expect(screen.getByText("2 / 3")).toBeTruthy();
    expect(screen.queryByText("Portal 2")).toBeNull();

    // Filter to Has PDF
    fireEvent.click(screen.getByRole("button", { name: "Has PDF" }));
    expect(screen.getByText("1 / 3")).toBeTruthy();

    // Reset filters
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    expect(screen.getByText("3 / 3")).toBeTruthy();

    // Template filter
    fireEvent.change(screen.getByLabelText("All Templates"), { target: { value: "cd_jewel" } });
    expect(screen.getByText("1 / 3")).toBeTruthy();
    expect(screen.getByText("Portal 2")).toBeTruthy();

    // Search + Reset
    fireEvent.change(screen.getByLabelText("All Templates"), { target: { value: "all" } });
    fireEvent.change(screen.getByPlaceholderText("Search saved designs..."), { target: { value: "Alt" } });
    expect(screen.getByText("1 / 3")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));

    // Switch to Compact view & By Game grouped view
    fireEvent.click(screen.getByRole("button", { name: "Compact" }));
    fireEvent.click(screen.getByRole("button", { name: "Apply Half-Life 2" }));
    expect(onApplyDesign).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "By Game" }));
    expect(screen.getByText("2")).toBeTruthy();
  });

  it("PrintStudioView supports hybrid community sharing (CS1-... short code + .csbox package export/import)", async () => {
    const importedDesign: BoxArtDesign = {
      ...buildAutoDesign(SAMPLE_GAMES[0], "#088", "dvd_case"),
      title: "Community Collector HL2",
      finishStyle: "holographic",
      backPattern: "dots",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "list_saved_print_designs_cmd":
          return [];
        case "default_print_output_dir_cmd":
        case "get_print_output_dir_cmd":
          return "C:\\ColdShelf\\PrintOut";
        case "next_catalog_number_cmd":
          return "#003";
        case "resolve_single_game_metadata_cmd":
          return SAMPLE_GAMES[0].metadata;
        case "generate_qr_matrix_cmd":
          return { size: 5, darkCount: 12, modules: Array(25).fill(false) };
        case "fetch_game_media_gallery_cmd":
          return [];
        case "export_design_share_code_cmd":
          return {
            code: "CS1-TESTCODE123",
            codeLength: 15,
            hasLocalOnlyAssets: true,
            localOnlySlots: ["cover"],
            remoteAssetCount: 1,
          };
        case "export_design_csbox_cmd":
          return {
            outputPath: "C:\\ColdShelf\\PrintOut\\hl2.csbox",
            bytesWritten: 2048,
            embeddedAssetCount: 2,
          };
        case "import_design_share_code_cmd":
          return {
            design: importedDesign,
            embeddedAssetCount: 0,
            downloadedAssetCount: 2,
            missingSlots: [],
            warnings: [],
          };
        case "import_design_csbox_cmd":
          return {
            design: { ...importedDesign, title: "HL2 From Csbox" },
            embeddedAssetCount: 3,
            downloadedAssetCount: 0,
            missingSlots: [],
            warnings: [],
          };
        default:
          return null;
      }
    });

    render(<PrintStudioView games={SAMPLE_GAMES} initialGame={SAMPLE_GAMES[0]} />);

    fireEvent.click(await screen.findByRole("button", { name: /Share \/ Import/i }));
    expect(await screen.findByRole("dialog", { name: /Community Share & Import/i })).toBeTruthy();

    // Generate CS1-... short code & see local-only warning
    fireEvent.click(screen.getByRole("button", { name: /Generate Code/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("export_design_share_code_cmd", expect.anything());
    });
    expect((screen.getByLabelText(/Compact Share Code/i) as HTMLTextAreaElement).value).toBe("CS1-TESTCODE123");
    expect(screen.getByText(/Custom local images were found/i)).toBeTruthy();

    // Export .csbox package
    fireEvent.click(screen.getByRole("button", { name: /Export \.csbox/i }));
    expect(await screen.findByText(/Saved \.csbox package \(2 embedded images\)/i)).toBeTruthy();

    // Switch to Import tab & import CS1-... code
    fireEvent.click(screen.getByRole("button", { name: /^Import$/i }));
    fireEvent.change(screen.getByPlaceholderText("CS1-..."), { target: { value: "CS1-TESTCODE123" } });
    fireEvent.click(screen.getByRole("button", { name: /Import Code/i }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("import_design_share_code_cmd", {
        code: "CS1-TESTCODE123",
        targetGameKey: "steam:220",
      });
    });
    expect(await screen.findByText(/Imported "Community Collector HL2" \(2 artwork assets loaded\)/i)).toBeTruthy();

    // Re-open modal and import .csbox package
    fireEvent.click(screen.getByRole("button", { name: /Share \/ Import/i }));
    fireEvent.click(screen.getByRole("button", { name: /^Import$/i }));
    fireEvent.click(screen.getByRole("button", { name: /Choose \.csbox File/i }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("import_design_csbox_cmd", {
        packagePath: null,
        targetGameKey: "steam:220",
      });
    });
    expect(await screen.findByText(/Imported "HL2 From Csbox" \(3 artwork assets loaded\)/i)).toBeTruthy();
  });

  it("RestoreWizard opens install folder and validated launch URI via IPC buttons with UI error reporting", async () => {
    const onRestoreCompleted = vi.fn();
    let rejectUri = false;

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "inspect_coldshelf_media":
          return {
            format: "ColdShelf-v1",
            created_at: "2026-11-26T12:00:00Z",
            game: {
              store: "steam",
              store_app_id: "620",
              title: "Portal 2",
              build_version: "14289103",
              platform: "windows",
              original_install_dir: "Portal 2",
              executable_rel_path: "portal2.exe",
              custom_launch_args: [],
            },
            archive: {
              archive_id: "arch-p2",
              codec: "zstd",
              compression_level: 10,
              original_size_bytes: 12_000_000_000,
              compressed_size_bytes: 6_500_000_000,
              solid_block_size: 67108864,
              chunk_size: 16777216,
              chunks: [],
              files: [],
            },
            redundancy: {
              scheme: "rs-shard",
              data_shards: 10,
              parity_shards: 2,
              parity_files: [],
            },
            volume: {
              index: 1,
              total: 1,
              label: "USB_32GB",
              max_volume_bytes: 32000000000,
            },
          };
        case "list_archive_extras":
        case "list_archive_extras_cmd":
          return [];
        case "resolve_restore_target_cmd":
          return {
            store: "steam",
            gameFolderName: "Portal 2",
            recommendedDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
            reason: "store_library_found",
            candidates: [],
          };
        case "start_restore_job":
          return { jobId: "restore-job-1" };
        case "open_path_in_os_cmd":
          return null;
        case "open_restore_launch_uri_cmd":
          if (rejectUri) {
            throw new Error("Unsupported or invalid store launch URI");
          }
          return null;
        default:
          return null;
      }
    });

    render(
      <RestoreWizard
        initialSourcePath="G:\\ColdShelf\\portal-2"
        onRestoreCompleted={onRestoreCompleted}
      />,
    );

    const targetInput = await screen.findByPlaceholderText("/path/to/library/GameFolder");
    await waitFor(() => {
      expect((targetInput as HTMLInputElement).value).toBe(
        "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
      );
    });

    const start = screen.getByRole("button", { name: /Verify & Restore to SSD/i });
    const acknowledgement = screen.getByRole("checkbox", { name: /I understand existing files may be replaced/ });
    expect(start).toBeDisabled();
    fireEvent.submit(start.closest("form")!);
    expect(mockInvoke).not.toHaveBeenCalledWith("start_restore_job", expect.anything());
    expect(screen.getByText(/Review and acknowledge the restore risk before continuing\./)).toBeInTheDocument();
    fireEvent.click(acknowledgement);
    expect(start).toBeEnabled();
    fireEvent.change(targetInput, { target: { value: "D:\\another-game" } });
    expect(acknowledgement).not.toBeChecked();
    expect(start).toBeDisabled();
    fireEvent.change(targetInput, { target: { value: "D:\\SteamLibrary\\steamapps\\common\\Portal 2" } });
    fireEvent.click(acknowledgement);
    fireEvent.click(start);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("start_restore_job", expect.anything());
      expect(eventHandlers.has("coldshelf://job-finished")).toBe(true);
    });

    await act(async () => {
      eventHandlers.get("coldshelf://job-finished")?.({
        payload: {
          jobId: "restore-job-1",
          result: {
            archiveId: "arch-p2",
            gameTitle: "Portal 2",
            destinationDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
            restoredFiles: 42,
            postAction: {
              message: "Restored Steam manifest.",
              launchUri: "steam://validate/620",
              registrationStatus: "registered",
              requiresLauncherRestart: true,
            },
          },
        },
      });
    });

    expect(onRestoreCompleted).toHaveBeenCalledTimes(1);
    expect(await screen.findByText(/Restore Completed & Verified/i)).toBeTruthy();

    // No <a> element should be rendered for launchUri
    expect(document.querySelector('a[href^="steam://"]')).toBeNull();

    const openFolderBtn = screen.getByRole("button", { name: /Open Install Folder/i });
    fireEvent.click(openFolderBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("open_path_in_os_cmd", {
        path: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
      });
    });

    const launchBtn = screen.getByRole("button", { name: /Open Steam Verification URI/i });
    fireEvent.click(launchBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("open_restore_launch_uri_cmd", {
        uri: "steam://validate/620",
      });
    });

    rejectUri = true;
    fireEvent.click(launchBtn);
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Unsupported or invalid store launch URI");
  });

  it("TopConsoleBar shows dynamic app version and localized studio subtitle fallback instead of static phase badge", async () => {
    const baseProps = {
      activeSection: "library" as const,
      onSelect: vi.fn(),
      eligibleDriveCount: 0,
      metadataSync: { syncing: false, completed: 0, total: 0 },
    };

    const { rerender } = render(<TopConsoleBar {...baseProps} appInfo={null} />);
    expect(screen.getByText("Cold Storage Studio")).toBeTruthy();
    expect(screen.queryByText(/Phase 2\.7/i)).toBeNull();

    await act(async () => {
      await i18n.changeLanguage("tr");
    });
    expect(screen.getByText("Soğuk Depolama Stüdyosu")).toBeTruthy();
    expect(screen.queryByText(/Faz 2\.7/i)).toBeNull();

    rerender(
      <TopConsoleBar
        {...baseProps}
        appInfo={{
          name: "ColdShelf",
          version: "0.30.1",
          coreVersion: "0.30.1",
          specVersion: "1.0",
          platform: "windows",
          isElevated: false,
        }}
      />,
    );
    expect(screen.getByText("v0.30.1")).toBeTruthy();
    expect(screen.queryByText("Soğuk Depolama Stüdyosu")).toBeNull();
  });

  it("renders Epic launch button and elevation recovery action for post-restore registration", async () => {
    let restoreJobSeq = 0;
    const epicManifest = {
      format: "ColdShelf-v1",
      created_at: "2026-12-08T12:00:00Z",
      game: {
        store: "epic" as const,
        store_app_id: "Quail",
        title: "20XX",
        build_version: "1.42.13rc1",
        platform: "windows" as const,
        original_install_dir: "TwentyXX",
        executable_rel_path: "20XX.exe",
        custom_launch_args: [],
      },
      archive: {
        archive_id: "arch-20xx",
        codec: "zstd",
        compression_level: 10,
        original_size_bytes: 1_663_566_884,
        compressed_size_bytes: 800_000_000,
        solid_block_size: 67108864,
        chunk_size: 16777216,
        chunks: [],
        files: [],
      },
      redundancy: {
        scheme: "rs-shard",
        data_shards: 10,
        parity_shards: 2,
        parity_files: [],
      },
      volume: {
        index: 1,
        total: 1,
        label: "USB_32GB",
        max_volume_bytes: 32000000000,
      },
    };

    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "inspect_coldshelf_media") return epicManifest;
      if (cmd === "list_archive_extras_cmd") return [];
      if (cmd === "list_save_sets_cmd") return [];
      if (cmd === "resolve_restore_target_cmd") {
        return {
          store: "epic",
          gameFolderName: "TwentyXX",
          recommendedDir: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
          candidates: [],
          reason: "store_library_found",
        };
      }
      if (cmd === "preview_game_restore_cmd") {
        return {
          fileCount: 10,
          conflictCount: 0,
          conflicts: [],
          recovery: {
            destination: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
            destinationExists: false,
            filesystemType: "NTFS",
            sameFilesystemStaging: true,
            supportsRollback: true,
            supportsResume: true,
            supportsHardLinks: true,
            requiredBytes: 1024,
            availableBytes: 100_000_000,
            hasSufficientSpace: true,
            conflictBytes: 0,
            recommendedStrategy: "backup_and_rollback",
            unsupportedReason: null,
          },
        };
      }
      if (cmd === "check_restore_target_writable_cmd") return true;
      if (cmd === "start_restore_job") return { jobId: `restore-epic-${++restoreJobSeq}` };
      if (cmd === "open_restore_launch_uri_cmd") return undefined;
      if (cmd === "relaunch_as_admin_cmd") return undefined;
      return undefined;
    });

    render(
      <RestoreWizard
        initialSourcePath={"F:\\20XX\\vol_001"}
        platform="windows"
        isElevated={false}
      />,
    );

    const targetInput = await screen.findByPlaceholderText("/path/to/library/GameFolder");
    await waitFor(() => {
      expect((targetInput as HTMLInputElement).value).toBe(
        "C:\\Users\\Melih\\Epic Games\\TwentyXX",
      );
    });

    const acknowledgement = await screen.findByRole("checkbox", {
      name: /I understand existing files may be replaced/i,
    });
    fireEvent.click(acknowledgement);

    const startBtn = screen.getByRole("button", { name: /Verify & Restore to SSD/i });
    await waitFor(() => {
      expect((startBtn as HTMLButtonElement).disabled).toBe(false);
    });
    fireEvent.click(startBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("start_restore_job", expect.anything());
      expect(eventHandlers.has("coldshelf://job-finished")).toBe(true);
    });

    const epicUri = "com.epicgames.launcher://apps/ns20xx%3Aitem20xx%3AQuail?action=launch&silent=true";
    await act(async () => {
      eventHandlers.get("coldshelf://job-finished")?.({
        payload: {
          jobId: "restore-epic-1",
          result: {
            archiveId: "arch-20xx",
            gameTitle: "20XX",
            destinationDir: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
            restoredFiles: 10,
            postAction: {
              message: "Registered Epic Games title.",
              launchUri: epicUri,
              registrationStatus: "registered",
              requiresLauncherRestart: true,
            },
          },
        },
      });
    });

    const epicLaunchBtn = await screen.findByRole("button", { name: /Open in Epic Games/i });
    fireEvent.click(epicLaunchBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("open_restore_launch_uri_cmd", {
        uri: epicUri,
      });
    });

    // Trigger a second restore job that returns requires_elevation
    if (!(acknowledgement as HTMLInputElement).checked) {
      fireEvent.click(acknowledgement);
    }
    fireEvent.click(startBtn);
    await waitFor(() => {
      expect(
        mockInvoke.mock.calls.filter(([cmd]) => cmd === "start_restore_job"),
      ).toHaveLength(2);
      expect(screen.getByText(/Starting operation/i)).toBeTruthy();
      expect(eventHandlers.has("coldshelf://job-finished")).toBe(true);
    });
    const secondFinishHandler = eventHandlers.get("coldshelf://job-finished");
    expect(secondFinishHandler).toBeDefined();
    await act(async () => {
      secondFinishHandler!({
        payload: {
          jobId: "restore-epic-2",
          result: {
            archiveId: "arch-20xx",
            gameTitle: "20XX",
            destinationDir: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
            restoredFiles: 10,
            postAction: {
              message: "Elevation required",
              launchUri: null,
              registrationStatus: "requires_elevation",
              requiresLauncherRestart: false,
            },
          },
        },
      });
    });

    expect(await screen.findByText(/Restart ColdShelf as Administrator to register this game/i)).toBeTruthy();
    const adminBtn = screen.getByRole("button", { name: /Restart as Administrator/i });
    fireEvent.click(adminBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("relaunch_as_admin_cmd", {
        restoreSource: "F:\\20XX\\vol_001",
        restoreDest: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
      });
    });
  });

  it("lists all standalone archives on a MediaView device card and persists verified-this-session across re-inspects", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "inspect_coldshelf_media") {
        const path = (args as { path: string }).path;
        if (path.includes("20xx")) {
          return {
            spec_version: "1.0",
            archive_id: "arch-20xx",
            created_at: "2026-12-01T10:00:00Z",
            created_by: "coldshelf-core/0.63.0",
            game: {
              title: "20XX",
              store: "epic",
              store_app_id: "94476",
              build_version: "1.42",
              original_install_dir: "20XX",
              platform: "windows",
            },
            archive: {
              original_size_bytes: 1_550_000_000,
              compressed_size_bytes: 679_000_000,
              file_count: 100,
              compression_algo: "zstd",
              compression_level: 1,
              checksum_algo: "blake3",
              stream_blake3: "abc",
              read_only: true,
            },
            volume: { index: 1, total: 1, media_preset: "single_drive", chunks: [] },
            store_manifest: { format: "epic_item", snapshot_files: [], metadata: {} },
          };
        }
      }
      if (cmd === "list_save_sets_cmd") return [];
      if (cmd === "last_archive_verification_cmd") return "2026-12-11T15:27:42Z";
      if (cmd === "get_offline_play_attestation_cmd") return null;
      if (cmd === "verify_archive_cmd") {
        return {
          archiveId: "arch-20xx",
          gameTitle: "20XX",
          volumeCount: 1,
          verifiedChunks: 1,
          verifiedFiles: 100,
          streamBlake3Valid: true,
        };
      }
      return null;
    });

    const multiDevice: StorageDeviceDto = {
      mountPath: "E:\\",
      label: "USB_32GB",
      fileSystem: "exFAT",
      busType: "usb",
      osDriveType: "removable",
      isRemovableMedia: true,
      partitionClass: "standard_data",
      freeBytes: 20_000_000_000,
      totalBytes: 32_000_000_000,
      eligibility: "eligible_removable",
      eligibilityReason: "Eligible",
      manifest: {
        archiveId: "arch-20xx",
        gameTitle: "20XX",
        store: "epic",
        buildVersion: "1.42",
        volumeIndex: 1,
        totalVolumes: 1,
        originalSizeBytes: 1_550_000_000,
        compressedSizeBytes: 679_000_000,
        archivePath: "E:\\ColdShelf\\20xx",
      },
      manifests: [
        {
          archiveId: "arch-20xx",
          gameTitle: "20XX",
          store: "epic",
          buildVersion: "1.42",
          volumeIndex: 1,
          totalVolumes: 1,
          originalSizeBytes: 1_550_000_000,
          compressedSizeBytes: 679_000_000,
          archivePath: "E:\\ColdShelf\\20xx",
        },
        {
          archiveId: "arch-ninja-amazon",
          gameTitle: "10 Second Ninja X",
          store: "amazon",
          buildVersion: "1.0",
          volumeIndex: 1,
          totalVolumes: 1,
          originalSizeBytes: 425_000_000,
          compressedSizeBytes: 340_000_000,
          archivePath: "E:\\ColdShelf\\amazon\\10-second-ninja-x",
        },
        {
          archiveId: "arch-ninja-steam",
          gameTitle: "10 Second Ninja X",
          store: "steam",
          buildVersion: "1.0",
          volumeIndex: 1,
          totalVolumes: 1,
          originalSizeBytes: 322_000_000,
          compressedSizeBytes: 239_000_000,
          archivePath: "E:\\ColdShelf\\steam\\10-second-ninja-x",
        },
      ],
      vault: null,
    };

    render(
      <MediaView
        devices={[multiDevice]}
        installedGames={[]}
        defaultCompressionLevel={6}
        onRefresh={vi.fn()}
        onRestorePath={vi.fn()}
      />,
    );

    expect(screen.getByText("3 archives")).toBeInTheDocument();
    expect(screen.getAllByText("10 Second Ninja X")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Inspect 20XX (Epic Games)" }));
    await screen.findByText("Previously verified");

    fireEvent.click(screen.getByRole("button", { name: "Verify BLAKE3" }));
    expect(await screen.findByText("Verified this session")).toBeInTheDocument();

    // Re-inspecting the same archive keeps the Verified this session status
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    expect(await screen.findByText("Verified this session")).toBeInTheDocument();
  });
});
