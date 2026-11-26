import i18n from "../../i18n";
import type {
  BoxArtDesign,
  BoxArtPalette,
  BoxArtTemplate,
  PaletteMode,
  TemplateGeometry,
  UnifiedGameEntry,
} from "../../types/ipc";

export const ALL_TEMPLATES: BoxArtTemplate[] = [
  "bluray_case",
  "dvd_case",
  "cd_jewel",
  "game_card",
  "papercraft_insert",
  "sticker_sheet",
];

export function getTemplateGeometry(template: BoxArtTemplate): TemplateGeometry {
  switch (template) {
    case "bluray_case":
      return {
        template,
        pageWidthMm: 297,
        pageHeightMm: 210,
        trimWidthMm: 273,
        trimHeightMm: 161,
        bleedMm: 3,
        spineWidthMm: 14,
        frontWidthMm: 129.5,
        backWidthMm: 129.5,
        originXMm: 12,
        originYMm: 24.5,
        landscape: true,
      };
    case "dvd_case":
      return {
        template,
        pageWidthMm: 297,
        pageHeightMm: 210,
        trimWidthMm: 273,
        trimHeightMm: 183,
        bleedMm: 3,
        spineWidthMm: 14,
        frontWidthMm: 129.5,
        backWidthMm: 129.5,
        originXMm: 12,
        originYMm: 13.5,
        landscape: true,
      };
    case "cd_jewel":
      return {
        template,
        pageWidthMm: 210,
        pageHeightMm: 297,
        trimWidthMm: 150,
        trimHeightMm: 250,
        bleedMm: 3,
        spineWidthMm: 6.5,
        frontWidthMm: 120,
        backWidthMm: 137,
        originXMm: 30,
        originYMm: 20,
        landscape: false,
      };
    case "game_card":
      return {
        template,
        pageWidthMm: 210,
        pageHeightMm: 297,
        trimWidthMm: 126,
        trimHeightMm: 88,
        bleedMm: 3,
        spineWidthMm: 0,
        frontWidthMm: 63,
        backWidthMm: 63,
        originXMm: 42,
        originYMm: 104.5,
        landscape: false,
      };
    case "papercraft_insert":
      return {
        template,
        pageWidthMm: 297,
        pageHeightMm: 210,
        trimWidthMm: 240,
        trimHeightMm: 150,
        bleedMm: 3,
        spineWidthMm: 60,
        frontWidthMm: 90,
        backWidthMm: 90,
        originXMm: 28.5,
        originYMm: 30,
        landscape: true,
      };
    case "sticker_sheet":
      return {
        template,
        pageWidthMm: 210,
        pageHeightMm: 297,
        trimWidthMm: 176,
        trimHeightMm: 246,
        bleedMm: 2,
        spineWidthMm: 0,
        frontWidthMm: 84,
        backWidthMm: 84,
        originXMm: 17,
        originYMm: 22,
        landscape: false,
      };
  }
}

export function presetPaletteForMode(
  mode: PaletteMode,
  customAccent?: string,
): BoxArtPalette {
  if (mode === "archival_paper") {
    const accent = customAccent && /^#[0-9a-fA-F]{6}$/.test(customAccent) ? customAccent : "#B45309";
    return {
      surface: "#F4F0E8",
      surfaceAlt: "#E8E2D6",
      accent,
      textPrimary: "#111318",
      textMuted: "#525866",
      badgeBg: accent,
      badgeText: "#FAFAFC",
    };
  }
  const accent = customAccent && /^#[0-9a-fA-F]{6}$/.test(customAccent) ? customAccent : "#F59E0B";
  return {
    surface: "#090A0D",
    surfaceAlt: "#12151C",
    accent,
    textPrimary: "#F3F5F8",
    textMuted: "#9CA3AF",
    badgeBg: accent,
    badgeText: "#090A0D",
  };
}

export function buildAutoDesign(
  game: UnifiedGameEntry | null,
  catalogNumber: string,
  template: BoxArtTemplate = "bluray_case",
  palette?: BoxArtPalette,
): BoxArtDesign {
  const firstShelf = game?.shelfArchives[0] ?? null;
  const meta = game?.metadata ?? null;
  const gameKey = game ? `${game.store}:${game.storeAppId}` : "manual:custom";
  const resolvedCatalog = firstShelf?.shelfId?.trim() || catalogNumber || "#001";

  return {
    schemaVersion: 1,
    designId: null,
    gameKey,
    template,
    paletteMode: palette ? "auto_artwork" : "tactile_obsidian",
    palette: palette ?? presetPaletteForMode("tactile_obsidian"),
    frontStyle: "full_bleed",
    coverImagePath: meta?.coverPath ?? null,
    heroImagePath: meta?.heroPath ?? meta?.coverPath ?? null,
    logoImagePath: meta?.logoPath ?? null,
    coverZoom: 1.0,
    coverOffsetX: 0,
    coverOffsetY: 0,
    heroZoom: 1.0,
    heroOffsetX: 0,
    heroOffsetY: 0,
    spineAlignment: "center",
    spineTitleBold: true,
    showCatalogNumber: true,
    showStoreBadge: true,
    showHeroStrip: true,
    showDescription: true,
    showSpecsTable: true,
    showQrCode: true,
    showBleedAndCropMarks: true,
    showFoldGuides: true,
    showCalibrationRuler: true,
    title: game?.title ?? i18n.t("views.print.untitledRelease"),
    subtitle: meta?.franchise ?? null,
    store: game?.store ?? "manual",
    catalogNumber: resolvedCatalog,
    developer: meta?.developer ?? null,
    publisher: meta?.publisher ?? null,
    releaseYear: meta?.releaseYear ?? null,
    genres: meta?.genres ?? [],
    description: meta?.description ?? null,
    buildVersion: firstShelf?.buildVersion ?? game?.buildVersion ?? "1.0",
    archiveId: firstShelf?.archiveId ?? null,
    mediaLabel: firstShelf?.mediaLabel ?? i18n.t("views.print.defaultMediaLabel"),
    volumeIndex: 1,
    totalVolumes: firstShelf?.volumeCount ?? 1,
    originalSizeBytes: firstShelf?.originalSizeBytes ?? game?.sizeBytes ?? 0,
    compressedSizeBytes: firstShelf?.compressedSizeBytes ?? 0,
    qrPayload: firstShelf?.archiveId
      ? `coldshelf://archive/${firstShelf.archiveId}`
      : `coldshelf://${gameKey}`,
  };
}
