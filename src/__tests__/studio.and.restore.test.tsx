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
      eventHandlers.delete(eventName);
    };
  },
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (eventName: string, cb: (event: { payload: unknown }) => void) =>
    mockListen(eventName, cb),
}));

import { App } from "../App";
import { MediaView } from "../components/MediaView";
import { RestoreWizard } from "../components/RestoreWizard";
import { ShelfView } from "../components/ShelfView";
import { PrintStudioView } from "../components/print-studio/PrintStudioView";
import { MediaGalleryControls } from "../components/print-studio/inspector/ArtworkFramingControls";
import { buildAutoDesign } from "../components/print-studio/templates";
import type { BoxArtTemplate, StorageDeviceDto, UnifiedGameEntry } from "../types/ipc";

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

    expect(
      await screen.findByText(/Detected Steam library -> Portal 2/i),
    ).toBeTruthy();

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
});
