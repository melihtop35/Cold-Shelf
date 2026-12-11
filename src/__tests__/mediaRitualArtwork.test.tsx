import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

import { MediaRitualOverlay } from "../components/MediaRitualOverlay";
import { buildAutoDesign } from "../components/print-studio/templates";
import type {
  SavedPrintDesign,
  StorageDeviceDto,
  UnifiedGameEntry,
} from "../types/ipc";
import { clearArtworkCache } from "../utils/artworkCache";
import { computeVaultCollageLayout } from "../utils/ritualArtwork";

function makeUnifiedGame(overrides: Partial<UnifiedGameEntry> & { title: string; storeAppId: string }): UnifiedGameEntry {
  const { title, storeAppId, ...rest } = overrides;
  return {
    title,
    store: "manual",
    storeAppId,
    buildVersion: "1.0",
    installPath: null,
    installDirName: null,
    executableRelPath: null,
    sizeBytes: 10_000_000_000,
    platform: "windows",
    status: {
      installed: false,
      archivedOnShelf: true,
      ownedCloudOnly: false,
    },
    installedGame: null,
    metadata: null,
    shelfArchives: [],
    ...rest,
  };
}

function makeBaseDevice(overrides: Partial<StorageDeviceDto>): StorageDeviceDto {
  return {
    mountPath: "F:\\",
    label: "Ventoy",
    fileSystem: "exFAT",
    busType: "usb",
    osDriveType: "removable",
    isRemovableMedia: true,
    partitionClass: "standard_data",
    freeBytes: 20_000_000_000,
    totalBytes: 128_000_000_000,
    eligibility: "eligible_removable",
    eligibilityReason: "Eligible external removable storage (Usb)",
    manifest: null,
    manifests: [],
    vault: null,
    ...overrides,
  };
}

