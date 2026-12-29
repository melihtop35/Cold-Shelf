import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ConsoleHudFooter } from "../components/ConsoleHudFooter";
import { GameArtworkFallback } from "../components/GameArtworkFallback";
import { GamePosterCard } from "../components/library/GamePosterCard";
import { LibraryFilterBar } from "../components/library/LibraryFilterBar";
import { PersonalLibraryFilters } from "../components/library/PersonalLibraryFilters";
import { DEFAULT_LIBRARY_FILTERS } from "../components/library/types";
import { MediaView } from "../components/MediaView";
import { ShelfView } from "../components/ShelfView";
import { StatsHeroStrip } from "../components/StatsHeroStrip";
import { TopConsoleBar } from "../components/TopConsoleBar";
import { BoxArtSvgCanvas } from "../components/print-studio/canvas/BoxArtSvgCanvas";
import { buildAutoDesign } from "../components/print-studio/templates";
import { CustomizationInspector } from "../components/print-studio/inspector/CustomizationInspector";
import { contrastRatio } from "../theme/colors";
import { THEME_PRESETS } from "../theme/presets";
import { mockIpc } from "../test/ipcMocks";
import type { GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => null),
}));

const ARCHIVED_ENTRY: UnifiedGameEntry = {
  title: "Obsidian Echoes",
  store: "amazon",
  storeAppId: "amzn-1",
  buildVersion: "1.0.0",
  installPath: "C:\\Games\\ObsidianEchoes",
  installDirName: "ObsidianEchoes",
  executableRelPath: "echoes.exe",
  sizeBytes: 185_000_000,
  platform: "windows",
  status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
  shelfArchives: [
    {
      archiveId: "arch-1",
      store: "amazon",
      storeAppId: "amzn-1",
      title: "Obsidian Echoes",
      buildVersion: "1.0.0",
      mediaLabel: "Removable USB (Preview)",
      shelfId: "S-1",
      volumeCount: 1,
      originalSizeBytes: 185_000_000,
      compressedSizeBytes: 112_000_000,
      archivePath: "/mnt/usb/echoes",
      archivedAt: "2026-12-01T12:00:00Z",
    },
  ],
  installedGame: {
    title: "Obsidian Echoes",
    store: "amazon",
    storeAppId: "amzn-1",
    buildVersion: "1.0.0",
    installPath: "C:\\Games\\ObsidianEchoes",
    installDirName: "ObsidianEchoes",
    executableRelPath: "echoes.exe",
    sizeBytes: 185_000_000,
    platform: "windows",
  },
  metadata: null,
};

const GROUPED: GroupedGameEntry = {
  groupId: "amazon:amzn-1",
  primary: ARCHIVED_ENTRY,
  copies: [ARCHIVED_ENTRY],
  storeBadges: [
    { store: "amazon", gameKey: "amazon:amzn-1", status: "installed", isPrimary: true },
  ],
  hasInstalledCopy: true,
  hasArchivedCopy: true,
};

