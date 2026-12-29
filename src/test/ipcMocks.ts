import { DEFAULT_APPEARANCE } from "../theme/presets";
import { version } from "../../package.json";
import {
  PHYSICAL_SPECS,
  type AppInfo,
  type AppSettings,
  type ArchiveManifest,
  type ArtworkBundle,
  type ArtworkSlot,
  type BestFitRecommendation,
  type BoxArtDesign,
  type BoxArtExportRequest,
  type BoxArtExportResult,
  type BoxArtPalette,
  type BoxArtScene,
  type CachedMediaAssetDto,
  type CatalogStats,
  type DeleteShelfArchiveResult,
  type EmulatorGameLaunchOverride,
  type EmulatorPreset,
  type EmulatorProfile,
  type EmulatorProfileScanPreview,
  type ExtraPreviewDto,
  type GameActionLaunchResult,
  type GameEntry,
  type GameLaunchAction,
  type GamepadStatePayload,
  type GameRichMetadata,
  type GroupedGameEntry,
  type JobStartedDto,
  type LaunchRestoreIntent,
  type LinkedAccountInfo,
  type LocalActivityTrackingConfig,
  type LocalActivityTrackingStatus,
  type ManualGameSpec,
  type MetadataSearchCandidate,
  type OAuthConfigUrls,
  PersonalGameCopy,
  PersonalGameData,
  PersonalGamePatch,
  PersonalGameRevision,
  type PhysicalSpecsCatalog,
  type PrintCaseRequest,
  type PrintCaseResult,
  type QrMatrixDto,
  type ResolvedEmulatorLaunch,
  type ResolvedGameLaunchAction,
  type RestoreTargetSuggestion,
  type SavedPrintDesign,
  type SceneBuildOptions,
  type ScenePrimitive,
  type ShelfHealthReport,
  type ShelfRepairReport,
  type StagedExtraItemDto,
  type StlExportRequest,
  type StlExportResult,
  type StorageDeviceDto,
  type StoreKind,
  type StudioSnapshotResult,
  type SyncBackPlan,
  type SyncBackResult,
  type ThemePackageRuntimePayload,
  type UnifiedGameEntry,
  type VaultBundlePlan,
  type VaultSummary,
  type VerifyReport,
} from "../types/generated/ipc-types";
import { papercraftLayout } from "../components/print-studio/papercraftLayout";

function mockPapercraftScene(design: BoxArtDesign, includePrintMarks: boolean): BoxArtScene {
  const layout = papercraftLayout(design);
  const { panelWidth: pw, panelHeight: ph, spine, flapSpine } = layout;
  const x = (297 - layout.width) / 2;
  const y = (210 - layout.height) / 2;
  const bodyY = y + flapSpine + 12;
  const spineX = x + pw;
  const frontX = spineX + spine;
  const returnX = frontX + pw;
  const tabX = returnX + flapSpine;
  const tabY = bodyY + (ph - 32) / 2;
  const back = { x, y: bodyY, w: pw, h: ph };
  const front = { x: frontX, y: bodyY, w: pw, h: ph };
  const primitives: ScenePrimitive[] = [
    { kind: "rect", x: 0, y: 0, w: 297, h: 210, fill: "#FCFCFA", fillOpacity: 1, stroke: null, strokeWidth: 0, strokeOpacity: 0 },
    ...[back, front].map((r): ScenePrimitive => ({
      kind: "rect", ...r, fill: design.palette.surface, fillOpacity: 1,
      stroke: null, strokeWidth: 0, strokeOpacity: 0,
    })),
    { kind: "text_line", x: frontX + pw / 2, y: bodyY + ph / 2, text: design.title,
      fontRole: "body_bold", sizeMm: 4, color: design.palette.textPrimary, opacity: 1,
      align: "center", rotationDeg: 0 },
  ];
  const line = (x1: number, y1: number, x2: number, y2: number, dashed = false) => {
    const common = { x1, y1, x2, y2, stroke: dashed ? "#C46A00" : "#323844", strokeWidth: 0.25, opacity: 1 };
    primitives.push(dashed
      ? { kind: "dashed_line", ...common, dashMm: 1.5, gapMm: 1 }
      : { kind: "line", ...common });
  };
  if (includePrintMarks) {
    const bottom = bodyY + ph;
    const segments = [
      [x, bodyY, x, y], [x, y, x + pw, y], [x + pw, y, x + pw, bodyY],
      [x + pw, bodyY, returnX, bodyY], [returnX, bodyY, returnX, tabY],
      [returnX, tabY, tabX, tabY], [tabX, tabY, tabX + 8, tabY + 2],
      [tabX + 8, tabY + 2, tabX + 8, tabY + 30],
      [tabX + 8, tabY + 30, tabX, tabY + 32], [tabX, tabY + 32, returnX, tabY + 32],
      [returnX, tabY + 32, returnX, bottom], [returnX, bottom, x + pw, bottom],
      [x + pw, bottom, x + pw, y + layout.height], [x + pw, y + layout.height, x, y + layout.height],
      [x, y + layout.height, x, bottom], [x, bottom, x, bodyY],
      [x + 5, tabY + 1, x + 5, tabY + 31],
    ];
    for (const [x1, y1, x2, y2] of segments) line(x1, y1, x2, y2);
    for (const fx of [spineX, frontX]) line(fx, bodyY, fx, bottom, true);
    for (const fx of [returnX, tabX]) line(fx, tabY, fx, tabY + 32, true);
    for (const fy of [bodyY - flapSpine, bodyY, bottom, bottom + flapSpine]) line(x, fy, x + pw, fy, true);
    if (design.mediaHolder !== "optical_disc") {
      const mh = PHYSICAL_SPECS.mediaHolder;
      const mediaWidth = design.mediaHolder === "micro_sd"
        ? mh.microSdCardWMm + (design.microSdBackupSlot ? 2 * mh.papercraftMicroSdDualOffsetMm : 0)
        : design.mediaHolder === "full_sd"
          ? mh.fullSdCardWMm
          : Math.max(mh.usbWidthMinMm, Math.min(mh.usbWidthMaxMm, design.usbCradle.bodyWidthMm));
      const mediaDepth = spine - 2 * design.cardstockThicknessMm - 1;
      const side = mediaDepth + design.cardstockThicknessMm;
      const span = mediaWidth + 1;
      const bandY = bodyY - 10;
      const length = span + side * 2 + 12;
      primitives.push({ kind: "rect", x: frontX, y: bandY, w: length, h: 8, fill: null, fillOpacity: 0,
        stroke: "#323844", strokeWidth: 0.25, strokeOpacity: 1 });
      for (const offset of [6, 6 + side, 6 + side + span, 6 + side * 2 + span]) {
        line(frontX + offset, bandY, frontX + offset, bandY + 8, true);
      }
    }
  }
  return {
    template: design.template, widthMm: 297, heightMm: 210, bleedMm: 0, includePrintMarks,
    panels: [
      { id: "back", kind: "back", rect: back },
      { id: "front", kind: "front", rect: front },
      { id: "spine", kind: "spine", rect: { x: spineX, y: bodyY, w: spine, h: ph } },
      { id: "tray", kind: "tray", rect: back },
    ],
    interactiveSlots: [{ id: "preview-cover-slot", slot: "cover", rect: front }],
    primitives,
  };
}

const DEFAULT_PRIORITY_ORDER: StoreKind[] = [
  "gog",
  "steam",
  "epic",
  "amazon",
  "ea",
  "ubisoft",
  "xbox",
  "playstation",
  "manual",
];