describe("MediaRitualOverlay Physical Shelf cover & bundle collage rendering", () => {
  beforeEach(async () => {
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue(null);
    clearArtworkCache();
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

  it("computeVaultCollageLayout produces exact non-empty grid coverage for 1..12 tiles", () => {
    for (let count = 1; count <= 12; count += 1) {
      const layout = computeVaultCollageLayout(count);
      expect(layout.firstColSpan).toBeGreaterThanOrEqual(1);
      expect(layout.firstRowSpan).toBeGreaterThanOrEqual(1);
      expect(layout.firstColSpan).toBeLessThanOrEqual(layout.cols);
      expect(layout.firstRowSpan).toBeLessThanOrEqual(layout.rows);
      const occupiedCells = count + (layout.firstColSpan * layout.firstRowSpan - 1);
      expect(occupiedCells).toBe(layout.cols * layout.rows);
    }
  });

  it("renders saved Physical Shelf BoxArtDesign cover, logo, and catalog badge for single-game media", async () => {
    const game = makeUnifiedGame({
      title: "WWE 2K25",
      store: "manual",
      storeAppId: "manual-wwe-2k25",
      shelfArchives: [
        {
          archiveId: "arch-wwe-2k25",
          store: "manual",
          storeAppId: "manual-wwe-2k25",
          title: "WWE 2K25",
          buildVersion: "1.0",
          mediaLabel: "Ventoy",
          shelfId: "SHELF-1",
          volumeCount: 1,
          originalSizeBytes: 102_000_000_000,
          compressedSizeBytes: 102_000_000_000,
          archivePath: "F:\\ColdShelf\\wwe-2k25\\wwe-2k25",
          archivedAt: "2026-12-03T10:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });

    const design = buildAutoDesign(game, "#002", "bluray_case");
    design.designId = "design-wwe-002";
    design.catalogNumber = "#002";
    design.casePlasticColor = "#1d4ed8";
    design.coverImagePath = "C:\\cache\\wwe-cover.png";
    design.logoImagePath = "C:\\cache\\wwe-logo.png";
    design.showLogo = true;
    design.showCatalogNumber = true;

    const savedDesign: SavedPrintDesign = {
      designId: "design-wwe-002",
      gameKey: "manual:manual-wwe-2k25",
      gameTitle: "WWE 2K25",
      templateKind: "bluray_case",
      designJson: JSON.stringify(design),
      pdfPath: null,
      previewThumbPath: null,
      createdAt: "2026-12-03T10:00:00Z",
      updatedAt: "2026-12-03T10:05:00Z",
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "list_saved_print_designs_cmd") return [savedDesign];
      if (cmd === "read_local_image_data_url_cmd") {
        if (args?.path === "C:\\cache\\wwe-cover.png") return "data:image/png;base64,COVER_WWE";
        if (args?.path === "C:\\cache\\wwe-logo.png") return "data:image/png;base64,LOGO_WWE";
      }
      return null;
    });

    const device = makeBaseDevice({
      manifest: {
        archiveId: "arch-wwe-2k25",
        gameTitle: "WWE 2K25",
        store: "manual",
        buildVersion: "1.0",
        volumeIndex: 1,
        totalVolumes: 1,
        originalSizeBytes: 102_000_000_000,
        compressedSizeBytes: 102_000_000_000,
        archivePath: "F:\\ColdShelf\\wwe-2k25\\wwe-2k25",
      },
    });

    render(
      <MediaRitualOverlay
        device={device}
        games={[game]}
        soundEnabled={false}
        onRestore={vi.fn()}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    const coverImg = (await screen.findByTestId("ritual-single-cover")) as HTMLImageElement;
    expect(coverImg.src).toContain("COVER_WWE");

    const logoImg = (await screen.findByTestId("ritual-single-logo")) as HTMLImageElement;
    expect(logoImg.src).toContain("LOGO_WWE");

    expect(screen.getByText("#002")).toBeTruthy();
  });

  it("falls back to game metadata coverPath for single-game media without a saved custom design", async () => {
    const game = makeUnifiedGame({
      title: "Portal 2",
      store: "steam",
      storeAppId: "620",
      metadata: {
        gameKey: "steam:620",
        title: "Portal 2",
        description: null,
        developer: null,
        publisher: null,
        releaseYear: "2011",
        genres: [],
        coverPath: "C:\\cache\\portal2-cover.jpg",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "steam",
        userLocked: false,
        schemaVersion: 2,
        updatedAt: "2026-12-01T10:00:00Z",
      },
      shelfArchives: [
        {
          archiveId: "arch-portal-2",
          store: "steam",
          storeAppId: "620",
          title: "Portal 2",
          buildVersion: "142",
          mediaLabel: "Ventoy",
          shelfId: null,
          volumeCount: 1,
          originalSizeBytes: 12_000_000_000,
          compressedSizeBytes: 7_500_000_000,
          archivePath: "F:\\ColdShelf\\portal-2",
          archivedAt: "2026-12-01T10:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "list_saved_print_designs_cmd") return [];
      if (cmd === "read_local_image_data_url_cmd" && args?.path === "C:\\cache\\portal2-cover.jpg") {
        return "data:image/jpeg;base64,PORTAL2_META";
      }
      return null;
    });

    const device = makeBaseDevice({
      manifest: {
        archiveId: "arch-portal-2",
        gameTitle: "Portal 2",
        store: "steam",
        buildVersion: "142",
        volumeIndex: 1,
        totalVolumes: 1,
        originalSizeBytes: 12_000_000_000,
        compressedSizeBytes: 7_500_000_000,
        archivePath: "F:\\ColdShelf\\portal-2",
      },
    });

    render(
      <MediaRitualOverlay
        device={device}
        games={[game]}
        soundEnabled={false}
        onRestore={vi.fn()}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    const coverImg = (await screen.findByTestId("ritual-single-cover")) as HTMLImageElement;
    expect(coverImg.src).toContain("PORTAL2_META");
  });

  it("renders a combined collage of all available covers for multi-game bundles and updates active tile highlight", async () => {
    const gameA = makeUnifiedGame({
      title: "Portal 2",
      store: "steam",
      storeAppId: "620",
      metadata: {
        gameKey: "steam:620",
        title: "Portal 2",
        description: null,
        developer: null,
        publisher: null,
        releaseYear: "2011",
        genres: [],
        coverPath: "C:\\cache\\p2.jpg",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "steam",
        userLocked: false,
        schemaVersion: 2,
        updatedAt: "2026-12-01T10:00:00Z",
      },
    });
    const gameB = makeUnifiedGame({
      title: "WWE 2K25",
      store: "manual",
      storeAppId: "manual-wwe-2k25",
    });
    const gameC = makeUnifiedGame({
      title: "Hades",
      store: "epic",
      storeAppId: "hades-epic",
      metadata: {
        gameKey: "epic:hades-epic",
        title: "Hades",
        description: null,
        developer: null,
        publisher: null,
        releaseYear: "2020",
        genres: [],
        coverPath: "C:\\cache\\hades.png",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "epic",
        userLocked: false,
        schemaVersion: 2,
        updatedAt: "2026-12-01T10:00:00Z",
      },
    });

    const designB = buildAutoDesign(gameB, "#010", "bluray_case");
    designB.designId = "design-wwe-bundle";
    designB.coverImagePath = "C:\\cache\\wwe-custom.png";
    const savedB: SavedPrintDesign = {
      designId: "design-wwe-bundle",
      gameKey: "manual:manual-wwe-2k25",
      gameTitle: "WWE 2K25",
      templateKind: "bluray_case",
      designJson: JSON.stringify(designB),
      pdfPath: null,
      previewThumbPath: null,
      createdAt: "2026-12-01T10:00:00Z",
      updatedAt: "2026-12-02T10:00:00Z",
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "list_saved_print_designs_cmd") return [savedB];
      if (cmd === "read_local_image_data_url_cmd") {
        if (args?.path === "C:\\cache\\p2.jpg") return "data:image/jpeg;base64,P2_IMG";
        if (args?.path === "C:\\cache\\wwe-custom.png") return "data:image/png;base64,WWE_IMG";
        if (args?.path === "C:\\cache\\hades.png") return "data:image/png;base64,HADES_IMG";
      }
      return null;
    });

    const vaultDevice = makeBaseDevice({
      vault: {
        vaultId: "vault-1",
        vaultLabel: "Action Bundle",
        rootPath: "F:\\ColdShelfVault",
        gameCount: 3,
        totalOriginalBytes: 50_000_000_000,
        totalCompressedBytes: 30_000_000_000,
        games: [
          {
            archiveId: "a1",
            title: "Portal 2",
            store: "steam",
            storeAppId: "620",
            buildVersion: "1",
            relDir: "games/portal-2",
            fullPath: "F:\\ColdShelfVault\\games\\portal-2",
            originalSizeBytes: 12_000_000_000,
            compressedSizeBytes: 7_500_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
          {
            archiveId: "a2",
            title: "WWE 2K25",
            store: "manual",
            storeAppId: "manual-wwe-2k25",
            buildVersion: "1",
            relDir: "games/wwe-2k25",
            fullPath: "F:\\ColdShelfVault\\games\\wwe-2k25",
            originalSizeBytes: 28_000_000_000,
            compressedSizeBytes: 16_500_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
          {
            archiveId: "a3",
            title: "Hades",
            store: "epic",
            storeAppId: "hades-epic",
            buildVersion: "1",
            relDir: "games/hades",
            fullPath: "F:\\ColdShelfVault\\games\\hades",
            originalSizeBytes: 10_000_000_000,
            compressedSizeBytes: 6_000_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
        ],
      },
    });

    render(
      <MediaRitualOverlay
        device={vaultDevice}
        games={[gameA, gameB, gameC]}
        soundEnabled={false}
        onRestore={vi.fn()}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    const collage = await screen.findByTestId("ritual-vault-collage");
    await waitFor(() => {
      const imgs = within(collage).getAllByRole("img") as HTMLImageElement[];
      expect(imgs).toHaveLength(3);
      expect(imgs.map((img) => img.alt)).toEqual(["Portal 2", "WWE 2K25", "Hades"]);
    });

    const getTiles = () => Array.from(collage.children) as HTMLElement[];
    expect(getTiles()[0].getAttribute("data-selected")).toBe("true");
    expect(getTiles()[1].getAttribute("data-selected")).toBe("false");

    fireEvent.click(screen.getByRole("button", { name: /WWE 2K25/i }));
    await waitFor(() => {
      expect(getTiles()[0].getAttribute("data-selected")).toBe("false");
      expect(getTiles()[1].getAttribute("data-selected")).toBe("true");
    });
  });

  it("renders partial bundle covers without broken slots and falls back when 0 games have artwork", async () => {
    const game1 = makeUnifiedGame({
      title: "Portal 2",
      store: "steam",
      storeAppId: "620",
      metadata: {
        gameKey: "steam:620",
        title: "Portal 2",
        description: null,
        developer: null,
        publisher: null,
        releaseYear: "2011",
        genres: [],
        coverPath: "C:\\cache\\p2.jpg",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "steam",
        userLocked: false,
        schemaVersion: 2,
        updatedAt: "2026-12-01T10:00:00Z",
      },
    });
    const game2 = makeUnifiedGame({
      title: "No Art Game",
      store: "manual",
      storeAppId: "manual-no-art",
    });
    const game3 = makeUnifiedGame({
      title: "Hades",
      store: "epic",
      storeAppId: "hades-epic",
      metadata: {
        gameKey: "epic:hades-epic",
        title: "Hades",
        description: null,
        developer: null,
        publisher: null,
        releaseYear: "2020",
        genres: [],
        coverPath: "C:\\cache\\hades.png",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "epic",
        userLocked: false,
        schemaVersion: 2,
        updatedAt: "2026-12-01T10:00:00Z",
      },
    });

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "list_saved_print_designs_cmd") return [];
      if (cmd === "read_local_image_data_url_cmd") {
        if (args?.path === "C:\\cache\\p2.jpg") return "data:image/jpeg;base64,P2_IMG";
        if (args?.path === "C:\\cache\\hades.png") return "data:image/png;base64,HADES_IMG";
      }
      return null;
    });

    const partialDevice = makeBaseDevice({
      vault: {
        vaultId: "vault-partial",
        vaultLabel: "Partial Bundle",
        rootPath: "F:\\ColdShelfVault",
        gameCount: 3,
        totalOriginalBytes: 30_000_000_000,
        totalCompressedBytes: 18_000_000_000,
        games: [
          {
            archiveId: "p1",
            title: "Portal 2",
            store: "steam",
            storeAppId: "620",
            buildVersion: "1",
            relDir: "games/portal-2",
            fullPath: "F:\\ColdShelfVault\\games\\portal-2",
            originalSizeBytes: 10_000_000_000,
            compressedSizeBytes: 6_000_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
          {
            archiveId: "p2",
            title: "No Art Game",
            store: "manual",
            storeAppId: "manual-no-art",
            buildVersion: "1",
            relDir: "games/no-art",
            fullPath: "F:\\ColdShelfVault\\games\\no-art",
            originalSizeBytes: 10_000_000_000,
            compressedSizeBytes: 6_000_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
          {
            archiveId: "p3",
            title: "Hades",
            store: "epic",
            storeAppId: "hades-epic",
            buildVersion: "1",
            relDir: "games/hades",
            fullPath: "F:\\ColdShelfVault\\games\\hades",
            originalSizeBytes: 10_000_000_000,
            compressedSizeBytes: 6_000_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
        ],
      },
    });

    const { rerender } = render(
      <MediaRitualOverlay
        device={partialDevice}
        games={[game1, game2, game3]}
        soundEnabled={false}
        onRestore={vi.fn()}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    const collage = await screen.findByTestId("ritual-vault-collage");
    const imgs = within(collage).getAllByRole("img") as HTMLImageElement[];
    expect(imgs).toHaveLength(2);
    expect(imgs.map((img) => img.alt)).toEqual(["Portal 2", "Hades"]);

    // 0 games with artwork -> falls back cleanly without collage
    const noArtDevice = makeBaseDevice({
      mountPath: "G:\\",
      vault: {
        vaultId: "vault-empty-art",
        vaultLabel: "No Art Bundle",
        rootPath: "G:\\ColdShelfVault",
        gameCount: 1,
        totalOriginalBytes: 10_000_000_000,
        totalCompressedBytes: 6_000_000_000,
        games: [
          {
            archiveId: "p2",
            title: "No Art Game",
            store: "manual",
            storeAppId: "manual-no-art",
            buildVersion: "1",
            relDir: "games/no-art",
            fullPath: "G:\\ColdShelfVault\\games\\no-art",
            originalSizeBytes: 10_000_000_000,
            compressedSizeBytes: 6_000_000_000,
            archivedAt: "2026-12-01T10:00:00Z",
          },
        ],
      },
    });

    rerender(
      <MediaRitualOverlay
        device={noArtDevice}
        games={[game2]}
        soundEnabled={false}
        onRestore={vi.fn()}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    await waitFor(() => {
      expect(screen.queryByTestId("ritual-vault-collage")).toBeNull();
    });
    expect(screen.getAllByText("No Art Bundle").length).toBeGreaterThanOrEqual(1);
  });

  it("renders combined unique-cover collage grid and selectable store copies for multi-archive standalone media", async () => {
    const epic20xx = makeUnifiedGame({
      title: "20XX",
      store: "epic",
      storeAppId: "94476",
      metadata: {
        gameKey: "epic:94476",
        title: "20XX",
        description: null,
        releaseYear: "2017",
        developer: null,
        publisher: null,
        genres: [],
        coverPath: "C:\\cache\\20xx_cover.jpg",
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "steam",
        matchConfidence: 1,
        userLocked: false,
        schemaVersion: 3,
        updatedAt: "2026-12-01T00:00:00Z",
      },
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
          archivePath: "E:\\ColdShelf\\20xx",
          archivedAt: "2026-12-01T10:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });

    const steamNinja = makeUnifiedGame({
      title: "10 Second Ninja X",
      store: "steam",
      storeAppId: "435790",
      metadata: {
        ...epic20xx.metadata!,
        title: "10 Second Ninja X",
        coverPath: "C:\\cache\\ninja_cover.jpg",
      },
      shelfArchives: [
        {
          archiveId: "arch-ninja-steam",
          store: "steam",
          storeAppId: "435790",
          title: "10 Second Ninja X",
          buildVersion: "1.0",
          mediaLabel: "USB_32GB",
          shelfId: null,
          volumeCount: 1,
          originalSizeBytes: 322_000_000,
          compressedSizeBytes: 239_000_000,
          archivePath: "E:\\ColdShelf\\steam\\10-second-ninja-x",
          archivedAt: "2026-12-11T10:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });

    const amazonNinja = makeUnifiedGame({
      title: "10 Second Ninja X",
      store: "amazon",
      storeAppId: "amzn1.adg.product.a8748d85",
      metadata: {
        ...steamNinja.metadata!,
      },
      shelfArchives: [
        {
          archiveId: "arch-ninja-amazon",
          store: "amazon",
          storeAppId: "amzn1.adg.product.a8748d85",
          title: "10 Second Ninja X",
          buildVersion: "1.0",
          mediaLabel: "USB_32GB",
          shelfId: null,
          volumeCount: 1,
          originalSizeBytes: 425_000_000,
          compressedSizeBytes: 340_000_000,
          archivePath: "E:\\ColdShelf\\amazon\\10-second-ninja-x",
          archivedAt: "2026-12-11T11:00:00Z",
          vaultId: null,
          vaultLabel: null,
        },
      ],
    });

    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "list_saved_print_designs_cmd") return [];
      if (cmd === "read_local_image_data_url_cmd") {
        const p = (args as { path: string }).path;
        if (p.includes("20xx")) return "data:image/png;base64,MjBYWA==";
        if (p.includes("ninja")) return "data:image/png;base64,TklOSkE=";
      }
      return null;
    });

    const multiDevice = makeBaseDevice({
      mountPath: "E:\\",
      label: "USB_32GB",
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
    });

    const onRestore = vi.fn();
    render(
      <MediaRitualOverlay
        device={multiDevice}
        games={[epic20xx, amazonNinja, steamNinja]}
        soundEnabled={false}
        onRestore={onRestore}
        onVerifyHealth={vi.fn()}
        onDismiss={vi.fn()}
      />,
    );

    const collage = await screen.findByTestId("ritual-vault-collage");
    const imgs = within(collage).getAllByRole("img") as HTMLImageElement[];
    expect(imgs).toHaveLength(2);
    expect(imgs.map((img) => img.alt)).toEqual(["20XX", "10 Second Ninja X"]);

    // Switching to Steam copy highlights the 10 Second Ninja X tile and targets the Steam archive path
    fireEvent.click(screen.getByRole("button", { name: /10 Second Ninja X.*Steam/i }));
    expect(imgs[1].parentElement?.getAttribute("data-selected")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: /Restore Selected Game/i }));
    expect(onRestore).toHaveBeenCalledWith("E:\\ColdShelf\\steam\\10-second-ninja-x");
  });
});