describe("Phase 2.31 visual polish regressions", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
  });

  afterEach(() => {
    cleanup();
  });

  it("keeps WCAG AA contrast (>= 4.5:1) for navigation & footer tokens across every preset", () => {
    for (const preset of THEME_PRESETS) {
      const neutral = preset.neutral && preset.neutral !== "derived" ? preset.neutral : null;
      const surfaceBase = preset.tokens.surfaceBase;
      const surfacePlate = preset.tokens.surfacePlate;
      // Top nav & footer use zinc-200 / zinc-300 text tones over base/plate surfaces
      const inactiveTabHex = neutral ? neutral[200] : "#e4e4e7";
      const footerMetaHex = neutral ? neutral[300] : "#d4d4d8";
      expect(
        contrastRatio(inactiveTabHex, surfaceBase),
        `${preset.id} inactive tab on surfaceBase`,
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(inactiveTabHex, surfacePlate),
        `${preset.id} chip on surfacePlate`,
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(footerMetaHex, surfaceBase),
        `${preset.id} footer meta on surfaceBase`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("renders StatsHeroStrip with non-wrapping numeric values and unclipped captions", () => {
    render(
      <StatsHeroStrip
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
      />,
    );
    const savingsVal = screen.getByText("0 B");
    expect(savingsVal.className).toContain("whitespace-nowrap");
    const caption = screen.getByText(/0 B Raw -> 0 B Physical/);
    expect(caption.className).not.toContain("truncate");
  });

  it("renders compact single-line shelf badge with tooltip and unclipped size subline", () => {
    render(
      <GamePosterCard
        cardKey="amazon:amzn-1"
        group={GROUPED}
        game={ARCHIVED_ENTRY}
        focused={false}
        dynamicAmbientLighting={false}
        onHoverKey={vi.fn()}
        onSelectKey={vi.fn()}
        onOpenDetail={vi.fn()}
        onArchiveGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
      />,
    );
    const shelfBadge = screen.getByTestId("card-shelf-badge");
    expect(shelfBadge.textContent).toBe("On Shelf");
    expect(shelfBadge.getAttribute("title")).toContain("Removable USB");
    const subline = screen.getByTestId("card-subline");
    expect(subline.getAttribute("title")).toContain("Amazon Games");
    expect(subline.getAttribute("title")).toContain("MiB");
    expect(within(subline).getByText(/MiB/).className).toContain("shrink-0");
    expect(screen.getByTestId("game-artwork-fallback")).toBeInTheDocument();
  });

  it("groups PersonalLibraryFilters and Bulk edit inside LibraryFilterBar", () => {
    render(
      <LibraryFilterBar
        statusFilter="all"
        onChangeStatusFilter={vi.fn()}
        storeFilter="all"
        onChangeStoreFilter={vi.fn()}
        search=""
        onChangeSearch={vi.fn()}
        searchInputRef={{ current: null }}
        sortBy="title"
        onToggleSort={vi.fn()}
        onToggleManualForm={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        metadataSyncing={false}
        onSyncMetadata={vi.fn()}
        loading={false}
        onRefresh={vi.fn()}
        secondaryRow={
          <PersonalLibraryFilters
            filters={DEFAULT_LIBRARY_FILTERS}
            setFilters={vi.fn()}
            bulkAction={<button type="button" data-cs-part="library-bulk-btn">Bulk edit</button>}
          />
        }
      />,
    );
    const toolbar = document.querySelector('[data-cs-part="library-filters"]');
    const bulkBtn = document.querySelector('[data-cs-part="library-bulk-btn"]');
    expect(toolbar).not.toBeNull();
    expect(bulkBtn).not.toBeNull();
    expect(toolbar!.contains(bulkBtn!)).toBe(true);
    expect(screen.getByRole("checkbox", { name: "Favorite" })).toBeInTheDocument();
  });

  it("keeps TopConsoleBar prev/next hints outside the scrollable tab track", () => {
    render(
      <TopConsoleBar
        activeSection="library"
        onSelect={vi.fn()}
        eligibleDriveCount={0}
        metadataSync={{ syncing: false, completed: 0, total: 0 }}
      />,
    );
    const nav = document.querySelector('[data-cs-part="topbar-nav"]')!;
    expect(nav.className).toContain("flex-nowrap");
    expect(within(nav as HTMLElement).getByText("Q / LB")).toBeInTheDocument();
    expect(within(nav as HTMLElement).getByText("E / RB")).toBeInTheDocument();
  });

  it("renders high-contrast ConsoleHudFooter text", () => {
    render(
      <ConsoleHudFooter
        inputMode="desktop"
        hasGamepad={false}
        appInfo={{
          name: "ColdShelf",
          version: "0.75.2",
          coreVersion: "0.75.2",
          specVersion: "1.0",
          platform: "windows",
          isElevated: false,
        }}
      />,
    );
    const footer = document.querySelector('[data-cs-part="hud-footer"]')!;
    expect(footer.className).toContain("text-zinc-200");
  });

  it("builds a rich aligned 2D flat-sheet preview scene in dev mock without blank white cover", () => {
    const design = buildAutoDesign(ARCHIVED_ENTRY, "#001", "bluray_case");
    const scene = mockIpc.buildBoxArtScene(design, true, {
      includePrintMarks: true,
      targetDiscOnly: false,
      hasCoverImage: false,
      hasHeroImage: false,
      hasLogoImage: false,
      hasBackBgImage: false,
      hasSpineImage: false,
      hasDiscImage: false,
      screenshotPresence: [],
    });
    const front = scene.panels.find((p) => p.kind === "front")!;
    const coverSlot = scene.interactiveSlots.find((s) => s.slot === "cover")!;
    expect(coverSlot.rect.x).toBeCloseTo(front.rect.x, 1);
    expect(coverSlot.rect.w).toBeCloseTo(front.rect.w, 1);
    const darkRects = scene.primitives.filter(
      (p) => p.kind === "rect" && p.fill && p.fill !== "#FCFCFA" && p.w > 80 && p.h > 80,
    );
    expect(darkRects.length).toBeGreaterThanOrEqual(2);
  });

  it("renders BoxArtSvgCanvas framing readout separately from drag hint", () => {
    const design = buildAutoDesign(ARCHIVED_ENTRY, "#001", "bluray_case");
    render(
      <BoxArtSvgCanvas
        design={design}
        activeSlot="cover"
        onSelectSlot={vi.fn()}
        coverUrl={null}
        heroUrl={null}
        logoUrl={null}
        backBgUrl={null}
        spineUrl={null}
        discUrl={null}
        screenshotUrls={[null, null, null]}
        isLandscapeCover={false}
        qrMatrix={null}
        canUndo={false}
        canRedo={false}
        onUndo={vi.fn()}
        onRedo={vi.fn()}
        onChangeDesign={vi.fn()}
        onOpenGalleryForSlot={vi.fn()}
        onUploadImageToSlot={vi.fn()}
      />,
    );
    const status = screen.getByTestId("canvas-framing-status");
    expect(status.className).toContain("shrink-0");
    expect(status.className).toContain("whitespace-nowrap");
  });

  it("syncs CustomizationInspector max height prop via CSS variable", () => {
    const design = buildAutoDesign(ARCHIVED_ENTRY, "#001", "bluray_case");
    const { container } = render(
      <CustomizationInspector
        maxHeightPx={640}
        design={design}
        activeTab="style"
        onChangeTab={vi.fn()}
        activeSlot="cover"
        onSelectSlot={vi.fn()}
        slotUrls={{}}
        galleryAssets={[]}
        galleryLoading={false}
        onRefreshGallery={vi.fn()}
        onPickGalleryAsset={vi.fn()}
        onImportImageUrl={vi.fn()}
        onUploadImageToSlot={vi.fn()}
        onApplyToDigitalShelf={vi.fn()}
        onChangeDesign={vi.fn()}
        onSelectPaletteMode={vi.fn()}
        onAutoDesignReset={vi.fn()}
      />,
    );
    const aside = container.querySelector("aside")!;
    expect(aside.getAttribute("style")).toContain("--studio-col-h: 640px");
  });

  it("renders rich empty ShelfView state and MediaView guidance panel", () => {
    const { unmount } = render(
      <ShelfView
        games={[]}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onInspectMediaPath={vi.fn()}
      />,
    );
    expect(screen.getByTestId("shelf-empty-state")).toBeInTheDocument();
    expect(screen.getByText("1. Select a Game")).toBeInTheDocument();
    unmount();

    render(
      <MediaView
        devices={[]}
        installedGames={[]}
        defaultCompressionLevel={6}
        onRefresh={vi.fn()}
        onRestorePath={vi.fn()}
      />,
    );
    expect(screen.getByTestId("media-inspect-label")).toBeInTheDocument();
    expect(screen.getByTestId("media-guidance-panel")).toBeInTheDocument();
  });

  it("omits duplicated title inside GameArtworkFallback for console variants", () => {
    const { rerender } = render(
      <GameArtworkFallback title="Cyber Arena" store="steam" variant="console-slider" />,
    );
    expect(screen.queryByText("Cyber Arena")).not.toBeInTheDocument();

    rerender(
      <GameArtworkFallback title="Cyber Arena" store="steam" variant="poster" />,
    );
    expect(screen.getByText("Cyber Arena")).toBeInTheDocument();
  });
});