function buildMockWrapScene(
  design: BoxArtDesign,
  includePrintMarks: boolean,
  options?: SceneBuildOptions | null,
): BoxArtScene {
  const geom =
    design.template === "dvd_case"
      ? PHYSICAL_SPECS.templates.dvdCase
      : design.template === "cd_jewel"
        ? PHYSICAL_SPECS.templates.cdJewel
        : design.template === "game_card"
          ? PHYSICAL_SPECS.templates.gameCard
          : design.template === "papercraft_insert"
            ? PHYSICAL_SPECS.templates.papercraftInsert
            : design.template === "sticker_sheet"
              ? PHYSICAL_SPECS.templates.stickerSheet
              : PHYSICAL_SPECS.templates.blurayCase;
  const isDisc = Boolean(options?.targetDiscOnly);
  const w = isDisc ? PHYSICAL_SPECS.mediaHolder.discDiameterMm : geom.pageWidthMm;
  const h = isDisc ? PHYSICAL_SPECS.mediaHolder.discDiameterMm : geom.pageHeightMm;
  const ox = isDisc ? 0 : geom.originXMm;
  const oy = isDisc ? 0 : geom.originYMm;
  const trimH = isDisc ? h : geom.trimHeightMm;
  const backW = isDisc ? 0 : geom.backWidthMm;
  const spineW = isDisc ? 0 : geom.spineWidthMm;
  const frontW = isDisc ? w : geom.frontWidthMm;
  const bleed = isDisc ? 0 : geom.bleedMm;
  const pal = design.palette;
  const backRect = { x: ox, y: oy, w: backW, h: trimH };
  const spineRect = { x: ox + backW, y: oy, w: spineW, h: trimH };
  const frontRect = { x: ox + backW + spineW, y: oy, w: frontW, h: trimH };
  const u = Math.min(1, Math.max(0.48, Math.min(frontW / 129.5, trimH / 161.0)));
  const pad = Math.max(3.2, 5.0 * u);
  const headerH =
    !isDisc && design.frontStyle === "header_band" ? Math.max(7.0, 11.5 * u) : 0;
  const artRect = {
    x: frontRect.x,
    y: frontRect.y + headerH,
    w: frontRect.w,
    h: Math.max(20, frontRect.h - headerH),
  };

  const primitives: ScenePrimitive[] = [];
  const fillRect = (
    r: { x: number; y: number; w: number; h: number },
    fill: string,
    fillOpacity = 1,
  ) =>
    primitives.push({
      kind: "rect",
      x: r.x,
      y: r.y,
      w: r.w,
      h: r.h,
      fill,
      fillOpacity,
      stroke: null,
      strokeWidth: 0,
      strokeOpacity: 0,
    });
  const strokeRect = (
    r: { x: number; y: number; w: number; h: number },
    stroke: string,
    strokeWidth: number,
    strokeOpacity = 1,
  ) =>
    primitives.push({
      kind: "rect",
      x: r.x,
      y: r.y,
      w: r.w,
      h: r.h,
      fill: null,
      fillOpacity: 0,
      stroke,
      strokeWidth,
      strokeOpacity,
    });

  // Page background
  fillRect(
    { x: 0, y: 0, w, h },
    includePrintMarks ? "#FCFCFA" : pal.surface,
    1,
  );

  if (isDisc) {
    primitives.push({
      kind: "circle",
      cx: w * 0.5,
      cy: h * 0.5,
      r: w * 0.49,
      fill: pal.surface,
      fillOpacity: 1,
      stroke: pal.accent,
      strokeWidth: 0.4,
      strokeOpacity: 0.85,
    });
    primitives.push({
      kind: "text_line",
      x: w * 0.5,
      y: h * 0.34,
      text: design.title,
      fontRole: "body_bold",
      sizeMm: 4.5,
      color: pal.textPrimary,
      opacity: 1,
      align: "center",
      rotationDeg: 0,
    });
    return {
      template: design.template,
      widthMm: w,
      heightMm: h,
      bleedMm: 0,
      includePrintMarks,
      panels: [{ id: "disc", kind: "disc", rect: { x: 0, y: 0, w, h } }],
      interactiveSlots: [{ id: "preview-disc-slot", slot: "disc", rect: { x: 0, y: 0, w, h } }],
      primitives,
    };
  }

  // Full bleed background under wrap panels
  if (bleed > 0) {
    fillRect(
      {
        x: ox - bleed,
        y: oy - bleed,
        w: backW + spineW + frontW + bleed * 2,
        h: trimH + bleed * 2,
      },
      pal.surface,
      1,
    );
  }

  // Back panel
  if (backW > 0) {
    fillRect(backRect, pal.surface, 1);
    fillRect({ x: backRect.x, y: backRect.y, w: backRect.w, h: 1.4 }, pal.accent, 0.9);
    const boxW = Math.max(12, backRect.w - pad * 2);
    fillRect(
      { x: backRect.x + pad, y: backRect.y + pad + 4, w: boxW, h: Math.min(44, backRect.h * 0.28) },
      pal.surfaceAlt,
      0.92,
    );
    strokeRect(
      { x: backRect.x + pad, y: backRect.y + pad + 4, w: boxW, h: Math.min(44, backRect.h * 0.28) },
      pal.accent,
      0.28,
      0.45,
    );
    primitives.push({
      kind: "text_line",
      x: backRect.x + pad + 2.5,
      y: backRect.y + pad + 11,
      text: design.title,
      fontRole: "body_bold",
      sizeMm: Math.max(2.6, 3.8 * u),
      color: pal.textPrimary,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
    primitives.push({
      kind: "text_line",
      x: backRect.x + pad + 2.5,
      y: backRect.y + pad + 16.5,
      text: (design.description || "ColdShelf Physical Archive Edition").slice(0, 44),
      fontRole: "body_regular",
      sizeMm: Math.max(1.8, 2.3 * u),
      color: pal.textMuted,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
    // Back telemetry footer plate
    const barH = Math.max(12, backRect.h * 0.13);
    fillRect(
      { x: backRect.x + pad, y: backRect.y + backRect.h - pad - barH, w: boxW, h: barH },
      pal.surfaceAlt,
      0.95,
    );
    primitives.push({
      kind: "text_line",
      x: backRect.x + pad + 2.5,
      y: backRect.y + backRect.h - pad - barH * 0.42,
      text: `COLDSHELF · ${design.catalogNumber}`,
      fontRole: "mono",
      sizeMm: Math.max(1.8, 2.2 * u),
      color: pal.accent,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
  }

  // Spine panel
  if (spineW > 0) {
    fillRect(spineRect, pal.surfaceAlt, 1);
    fillRect({ x: spineRect.x, y: spineRect.y, w: spineRect.w, h: 2.2 }, pal.accent, 1);
    primitives.push({
      kind: "text_line",
      x: spineRect.x + spineRect.w * 0.5,
      y: spineRect.y + 7.5,
      text: "CS",
      fontRole: "mono",
      sizeMm: spineW < 10 ? 1.6 : 2.1,
      color: pal.accent,
      opacity: 1,
      align: "center",
      rotationDeg: 0,
    });
    primitives.push({
      kind: "text_line",
      x: spineRect.x + spineRect.w * 0.5 + 1.1,
      y: spineRect.y + spineRect.h * 0.5,
      text: design.title.slice(0, 32),
      fontRole: "body_bold",
      sizeMm: spineW < 10 ? 2.2 : 3.2,
      color: pal.textPrimary,
      opacity: 1,
      align: "center",
      rotationDeg: -90,
    });
    if (design.showCatalogNumber) {
      primitives.push({
        kind: "text_line",
        x: spineRect.x + spineRect.w * 0.5,
        y: spineRect.y + spineRect.h - 4,
        text: design.catalogNumber,
        fontRole: "mono",
        sizeMm: spineW < 10 ? 1.4 : 1.8,
        color: pal.textMuted,
        opacity: 1,
        align: "center",
        rotationDeg: 0,
      });
    }
  }

  // Front panel
  if (headerH > 0) {
    fillRect({ x: frontRect.x, y: frontRect.y, w: frontRect.w, h: headerH }, pal.surfaceAlt, 1);
    fillRect(
      { x: frontRect.x, y: frontRect.y + headerH - 0.7, w: frontRect.w, h: 0.7 },
      pal.accent,
      1,
    );
    primitives.push({
      kind: "text_line",
      x: frontRect.x + pad,
      y: frontRect.y + headerH * 0.66,
      text: frontRect.w < 85 ? "COLDSHELF" : "COLDSHELF PHYSICAL ARCHIVE",
      fontRole: "body_bold",
      sizeMm: Math.max(1.85, 3.0 * u),
      color: pal.accent,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
  }
  fillRect(artRect, pal.surface, 1);

  const hasCover = options?.hasCoverImage ?? Boolean(design.coverImagePath);
  if (hasCover) {
    primitives.push({
      kind: "clipped_image",
      clipId: "preview-cover",
      slot: "cover",
      x: artRect.x,
      y: artRect.y,
      w: artRect.w,
      h: artRect.h,
      transform: design.coverTransform,
      defaultFitContain: false,
    });
    fillRect(
      { x: frontRect.x, y: frontRect.y + frontRect.h - 28 * u, w: frontRect.w, h: 28 * u },
      "#090A0D",
      Math.max(0.4, design.frontOverlayOpacity),
    );
  } else {
    const placeholder = {
      x: artRect.x + pad,
      y: artRect.y + pad,
      w: Math.max(12, artRect.w - pad * 2),
      h: Math.max(12, artRect.h - pad * 2 - 22 * u),
    };
    fillRect(placeholder, pal.surfaceAlt, 1);
    strokeRect(placeholder, pal.accent, 0.35, 0.6);
    fillRect({ x: placeholder.x, y: placeholder.y, w: Math.max(1.5, 2.4 * u), h: placeholder.h }, pal.accent, 0.9);
    primitives.push({
      kind: "text_line",
      x: placeholder.x + pad + 2,
      y: placeholder.y + Math.min(20, placeholder.h * 0.38),
      text: design.title.slice(0, 28),
      fontRole: "body_bold",
      sizeMm: Math.max(3.2, 5.6 * u),
      color: pal.textPrimary,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
    if (design.developer) {
      primitives.push({
        kind: "text_line",
        x: placeholder.x + pad + 2,
        y: placeholder.y + Math.min(27, placeholder.h * 0.38 + 6.5 * u),
        text: design.developer.slice(0, 32),
        fontRole: "body_regular",
        sizeMm: Math.max(2.0, 3.0 * u),
        color: pal.textMuted,
        opacity: 1,
        align: "left",
        rotationDeg: 0,
      });
    }
    primitives.push({
      kind: "text_line",
      x: placeholder.x + placeholder.w * 0.5,
      y: placeholder.y + placeholder.h - 6 * u,
      text: "Drop cover artwork here",
      fontRole: "mono",
      sizeMm: Math.max(1.9, 2.4 * u),
      color: pal.textMuted,
      opacity: 0.85,
      align: "center",
      rotationDeg: 0,
    });
  }

  if (design.showStoreBadge) {
    const label = design.store.toUpperCase();
    primitives.push({
      kind: "store_badge",
      x: frontRect.x + pad,
      y: frontRect.y + frontRect.h - 17 * u,
      w: Math.max(16 * u, label.length * 1.9 + 5),
      h: Math.max(4.2, 5.2 * u),
      label,
      bgColor: pal.badgeBg,
      textColor: pal.badgeText,
      fontSizeMm: Math.max(1.6, 2.2 * u),
    });
  }
  if (design.showCatalogNumber) {
    primitives.push({
      kind: "text_line",
      x: frontRect.x + frontRect.w - pad,
      y: frontRect.y + frontRect.h - 13 * u,
      text: design.catalogNumber,
      fontRole: "mono",
      sizeMm: Math.max(1.8, 2.4 * u),
      color: pal.accent,
      opacity: 1,
      align: "right",
      rotationDeg: 0,
    });
  }
  if (hasCover) {
    primitives.push({
      kind: "text_line",
      x: frontRect.x + pad,
      y: frontRect.y + frontRect.h - pad * 1.1,
      text: design.title.slice(0, 32),
      fontRole: "body_bold",
      sizeMm: Math.max(2.6, 3.8 * u),
      color: "#F5F7FA",
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
  } else if (design.subtitle?.trim()) {
    primitives.push({
      kind: "text_line",
      x: frontRect.x + pad,
      y: frontRect.y + frontRect.h - pad * 1.1,
      text: design.subtitle.slice(0, 36),
      fontRole: "body_regular",
      sizeMm: Math.max(2.0, 2.6 * u),
      color: pal.textMuted,
      opacity: 1,
      align: "left",
      rotationDeg: 0,
    });
  }

  // Fold guides & crop marks
  if (includePrintMarks && design.showFoldGuides) {
    if (backW > 0 && spineW > 0) {
      primitives.push({
        kind: "dashed_line",
        x1: spineRect.x,
        y1: oy,
        x2: spineRect.x,
        y2: oy + trimH,
        stroke: "#D97706",
        strokeWidth: 0.3,
        opacity: 0.9,
        dashMm: 1.6,
        gapMm: 1.1,
      });
      primitives.push({
        kind: "dashed_line",
        x1: frontRect.x,
        y1: oy,
        x2: frontRect.x,
        y2: oy + trimH,
        stroke: "#D97706",
        strokeWidth: 0.3,
        opacity: 0.9,
        dashMm: 1.6,
        gapMm: 1.1,
      });
    }
  }
  if (includePrintMarks && design.showBleedAndCropMarks) {
    const totalW = backW + spineW + frontW;
    for (const [cx, sx] of [[ox, -1], [ox + totalW, 1]] as const) {
      for (const [cy, sy] of [[oy, -1], [oy + trimH, 1]] as const) {
        primitives.push({
          kind: "crop_mark",
          x: cx,
          y: cy,
          bleedMm: bleed,
          armLenMm: 4,
          sx,
          sy,
          color: "#475569",
          strokeWidth: 0.28,
        });
      }
    }
  }

  const interactiveSlots: BoxArtScene["interactiveSlots"] = [
    ...(backW > 0 ? [{ id: "preview-back-slot", slot: "back_bg" as const, rect: backRect }] : []),
    ...(spineW > 0 ? [{ id: "preview-spine-slot", slot: "spine" as const, rect: spineRect }] : []),
    { id: "preview-cover-slot", slot: "cover" as const, rect: artRect },
  ];

  return {
    template: design.template,
    widthMm: w,
    heightMm: h,
    bleedMm: bleed,
    includePrintMarks,
    panels: [
      ...(backW > 0 ? [{ id: "back", kind: "back" as const, rect: backRect }] : []),
      ...(spineW > 0 ? [{ id: "spine", kind: "spine" as const, rect: spineRect }] : []),
      { id: "front", kind: "front" as const, rect: frontRect },
    ],
    interactiveSlots,
    primitives,
  };
}

let mockSettings: AppSettings = {
  language: "en",
  steamPaths: [],
  gogPaths: [],
  epicPaths: [],
  amazonPaths: [],
  eaPaths: [],
  ubisoftPaths: [],
  manualGames: [],
  emulatorProfiles: [],
  tempDir: "/tmp/coldshelf",
  archiveFolders: [],
  defaultCompressionLevel: 6,
  linkedAccounts: [],
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
  printOutputDir: null,
  hideDuplicates: true,
  fuzzyDuplicateMatching: true,
  storePriorityOrder: DEFAULT_PRIORITY_ORDER,
  includeXboxGamePass: false,
  includeBetaUpdates: false,
  runInBackground: true,
  localPlaytimeTracking: true,
  scheduledBackupDir: null,
  scheduledBackupRetention: {
    enabled: false,
    maxCount: null,
    maxAgeDays: null,
  },
  periodicVerification: {
    enabled: false,
    intervalDays: 30,
    maxArchivesPerRun: 3,
    includeParityScan: false,
  },
  libraryViewMode: "grid",
  consoleViewMode: "slider",
  uiMode: "desktop",
  consoleFullscreen: false,
  hapticFeedbackEnabled: true,
  hapticIntensity: "balanced",
  uiSoundVolume: 0.5,
  controllerGlyphStyle: "auto",
  appearance: DEFAULT_APPEARANCE,
};

let mockDedupExclusions: string[] = [];

const MOCK_UNIFIED_GAMES: UnifiedGameEntry[] = [
  {
    title: "Sample Title A (Preview)",
    store: "steam",
    storeAppId: "1001",
    buildVersion: "1.0.0",
    installPath: "/games/sample-title-a",
    installDirName: "Sample Title A",
    executableRelPath: "game-a",
    sizeBytes: 12_345_678_901,
    platform: "windows",
    status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
        store: "amazon",
        storeAppId: "sample-b",
        title: "Sample Title B (Preview)",
        buildVersion: "1.0",
        mediaLabel: "Removable USB (Preview)",
        shelfId: "SHELF-001",
        volumeCount: 1,
        originalSizeBytes: 185_000_000,
        compressedSizeBytes: 112_000_000,
        archivePath: "/mnt/removable-drive/ColdShelf/sample-title-b",
        archivedAt: "2026-11-26T12:00:00Z",
      },
    ],
    installedGame: {
      title: "Sample Title A (Preview)",
      store: "steam",
      storeAppId: "1001",
      buildVersion: "1.0.0",
      installPath: "/games/sample-title-a",
      installDirName: "Sample Title A",
      executableRelPath: "game-a",
      sizeBytes: 12_345_678_901,
      platform: "windows",
    },
    metadata: {
      gameKey: "steam:1001",
      title: "Sample Title A (Preview)",
      description:
        "Preview item rendered only when running outside the Tauri desktop shell.",
      developer: "Studio Alpha",
      publisher: "Publisher Alpha",
      releaseYear: "2024",
      genres: ["Action", "Puzzle"],
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "preview",
      matchConfidence: 1,
      userLocked: false,
      schemaVersion: 2,
      updatedAt: "2026-11-26T12:00:00Z",
    },
  },
  {
    title: "Sample Title B (Preview)",
    store: "amazon",
    storeAppId: "sample-b",
    buildVersion: "1.0",
    installPath: "/games/sample-title-b",
    installDirName: "Sample Title B",
    executableRelPath: "game-b",
    sizeBytes: 185_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
        store: "amazon",
        storeAppId: "sample-b",
        title: "Sample Title B (Preview)",
        buildVersion: "1.0",
        mediaLabel: "Removable USB (Preview)",
        shelfId: "SHELF-001",
        volumeCount: 1,
        originalSizeBytes: 185_000_000,
        compressedSizeBytes: 112_000_000,
        archivePath: "/mnt/removable-drive/ColdShelf/sample-title-b",
        archivedAt: "2026-11-26T12:00:00Z",
      },
    ],
    installedGame: {
      title: "Sample Title B (Preview)",
      store: "amazon",
      storeAppId: "sample-b",
      buildVersion: "1.0",
      installPath: "/games/sample-title-b",
      installDirName: "Sample Title B",
      executableRelPath: "game-b",
      sizeBytes: 185_000_000,
      platform: "windows",
    },
  },
];

const mockPersonalGames = new Map<string, PersonalGameData>();
const mockPersonalHistory: PersonalGameRevision[] = [];
const mockPersonalArtwork = new Map<string, string>();
const mockGameLaunchActions = new Map<string, GameLaunchAction[]>();
const mockTrackingConfigs = new Map<string, LocalActivityTrackingConfig>();

function preserveMockPersonalGame(copy: PersonalGameCopy, next: PersonalGameData) {
  if (copy.data && JSON.stringify(copy.data) !== JSON.stringify(next)) {
    mockPersonalHistory.push({
      id: mockPersonalHistory.length + 1,
      gameKey: copy.gameKey,
      savedAt: Math.floor(Date.now() / 1000),
      data: structuredClone(copy.data),
    });
  }
}

export const mockIpc = {
  uploadPersonalArtwork(data: string): string {
    const token = `personal-artwork:${String(mockPersonalArtwork.size + 1).padStart(64, "0")}.png`;
    mockPersonalArtwork.set(token, data);
    return token;
  },
  readPersonalArtwork(token: string): string | null {
    return mockPersonalArtwork.get(token) ?? null;
  },
  reconcilePersonalGameGroup(keys: string[]): PersonalGameCopy[] {
    const copies = [...new Set(keys)].sort().map((gameKey) => ({
      gameKey,
      data: mockPersonalGames.get(gameKey) ?? null,
    }));
    const existing = copies.filter((copy) => copy.data !== null);
    if (existing.length && existing.every((copy) => JSON.stringify(copy.data) === JSON.stringify(existing[0].data))) {
      for (const copy of copies) {
        if (copy.data === null) {
          copy.data = structuredClone(existing[0].data);
          if (copy.data) mockPersonalGames.set(copy.gameKey, copy.data);
        }
      }
    }
    return structuredClone(copies);
  },

  savePersonalGameGroup(expected: PersonalGameCopy[], data: PersonalGameData): void {
    if (expected.some((copy) => JSON.stringify(copy.data) !== JSON.stringify(mockPersonalGames.get(copy.gameKey) ?? null))) {
      throw new Error("Personal game data changed; reload it before saving");
    }
    for (const copy of expected) {
      preserveMockPersonalGame(copy, data);
      mockPersonalGames.set(copy.gameKey, structuredClone(data));
    }
  },

  personalGameHistory(keys: string[]): PersonalGameRevision[] {
    return structuredClone(mockPersonalHistory.filter((revision) => keys.includes(revision.gameKey)).reverse());
  },

  patchPersonalGameGroups(groups: PersonalGameCopy[][], patch: PersonalGamePatch): PersonalGameCopy[] {
    if (!groups.length || !Object.values(patch).some((value) => value != null)) throw new Error("No groups or changes selected");
    const seen = new Set<string>();
    const updates: PersonalGameCopy[] = [];
    for (const group of groups) {
      if (!group.length) throw new Error("No game copies selected");
      for (const copy of group) {
        if (seen.has(copy.gameKey)) throw new Error("Duplicate game key");
        seen.add(copy.gameKey);
        if (JSON.stringify(copy.data) !== JSON.stringify(mockPersonalGames.get(copy.gameKey) ?? null)) {
          throw new Error("Personal game data changed; reload it before saving");
        }
      }
      const values = group.flatMap((copy) => copy.data ? [copy.data] : []);
      if (values.some((value) => JSON.stringify(value) !== JSON.stringify(values[0]))) {
        throw new Error("Personal game data changed; reload it before saving");
      }
      const data: PersonalGameData = {
        ...(values[0] ?? { favorite: false, playStatus: "unspecified", tags: [], collections: [], notes: "" }),
        ...(patch.favorite != null ? { favorite: patch.favorite } : {}),
        ...(patch.playStatus != null ? { playStatus: patch.playStatus } : {}),
        ...(patch.tags != null ? { tags: patch.tags } : {}),
        ...(patch.collections != null ? { collections: patch.collections } : {}),
        ...(patch.platformLabel != null
          ? { platformLabel: patch.platformLabel.trim() || undefined }
          : {}),
        ...(patch.edition != null ? { edition: patch.edition.trim() || undefined } : {}),
        ...(patch.rating != null ? { rating: patch.rating === 0 ? undefined : patch.rating } : {}),
      };
      updates.push(...group.map((copy) => ({ gameKey: copy.gameKey, data })));
    }
    for (const copy of updates) {
      if (copy.data) {
        preserveMockPersonalGame({ gameKey: copy.gameKey, data: mockPersonalGames.get(copy.gameKey) ?? null }, copy.data);
        mockPersonalGames.set(copy.gameKey, structuredClone(copy.data));
      }
    }
    return structuredClone(updates);
  },

  getAppInfo(): AppInfo {
    return {
      name: "ColdShelf",
      version,
      coreVersion: version,
      specVersion: "1.0",
      platform: navigator.userAgent.toLowerCase().includes("linux")
        ? "linux"
        : "windows",
      isElevated: false,
    };
  },

  getSettings(): AppSettings {
    return mockSettings;
  },

  async getSettingsAsync(): Promise<AppSettings> {
    if (typeof window !== "undefined") {
      const params = new URLSearchParams(window.location.search);
      if (params.get("qa") === "1") {
        const lang = params.get("lang");
        const uiModeParam = params.get("uiMode");
        const consoleViewParam = params.get("consoleView");
        return {
          ...mockSettings,
          language: lang || mockSettings.language,
          uiMode: uiModeParam === "console" ? "console" : "desktop",
          consoleViewMode: consoleViewParam === "grid" ? "grid" : "slider",
        };
      }
      if (params.get("showcase") === "stardeck") {
        const mod = await import("./stardeckPreviewPayload.json");
        const data = mod.default as unknown as {
          theme: AppSettings["appearance"]["customThemes"][number];
          trustedKey: AppSettings["appearance"]["trustedThemeKeys"][number];
        };
        return {
          ...mockSettings,
          uiMode: params.get("uiMode") === "console" ? "console" : "desktop",
          appearance: {
            ...mockSettings.appearance,
            codeThemesEnabled: true,
            themeSafeMode: params.get("safeMode") === "1",
            customThemes: [data.theme],
            trustedThemeKeys: [data.trustedKey],
            desktop: {
              ...mockSettings.appearance.desktop,
              themeId: data.theme.id,
            },
            consoleFollowsDesktop: true,
          },
        };
      }
    }
    return mockSettings;
  },

  async loadThemePackageRuntime(themeId: string): Promise<ThemePackageRuntimePayload | null> {
    if (typeof window !== "undefined") {
      const params = new URLSearchParams(window.location.search);
      if (params.get("showcase") === "stardeck" && themeId === "custom-stardeck-2401") {
        const mod = await import("./stardeckPreviewPayload.json");
        return mod.default.runtime as unknown as ThemePackageRuntimePayload;
      }
    }
    return null;
  },

  saveSettings(settings: AppSettings): AppSettings {
    mockSettings = settings;
    return settings;
  },

  getUnifiedLibrary(): UnifiedGameEntry[] {
    if (typeof window !== "undefined") {
      const params = new URLSearchParams(window.location.search);
      if (params.get("qa") === "1" && params.get("empty") === "shelf") {
        return MOCK_UNIFIED_GAMES.map((entry) => ({
          ...entry,
          status: { ...entry.status, archivedOnShelf: false },
          shelfArchives: [],
        }));
      }
    }
    return MOCK_UNIFIED_GAMES;
  },

  getGroupedLibrary(): GroupedGameEntry[] {
    return mockIpc.getUnifiedLibrary().map((entry) => {
      const key = `${entry.store}:${entry.storeAppId}`;
      const status = entry.status.installed
        ? "installed"
        : entry.status.archivedOnShelf
          ? "archived_on_shelf"
          : "owned_cloud_only";
      return {
        groupId: key,
        primary: entry,
        copies: [entry],
        storeBadges: [
          { store: entry.store, gameKey: key, status, isPrimary: true },
        ],
        hasInstalledCopy: entry.status.installed,
        hasArchivedCopy: entry.status.archivedOnShelf,
      };
    });
  },

  unmergeDuplicateCopy(gameKey: string): string[] {
    if (!mockDedupExclusions.includes(gameKey)) {
      mockDedupExclusions = [...mockDedupExclusions, gameKey].sort();
    }
    return mockDedupExclusions;
  },

  resetDedupExclusions(): number {
    const count = mockDedupExclusions.length;
    mockDedupExclusions = [];
    return count;
  },

  listDedupExclusions(): string[] {
    return mockDedupExclusions;
  },

  addManualGame(spec: ManualGameSpec): GameEntry {
    return {
      title: spec.title,
      store: "manual",
      storeAppId: `manual-${spec.title.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`,
      buildVersion: spec.versionTag || "1.0",
      installPath: spec.installPath,
      installDirName: spec.title,
      executableRelPath: spec.executableRelPath,
      sizeBytes: 512 * 1024 * 1024,
      platform: "windows",
    };
  },

  listStorageDevices(): StorageDeviceDto[] {
    return [
      {
        mountPath: "/mnt/system-nvme",
        label: "System Fixed (Preview)",
        fileSystem: "NTFS",
        busType: "nvme",
        osDriveType: "fixed",
        isRemovableMedia: false,
        partitionClass: "standard_data",
        freeBytes: 900_000_000_000,
        totalBytes: 2_000_000_000_000,
        eligibility: "blocked_internal_fixed",
        eligibilityReason:
          "Internal fixed drive (Nvme) — cannot be used for Cold Storage",
        manifest: null,
        manifests: [],
        vault: null,
      },
      {
        mountPath: "/mnt/removable-drive",
        label: "USB-128GB (Preview)",
        fileSystem: "exFAT",
        busType: "usb",
        osDriveType: "removable",
        isRemovableMedia: true,
        partitionClass: "standard_data",
        freeBytes: 120_000_000_000,
        totalBytes: 124_000_000_000,
        eligibility: "eligible_removable",
        eligibilityReason: "Eligible external removable storage (Usb)",
        manifest: null,
        manifests: [],
        vault: null,
      },
    ];
  },

  recommendBestFit(): BestFitRecommendation {
    const volumes = mockIpc.listStorageDevices();
    return {
      advisor: {
        originalBytes: 12_345_678_901,
        fileCount: 1482,
        estimatedCompressedBytes: 7_500_000_000,
        estimatedRatio: 0.607,
        recommendations: [
          {
            preset: "single_drive",
            label: "16 GB USB / MicroSD",
            unitsRequired: 1,
            fitsComfortably: true,
            isOptical: false,
          },
          {
            preset: "dvd9",
            label: "DVD-R DL (8.5 GB)",
            unitsRequired: 1,
            fitsComfortably: true,
            isOptical: true,
          },
        ],
        isMostlyIncompressible: false,
      },
      requiredBytesWithMargin: 7_875_000_000,
      recommendedMountPath: volumes[1]?.mountPath ?? null,
      recommendedLabel: volumes[1]?.label ?? null,
      fallbackReason: null,
      candidates: volumes.map((volume, idx) => ({
        volume,
        fitsSingleMedium: idx === 1,
        isRecommendedBestFit: idx === 1,
        remainingAfterArchiveBytes:
          idx === 1 ? volume.freeBytes - 7_875_000_000 : null,
      })),
    };
  },

  inspectColdShelfMedia(): ArchiveManifest {
    return {
      spec_version: "1.0",
      archive_id: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
      created_at: new Date().toISOString(),
      created_by: `coldshelf-core/${version}`,
      game: {
        title: "Sample Title A (Preview)",
        store: "steam",
        store_app_id: "1001",
        build_version: "1.0.0",
        executable_rel_path: "game-a",
        original_install_dir: "Sample Title A",
        platform: "windows",
      },
      archive: {
        original_size_bytes: 12_345_678_901,
        compressed_size_bytes: 7_516_192_768,
        file_count: 1482,
        compression_algo: "zstd",
        compression_level: 6,
        checksum_algo: "blake3",
        stream_blake3: "0".repeat(64),
        read_only: true,
      },
      volume: {
        index: 1,
        total: 1,
        media_preset: "single_drive",
        chunks: [
          {
            path: "payload/data.tar.zst",
            size_bytes: 7_516_192_768,
            blake3: "a".repeat(64),
          },
        ],
      },
      store_manifest: {
        format: "steam_acf",
        snapshot_files: [],
        metadata: {},
      },
    };
  },

  verifyArchive(): VerifyReport {
    return {
      archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
      gameTitle: "Sample Title A (Preview)",
      volumeCount: 1,
      verifiedChunks: 1,
      verifiedFiles: 1482,
      streamBlake3Valid: true,
    };
  },

  startArchiveJob(): JobStartedDto {
    return { jobId: "preview-archive-job" };
  },

  pickArchiveOutputDir(initialDir?: string | null): string | null {
    return initialDir ?? "F:\\ColdShelf\\preview-archive";
  },

  pickArchiveExtraFiles(): StagedExtraItemDto[] {
    return [
      {
        path: "C:\\Games\\Extras\\manual.pdf",
        fileName: "manual.pdf",
        sizeBytes: 12_500_000,
        isDir: false,
        fileCount: 1,
        category: "manual",
      },
    ];
  },

  pickArchiveExtraFolder(): StagedExtraItemDto | null {
    return {
      path: "C:\\Games\\Saves\\Profile01",
      fileName: "Profile01",
      sizeBytes: 45_000_000,
      isDir: true,
      fileCount: 14,
      category: "folder",
    };
  },

  inspectArchiveExtraPaths(paths: string[]): StagedExtraItemDto[] {
    return paths.map((p) => {
      const normalized = p.trim();
      const parts = normalized.split(/[\\/]/).filter(Boolean);
      const fileName = parts[parts.length - 1] ?? normalized;
      const lower = fileName.toLowerCase();
      const category = lower.endsWith(".pdf")
        ? "manual"
        : /\.(png|jpe?g|webp|gif)$/.test(lower)
          ? "image"
          : /\.(zip|7z|rar|sav)$/.test(lower)
            ? "save"
            : /\.(mp3|flac|ogg|wav|mp4|mkv)$/.test(lower)
              ? "audio_video"
              : /\.(txt|md|json|ini|cfg)$/.test(lower)
                ? "note"
                : "other";
      return {
        path: normalized,
        fileName,
        sizeBytes: 2_048_000,
        isDir: false,
        fileCount: 1,
        category,
      };
    });
  },

  startRestoreJob(): JobStartedDto {
    return { jobId: "preview-restore-job" };
  },

  getOAuthUrls(): OAuthConfigUrls {
    return {
      gogAuthUrl: "https://auth.gog.com/",
      epicAuthUrl: "https://www.epicgames.com/id/login",
    };
  },

  syncSingleAccount(store: StoreKind): LinkedAccountInfo {
    const now = new Date().toISOString();
    return {
      store,
      linked: true,
      accountLabel: `${store.toUpperCase()} Account`,
      lastSyncedAt: now,
      ownedCount: 0,
      authMode: "webview_session",
      statusNote: null,
      syncStatus: "complete",
      lastSyncAttemptAt: now,
    };
  },

  fetchGameArtwork(title: string): ArtworkBundle {
    return {
      gameTitle: title,
      source: "none",
      coverPath: null,
      gridPath: null,
      heroPath: null,
      logoPath: null,
      notes: [],
    };
  },

  generateCasePdf(request: PrintCaseRequest): PrintCaseResult {
    return {
      outputPdfPath: request.outputPdfPath,
      template: request.template,
      pageWidthMm: 297,
      pageHeightMm: 210,
      bytesWritten: 2048,
      embeddedCoverImage: Boolean(request.coverImagePath),
    };
  },

  extractBoxArtPalette(): BoxArtPalette {
    return {
      surface: "#090A0D",
      surfaceAlt: "#12151C",
      accent: "#F59E0B",
      textPrimary: "#F3F5F8",
      textMuted: "#9CA3AF",
      badgeBg: "#F59E0B",
      badgeText: "#090A0D",
    };
  },

  generateQrMatrix(): QrMatrixDto {
    return { side: 5, modules: Array(25).fill(false) };
  },

  savePrintDesign(design: BoxArtDesign, pdfPath?: string | null): SavedPrintDesign {
    const now = new Date().toISOString();
    return {
      designId: design.designId ?? "preview-design-1",
      gameKey: design.gameKey,
      gameTitle: design.title,
      templateKind: design.template,
      designJson: JSON.stringify(design),
      pdfPath: pdfPath ?? null,
      previewThumbPath: design.coverImagePath ?? null,
      createdAt: now,
      updatedAt: now,
    };
  },

  exportBoxArtPdf(request: BoxArtExportRequest): BoxArtExportResult {
    return {
      designId: request.design.designId ?? "preview-design-1",
      outputPdfPath:
        request.outputPdfPath ??
        `${request.outputDir ?? "Documents/ColdShelf/PrintStudio"}/ColdShelf_001_Preview_Bluray_A4.pdf`,
      template: request.design.template,
      pageWidthMm: 297,
      pageHeightMm: 210,
      bytesWritten: 24_576,
      embeddedCoverImage: Boolean(request.design.coverImagePath),
      embeddedHeroImage: Boolean(request.design.heroImagePath),
      embeddedLogoImage: Boolean(request.design.logoImagePath),
    };
  },

  resolveSingleGameMetadata(
    title: string,
    store: StoreKind,
    storeAppId: string,
  ): GameRichMetadata {
    return {
      gameKey: `${store}:${storeAppId}`,
      title,
      description: null,
      developer: null,
      publisher: null,
      franchise: null,
      releaseYear: null,
      genres: [],
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "preview",
      matchConfidence: 1,
      userLocked: false,
      schemaVersion: 2,
      updatedAt: new Date().toISOString(),
    };
  },

  previewSyncBack(
    installedDir: string,
    archiveVol1Dir: string,
    liveBuildVersion?: string,
  ): SyncBackPlan {
    return {
      archiveId: "preview-id",
      gameTitle: "Preview Game",
      installedDir,
      archiveVol1Dir,
      addedFiles: [],
      modifiedFiles: [],
      deletedFiles: [],
      unchangedCount: 0,
      archiveBuildVersion: "1.0",
      liveBuildVersion: liveBuildVersion ?? "1.0",
    };
  },

  runSyncBack(archiveVol1Dir: string): SyncBackResult {
    return {
      archiveId: "preview-id",
      archiveVol1Dir,
      addedCount: 0,
      modifiedCount: 0,
      deletedCount: 0,
      newCompressedSizeBytes: 0,
      parityRegenerated: false,
    };
  },

  scanShelfHealth(volumeDir: string): ShelfHealthReport {
    return {
      volumeDir,
      status: "no_parity_data",
      redundancyPct: 0,
      totalDataShards: 0,
      totalParityShards: 0,
      damagedDataShards: [],
      damagedParityShards: [],
      damagedFiles: [],
      message: "Preview mode",
    };
  },

  repairShelfVolume(volumeDir: string): ShelfRepairReport {
    return {
      volumeDir,
      repaired: false,
      repairedDataShards: 0,
      repairedParityShards: 0,
      finalStatus: "no_parity_data",
      message: "Preview mode",
    };
  },

  getCatalogStats(): CatalogStats {
    return {
      archivedCount: 0,
      totalOriginalBytes: 0,
      totalCompressedBytes: 0,
      totalSavedBytes: 0,
      verifiedOrParityCount: 0,
      healthPct: 100,
    };
  },

  readArchiveExtraPreview(relativePath: string): ExtraPreviewDto {
    return {
      relativePath,
      mimeType: "text/plain; charset=utf-8",
      sizeBytes: 0,
      textContent: "",
      dataUrl: null,
    };
  },

  planVaultBundles(
    targetMountPath: string,
    anchorGameKey: string | null,
  ): VaultBundlePlan {
    return {
      targetMountPath,
      targetLabel: "Preview USB",
      availableFreeBytes: 120_000_000_000,
      anchorGameKey,
      scenarios: [],
      allFittingCandidates: [],
    };
  },

  startVaultArchiveJob(): JobStartedDto {
    return { jobId: "preview-vault-job" };
  },

  inspectColdShelfVault(path: string): VaultSummary {
    return {
      vaultId: "preview-vault",
      vaultLabel: "Preview Vault",
      rootPath: path,
      gameCount: 0,
      totalOriginalBytes: 0,
      totalCompressedBytes: 0,
      games: [],
    };
  },

  applyMetadataMatch(
    gameKey: string,
    candidate: MetadataSearchCandidate,
  ): GameRichMetadata {
    return {
      gameKey,
      title: candidate.title,
      description: candidate.description,
      developer: candidate.developer,
      publisher: candidate.publisher,
      franchise: null,
      releaseYear: candidate.releaseYear,
      genres: candidate.genres,
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: `user_locked:${candidate.provider}`,
      matchConfidence: candidate.confidence,
      userLocked: true,
      schemaVersion: 2,
      updatedAt: new Date().toISOString(),
    };
  },

  resolveRestoreTarget(
    store: StoreKind,
    originalInstallDir: string,
    gameTitle: string,
  ): RestoreTargetSuggestion {
    const folderName =
      originalInstallDir.split(/[\\/]/).filter(Boolean).pop() ||
      gameTitle ||
      "RestoredGame";
    const root =
      store === "steam"
        ? "D:\\SteamLibrary"
        : `D:\\${store.toUpperCase()}Games`;
    const recommendedDir =
      store === "steam"
        ? `${root}\\steamapps\\common\\${folderName}`
        : `${root}\\${folderName}`;
    return {
      store,
      gameFolderName: folderName,
      recommendedDir,
      candidates: [
        {
          libraryRoot: root,
          suggestedGameDir: recommendedDir,
          source: store === "steam" ? "steam_vdf" : "fixed_drive_scan",
          exists: true,
          freeBytes: 256_000_000_000,
          isRecommended: true,
          requiresElevation: false,
        },
      ],
      reason: "store_library_found",
    };
  },

  pickRestoreTargetDir(initialDir?: string | null): string | null {
    return initialDir ?? "D:\\Games";
  },

  checkRestoreTargetWritable(destinationDir: string): boolean {
    return !/program files/i.test(destinationDir);
  },

  relaunchAsAdmin(
    _restoreSource?: string | null,
    _restoreDest?: string | null,
  ): void {
    // No-op in dev mock
  },

  consumeLaunchRestoreIntent(): LaunchRestoreIntent | null {
    return null;
  },

  getNativeGamepadState(): GamepadStatePayload {
    return { connectedCount: 0, source: "xinput" };
  },

  setGameArtworkSlot(
    gameKey: string,
    slot: ArtworkSlot,
    localPath: string,
  ): GameRichMetadata {
    return {
      gameKey,
      title: gameKey,
      description: null,
      developer: null,
      publisher: null,
      franchise: null,
      canonicalId: null,
      releaseYear: null,
      genres: [],
      coverPath: slot === "cover" ? localPath : null,
      coverAspect: null,
      coverWidth: null,
      coverHeight: null,
      heroPath: slot === "hero" ? localPath : null,
      logoPath: slot === "logo" ? localPath : null,
      iconPath: slot === "icon" ? localPath : null,
      galleryAssets: [],
      source: "user_custom_artwork",
      matchConfidence: 1,
      userLocked: true,
      schemaVersion: 4,
      updatedAt: new Date().toISOString(),
    };
  },

  deleteShelfArchive(
    archiveId: string,
    deleteFilesOnStorage: boolean,
  ): DeleteShelfArchiveResult {
    return {
      archiveId,
      removedFromCatalog: true,
      deletedFromStorage: deleteFilesOnStorage,
      storageWasOffline: false,
      deletedPaths: [],
      updatedVault: false,
    };
  },

  deleteArchiveFromStorage(
    archivePath: string,
    archiveId?: string | null,
  ): DeleteShelfArchiveResult {
    return {
      archiveId: archiveId ?? "",
      removedFromCatalog: true,
      deletedFromStorage: true,
      storageWasOffline: false,
      deletedPaths: [archivePath],
      updatedVault: false,
    };
  },

  cacheRemoteMediaAsset(url: string): CachedMediaAssetDto {
    return { localPath: url, dataUrl: url };
  },

  saveUploadedMediaAsset(
    fileName: string,
    base64Data: string,
  ): CachedMediaAssetDto {
    return { localPath: `uploaded:${fileName}`, dataUrl: base64Data };
  },

  saveStudioSnapshotPng(
    fileName: string,
    outputDir?: string | null,
  ): StudioSnapshotResult {
    const base = outputDir?.trim() || "Documents/ColdShelf/PrintStudio";
    return {
      outputPngPath: `${base}/Snapshots/${fileName}`,
      bytesWritten: 32_768,
    };
  },

  exportCaseStl(request: StlExportRequest): StlExportResult {
    const base = request.outputDir?.trim() || "Documents/ColdShelf/PrintStudio";
    const outputStlPath = request.outputStlPath ??
      `${base}/Models3D/ColdShelf_001_${request.design.template}_${request.design.mediaHolder}.stl`;
    const fullCase = request.mode === "full_printable_case";
    const stem = outputStlPath.replace(/\.stl$/i, "");
    return {
      outputStlPath,
      outputStlPaths: fullCase
        ? [outputStlPath, `${stem}_lid.stl`, `${stem}_holder.stl`]
        : [outputStlPath],
      outerDepthMm: fullCase ? (request.design.template === "cd_jewel" ? 10 : 14) : null,
      template: request.design.template,
      mode: request.mode,
      mediaHolder: request.design.mediaHolder,
      triangleCount: 1840,
      bytesWritten: 92_084,
      bboxWidthMm: 135,
      bboxDepthMm: 171,
      bboxHeightMm: 7,
      minZMm: 0,
    };
  },

  getPhysicalSpecs(): PhysicalSpecsCatalog {
    return PHYSICAL_SPECS;
  },

  buildBoxArtScene(
    design: BoxArtDesign,
    includePrintMarks: boolean,
    options?: SceneBuildOptions | null,
  ): BoxArtScene {
    if (design.template === "papercraft_insert" && !options?.targetDiscOnly) {
      return mockPapercraftScene(design, includePrintMarks);
    }
    return buildMockWrapScene(design, includePrintMarks, options);
  },

  listEmulatorPresets(): EmulatorPreset[] {
    return [
      {
        id: "dolphin",
        name: "Dolphin",
        defaultPlatformLabel: "GameCube / Wii",
        consolePlatforms: ["Nintendo GameCube", "Wii"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["rvz", "iso", "gcm", "gcz", "wbfs", "ciso", "m3u"],
        defaultArgs: ["-b", "-e", "{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: false,
        supportTier: "supported",
      },
      {
        id: "pcsx2",
        name: "PCSX2",
        defaultPlatformLabel: "PlayStation 2",
        consolePlatforms: ["PlayStation 2"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["chd", "iso", "cso", "bin", "gz", "m3u"],
        defaultArgs: ["-batch", "--", "{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: true,
        supportTier: "supported",
      },
      {
        id: "duckstation",
        name: "DuckStation",
        defaultPlatformLabel: "PlayStation 1",
        consolePlatforms: ["PlayStation 1"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["chd", "cue", "pbp", "iso", "m3u"],
        defaultArgs: ["-batch", "--", "{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: true,
        supportTier: "supported",
      },
      {
        id: "ppsspp",
        name: "PPSSPP",
        defaultPlatformLabel: "PSP",
        consolePlatforms: ["PlayStation Portable"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["iso", "cso", "chd", "pbp"],
        defaultArgs: ["{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: false,
        supportTier: "supported",
      },
      {
        id: "rpcs3",
        name: "RPCS3",
        defaultPlatformLabel: "PlayStation 3",
        consolePlatforms: ["PlayStation 3"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["iso"],
        defaultArgs: ["--no-gui", "{rom}"],
        requiresCore: false,
        supportsFolderGames: true,
        requiresUserFirmware: true,
        supportTier: "supported",
      },
      {
        id: "cemu",
        name: "Cemu",
        defaultPlatformLabel: "Wii U",
        consolePlatforms: ["Wii U"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["wua", "wux", "wud", "rpx"],
        defaultArgs: ["-g", "{rom}"],
        requiresCore: false,
        supportsFolderGames: true,
        requiresUserFirmware: false,
        supportTier: "supported",
      },
      {
        id: "xenia",
        name: "Xenia",
        defaultPlatformLabel: "Xbox 360",
        consolePlatforms: ["Xbox 360"],
        supportedHostPlatforms: ["windows"],
        defaultExtensions: ["iso", "xiso", "xex"],
        defaultArgs: ["{rom}"],
        requiresCore: false,
        supportsFolderGames: true,
        requiresUserFirmware: false,
        supportTier: "experimental",
      },
      {
        id: "xemu",
        name: "xemu",
        defaultPlatformLabel: "Xbox",
        consolePlatforms: ["Original Xbox"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["xiso", "iso"],
        defaultArgs: ["-dvd_path", "{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: true,
        supportTier: "supported",
      },
      {
        id: "retroarch",
        name: "RetroArch",
        defaultPlatformLabel: "Multi-System (libretro)",
        consolePlatforms: ["Multi-System (libretro core)"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["zip", "7z", "chd", "cue", "iso", "nes", "sfc", "gba", "n64", "nds", "md", "m3u"],
        defaultArgs: ["-L", "{core}", "{rom}"],
        requiresCore: true,
        supportsFolderGames: false,
        requiresUserFirmware: false,
        supportTier: "supported",
      },
      {
        id: "custom",
        name: "Custom Emulator",
        defaultPlatformLabel: "Custom Platform",
        consolePlatforms: ["Custom"],
        supportedHostPlatforms: ["windows", "linux"],
        defaultExtensions: ["iso", "chd", "cue", "zip"],
        defaultArgs: ["{rom}"],
        requiresCore: false,
        supportsFolderGames: false,
        requiresUserFirmware: false,
        supportTier: "custom",
      },
    ];
  },

  previewEmulatorProfileScan(profile: EmulatorProfile): EmulatorProfileScanPreview {
    return {
      profileId: profile.id,
      executableExists: Boolean(profile.executablePath),
      coreRequired: profile.preset === "retroarch",
      coreExists: Boolean(profile.corePath),
      platformSupported: true,
      discoveredCount: 0,
      sampleTitles: [],
      folderStatuses: profile.romFolders.map((folderPath) => ({
        folderPath,
        exists: true,
        discoveredCount: 0,
      })),
      warnings: [],
    };
  },

  getEmulatorGameConfig(_gameKey: string): EmulatorGameLaunchOverride | null {
    return null;
  },

  saveEmulatorGameConfig(config: EmulatorGameLaunchOverride): EmulatorGameLaunchOverride {
    return config;
  },

  clearEmulatorGameConfig(_gameKey: string): boolean {
    return true;
  },

  previewEmulatorLaunch(
    _gameKey: string,
    installPath?: string | null,
    draftOverride?: EmulatorGameLaunchOverride | null,
  ): ResolvedEmulatorLaunch {
    const profile = mockSettings.emulatorProfiles[0];
    const romPath = draftOverride?.romPathOverride ?? installPath ?? "/roms/sample.iso";
    return {
      profileId: draftOverride?.profileId ?? profile?.id ?? "custom",
      profileName: profile?.name ?? "Custom Emulator",
      preset: profile?.preset ?? "custom",
      executable: profile?.executablePath ?? "/usr/bin/emulator",
      args: (draftOverride?.customArgs ?? profile?.launchArgs ?? ["{rom}"]).map((a) =>
        a
          .replace("{rom}", romPath)
          .replace("{core}", draftOverride?.corePathOverride ?? profile?.corePath ?? ""),
      ),
      workingDir: draftOverride?.workingDirOverride ?? profile?.workingDir ?? "/usr/bin",
      romPath,
      corePath: draftOverride?.corePathOverride ?? profile?.corePath ?? null,
      usesOverride: Boolean(draftOverride),
    };
  },

  listGameLaunchActions(gameKey: string): GameLaunchAction[] {
    return structuredClone(mockGameLaunchActions.get(gameKey) ?? []);
  },

  saveGameLaunchAction(action: GameLaunchAction): GameLaunchAction[] {
    const existing = mockGameLaunchActions.get(action.gameKey) ?? [];
    const next = existing.filter((item) => item.id !== action.id);
    next.push(structuredClone(action));
    next.sort((a, b) => a.sortOrder - b.sortOrder || a.id.localeCompare(b.id));
    mockGameLaunchActions.set(action.gameKey, next);
    return structuredClone(next);
  },

  deleteGameLaunchAction(gameKey: string, actionId: string): GameLaunchAction[] {
    const next = (mockGameLaunchActions.get(gameKey) ?? []).filter((item) => item.id !== actionId);
    mockGameLaunchActions.set(gameKey, next);
    return structuredClone(next);
  },

  previewGameLaunchAction(
    gameKey: string,
    actionId: string,
    installPath?: string | null,
  ): ResolvedGameLaunchAction {
    const action = (mockGameLaunchActions.get(gameKey) ?? []).find((item) => item.id === actionId);
    if (!action) {
      throw new Error(`Alternative launch action '${actionId}' was not found.`);
    }
    const base = installPath || "C:\\Games\\Sample";
    const resolvedExe = /^[a-zA-Z]:|^[/\\]/.test(action.executablePath)
      ? action.executablePath
      : `${base}/${action.executablePath}`;
    const resolvedWd = action.workingDir
      ? /^[a-zA-Z]:|^[/\\]/.test(action.workingDir)
        ? action.workingDir
        : `${base}/${action.workingDir}`
      : base;
    const args = action.args.map((arg) => arg.replaceAll("{install_dir}", base));
    return {
      actionId: action.id,
      label: action.label,
      executable: resolvedExe,
      args,
      workingDir: resolvedWd,
      commandPreview: [resolvedExe, ...args].join(" "),
    };
  },

  runGameLaunchAction(
    gameKey: string,
    actionId: string,
    installPath?: string | null,
  ): GameActionLaunchResult {
    const resolved = mockIpc.previewGameLaunchAction(gameKey, actionId, installPath);
    return {
      actionId: resolved.actionId,
      label: resolved.label,
      executable: resolved.executable,
      workingDir: resolved.workingDir,
      pid: 4242,
    };
  },

  getActivityTrackingConfig(gameKey: string): LocalActivityTrackingStatus {
    const config = mockTrackingConfigs.get(gameKey) ?? {
      gameKey,
      trackingMode: "automatic",
      primaryExecutable: null,
      additionalExecutables: [],
      launcherExecutable: null,
      ignoredExecutables: [],
      allowExternalChildren: false,
    };
    return {
      config: structuredClone(config),
      validationWarnings: [],
      pollIntervalSeconds: 5,
      maxGapSeconds: 12,
    };
  },

  saveActivityTrackingConfig(config: LocalActivityTrackingConfig): LocalActivityTrackingStatus {
    mockTrackingConfigs.set(config.gameKey, structuredClone(config));
    return mockIpc.getActivityTrackingConfig(config.gameKey);
  },

  clearActivityTrackingConfig(gameKey: string): LocalActivityTrackingStatus {
    mockTrackingConfigs.delete(gameKey);
    return mockIpc.getActivityTrackingConfig(gameKey);
  },
};
