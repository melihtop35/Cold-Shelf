import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

import { MediaRitualOverlay } from "../components/MediaRitualOverlay";
import { ShelfView } from "../components/ShelfView";
import { PrintStudioView } from "../components/print-studio/PrintStudioView";
import { buildAutoDesign } from "../components/print-studio/templates";
import { GeneralSettings } from "../components/settings/GeneralSettings";
import {
  DEFAULT_STORE_PRIORITY_ORDER,
  type SavedPrintDesign,
  type StorageDeviceDto,
  type UnifiedGameEntry,
} from "../types/ipc";

const ARCHIVED_GAME: UnifiedGameEntry = {
  title: "Sample Collector Game",
  store: "steam",
  storeAppId: "9001",
  buildVersion: "1.0.0",
  installPath: "C:\\Games\\SampleCollector",
  installDirName: "SampleCollector",
  executableRelPath: "sample.exe",
  sizeBytes: 12_000_000_000,
  platform: "windows",
  installedGame: null,
  status: {
    installed: false,
    archivedOnShelf: true,
    ownedCloudOnly: false,
  },
  metadata: null,
  shelfArchives: [
    {
      archiveId: "arch-sample-1",
      store: "steam",
      storeAppId: "9001",
      title: "Sample Collector Game",
      buildVersion: "1.0.0",
      mediaLabel: "USB_DRIVE",
      shelfId: "SHELF-1",
      volumeCount: 1,
      originalSizeBytes: 12_000_000_000,
      compressedSizeBytes: 7_500_000_000,
      archivePath: "X:\\ColdShelf\\sample-collector",
      archivedAt: "2026-12-01T10:00:00Z",
      vaultId: null,
      vaultLabel: null,
    },
  ],
};

describe("Physical Shelf Studio integration, ArchivePath ritual, and Background settings", () => {
  beforeEach(async () => {
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue(null);
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: { invoke: mockInvoke },
      configurable: true,
    });
    await i18n.changeLanguage("en");
  });

  afterEach(() => {
    cleanup();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("ShelfView renders saved BoxArtDesign, toggles Showcase mode, switches variants, and launches Print Studio", async () => {
    const primaryDesign = buildAutoDesign(ARCHIVED_GAME, "#077", "dvd_case");
    primaryDesign.designId = "design-primary";
    primaryDesign.catalogNumber = "#077";
    primaryDesign.title = "Sample Steelbook Edition";
    primaryDesign.description = "Custom shelf collector blurb for this release.";

    const altDesign = buildAutoDesign(ARCHIVED_GAME, "#088", "cd_jewel");
    altDesign.designId = "design-alt";
    altDesign.catalogNumber = "#088";
    altDesign.title = "Sample Jewel Edition";

    const savedList: SavedPrintDesign[] = [
      {
        designId: "design-primary",
        gameKey: "steam:9001",
        gameTitle: ARCHIVED_GAME.title,
        templateKind: "dvd_case",
        designJson: JSON.stringify(primaryDesign),
        pdfPath: null,
        previewThumbPath: null,
        createdAt: "2026-12-01T10:00:00Z",
        updatedAt: "2026-12-02T10:00:00Z",
      },
      {
        designId: "design-alt",
        gameKey: "steam:9001",
        gameTitle: ARCHIVED_GAME.title,
        templateKind: "cd_jewel",
        designJson: JSON.stringify(altDesign),
        pdfPath: null,
        previewThumbPath: null,
        createdAt: "2026-12-01T08:00:00Z",
        updatedAt: "2026-12-01T09:00:00Z",
      },
    ];

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "list_saved_print_designs_cmd") return savedList;
      if (cmd === "save_print_design_cmd") return savedList[1];
      return null;
    });

    const onPrintBoxArt = vi.fn();
    render(
      <ShelfView
        games={[ARCHIVED_GAME]}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={onPrintBoxArt}
        onInspectMediaPath={vi.fn()}
      />,
    );

    // Custom design catalog number & title appear on the spine immediately
    expect(await screen.findByText("#077")).toBeTruthy();
    expect(screen.getByText("Sample Steelbook Edition")).toBeTruthy();

    // Toggle to Cover Showcase view mode
    fireEvent.click(screen.getByRole("button", { name: /Cover Showcase/i }));
    expect(screen.getByText("DVD Case")).toBeTruthy();

    // Open inspector
    fireEvent.click(screen.getByRole("button", { name: ARCHIVED_GAME.title }));
    expect(await screen.findByText(/Custom Studio Design/i)).toBeTruthy();
    expect(screen.getByText("Custom shelf collector blurb for this release.")).toBeTruthy();

    // Click Customize & Print Box Art -> hands game and active designId to Print Studio
    fireEvent.click(screen.getByRole("button", { name: /Customize & Print Box Art/i }));
    expect(onPrintBoxArt).toHaveBeenCalledWith(ARCHIVED_GAME, "design-primary");

    // Switch to alternative saved variant
    fireEvent.click(screen.getByRole("button", { name: /Sample Jewel Edition/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_print_design_cmd",
        expect.objectContaining({
          design: expect.objectContaining({ catalogNumber: "#088" }),
        }),
      );
    });
  });

  it("PrintStudioView hydrates existing saved design and Save & Apply returns to Physical Shelf", async () => {
    const savedDesign = buildAutoDesign(ARCHIVED_GAME, "#099", "dvd_case");
    savedDesign.designId = "design-saved-9001";
    savedDesign.catalogNumber = "#099";
    savedDesign.title = "Persisted Shelf Art";

    const savedRecord: SavedPrintDesign = {
      designId: "design-saved-9001",
      gameKey: "steam:9001",
      gameTitle: ARCHIVED_GAME.title,
      templateKind: "dvd_case",
      designJson: JSON.stringify(savedDesign),
      pdfPath: null,
      previewThumbPath: null,
      createdAt: "2026-12-01T10:00:00Z",
      updatedAt: "2026-12-02T10:00:00Z",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "list_saved_print_designs_cmd") return [savedRecord];
      if (cmd === "next_catalog_number_cmd") return "#001";
      if (cmd === "default_print_output_dir_cmd") return "C:\\Prints";
      if (cmd === "resolve_single_game_metadata_cmd") {
        return {
          gameKey: "steam:9001",
          title: ARCHIVED_GAME.title,
          store: "steam",
          storeAppId: "9001",
          coverPath: null,
          heroPath: null,
          logoPath: null,
          iconPath: null,
          description: null,
          developer: "Sample Dev",
          publisher: null,
          releaseYear: "2026",
          genres: [],
          source: "local",
          coverAspect: "portrait",
          lockedByUser: false,
          galleryAssets: [],
        };
      }
      if (cmd === "save_print_design_cmd") return savedRecord;
      if (cmd === "generate_qr_matrix_cmd") return { size: 0, modules: [] };
      return null;
    });

    const onReturnToShelf = vi.fn();
    const onDesignsChanged = vi.fn();

    render(
      <PrintStudioView
        games={[ARCHIVED_GAME]}
        initialGame={ARCHIVED_GAME}
        initialDesignId="design-saved-9001"
        onReturnToShelf={onReturnToShelf}
        onDesignsChanged={onDesignsChanged}
      />,
    );

    expect(await screen.findByText(/Customizing physical shelf case for 'Persisted Shelf Art'/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Save & Apply to Physical Shelf/i }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_print_design_cmd",
        expect.objectContaining({
          design: expect.objectContaining({ designId: "design-saved-9001", catalogNumber: "#099" }),
        }),
      );
      expect(onDesignsChanged).toHaveBeenCalledTimes(1);
      expect(onReturnToShelf).toHaveBeenCalledTimes(1);
    });
  });

  it("MediaRitualOverlay uses manifest.archivePath when present instead of bare mountPath", () => {
    const device: StorageDeviceDto = {
      mountPath: "Z:\\",
      label: "EXT_USB",
      busType: "usb",
      osDriveType: "removable",
      isRemovableMedia: true,
      partitionClass: "standard_data",
      eligibility: "eligible_removable",
      eligibilityReason: "Eligible external removable storage (Usb)",
      fileSystem: "exfat",
      totalBytes: 128_000_000_000,
      freeBytes: 10_000_000_000,
      manifest: {
        archiveId: "arch-sub-1",
        gameTitle: "Nested USB Game",
        store: "steam",
        buildVersion: "1.0",
        volumeIndex: 1,
        totalVolumes: 1,
        originalSizeBytes: 50_000_000_000,
        compressedSizeBytes: 40_000_000_000,
        archivePath: "Z:\\ColdShelf\\nested-usb-game",
      },
      vault: null,
    };

    const onRestore = vi.fn();
    const onVerifyHealth = vi.fn();

    render(
      <MediaRitualOverlay
        device={device}
        soundEnabled={false}
        onRestore={onRestore}
        onVerifyHealth={onVerifyHealth}
        onDismiss={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /Restore to SSD/i }));
    expect(onRestore).toHaveBeenCalledWith("Z:\\ColdShelf\\nested-usb-game");

    fireEvent.click(screen.getByRole("button", { name: /Verify Health/i }));
    expect(onVerifyHealth).toHaveBeenCalledWith("Z:\\ColdShelf\\nested-usb-game");
  });

  it("GeneralSettings renders and toggles runInBackground switch", () => {
    const onToggleRunInBackground = vi.fn();
    render(
      <GeneralSettings
        currentLang="en"
        hideDuplicates={true}
        fuzzyDuplicateMatching={true}
        runInBackground={true}
        storePriorityOrder={DEFAULT_STORE_PRIORITY_ORDER}
        libraryHeroRotationMode="random"
        splitOverrideCount={0}
        resetNotice={null}
        onToggleHideDuplicates={vi.fn()}
        onToggleFuzzyMatching={vi.fn()}
        onToggleRunInBackground={onToggleRunInBackground}
        onLibraryHeroRotationModeChange={vi.fn()}
        onMoveStorePriority={vi.fn()}
        onResetSplitOverrides={vi.fn()}
      />,
    );

    const toggle = screen.getByRole("switch", { name: /Run in Background \(System Tray\)/i });
    expect((toggle as HTMLInputElement).checked).toBe(true);
    fireEvent.click(toggle);
    expect(onToggleRunInBackground).toHaveBeenCalledWith(false);
  });
});
