import i18n from "../../i18n";
import {
  PHYSICAL_SPECS,
  type BoxArtDesign,
  type BoxArtPalette,
  type BoxArtTemplate,
  type ImageSlotTransform,
  type PaletteMode,
  type TemplateGeometry,
  type UnifiedGameEntry,
} from "../../types/ipc";

export const ALL_TEMPLATES: BoxArtTemplate[] = [
  "bluray_case",
  "dvd_case",
  "cd_jewel",
  "game_card",
  "papercraft_insert",
  "sticker_sheet",
];

export type ImageSlotId =
  | "cover"
  | "logo"
  | "hero"
  | "back_bg"
  | "screenshot_0"
  | "screenshot_1"
  | "screenshot_2"
  | "spine"
  | "disc";

export const ALL_IMAGE_SLOTS: ImageSlotId[] = [
  "cover",
  "logo",
  "hero",
  "back_bg",
  "screenshot_0",
  "screenshot_1",
  "screenshot_2",
  "spine",
  "disc",
];

export const DEFAULT_IMAGE_TRANSFORM: ImageSlotTransform = {
  zoom: 1.0,
  offsetX: 0,
  offsetY: 0,
  rotationDeg: 0,
  flipX: false,
  flipY: false,
  fitMode: "cover",
  brightness: 1.0,
  contrast: 1.0,
  saturation: 1.0,
  opacity: 1.0,
};

export interface DesignStylePreset {
  id: string;
  patch: Partial<BoxArtDesign>;
}

export const DESIGN_STYLE_PRESETS: DesignStylePreset[] = [
  {
    id: "obsidian_collector",
    patch: {
      paletteMode: "tactile_obsidian",
      palette: {
        surface: "#090A0D",
        surfaceAlt: "#12151C",
        accent: "#F59E0B",
        textPrimary: "#F3F5F8",
        textMuted: "#9CA3AF",
        badgeBg: "#F59E0B",
        badgeText: "#090A0D",
      },
      frontStyle: "full_bleed",
      frontOverlayStyle: "gradient",
      frontOverlayOpacity: 0.72,
      finishStyle: "glossy",
      casePlasticColor: "#0b3d91",
      borderFrame: "none",
      backPattern: "none",
    },
  },
  {
    id: "classic_retail",
    patch: {
      paletteMode: "tactile_obsidian",
      palette: {
        surface: "#0F1218",
        surfaceAlt: "#1A1F2B",
        accent: "#38BDF8",
        textPrimary: "#F8FAFC",
        textMuted: "#94A3B8",
        badgeBg: "#38BDF8",
        badgeText: "#090A0D",
      },
      frontStyle: "header_band",
      frontOverlayStyle: "solid_bar",
      frontOverlayOpacity: 0.88,
      finishStyle: "glossy",
      casePlasticColor: "#14161c",
      borderFrame: "thin",
      backPattern: "none",
    },
  },
  {
    id: "steelbook_metallic",
    patch: {
      paletteMode: "custom",
      palette: {
        surface: "#181B22",
        surfaceAlt: "#232834",
        accent: "#E2E8F0",
        textPrimary: "#F8FAFC",
        textMuted: "#94A3B8",
        badgeBg: "#E2E8F0",
        badgeText: "#0F172A",
      },
      frontStyle: "full_bleed",
      frontOverlayStyle: "minimal",
      frontOverlayOpacity: 0.55,
      finishStyle: "metallic",
      casePlasticColor: "#272b36",
      borderFrame: "thin",
      backPattern: "scanlines",
    },
  },
  {
    id: "archival_museum",
    patch: {
      paletteMode: "archival_paper",
      palette: {
        surface: "#F4F0E8",
        surfaceAlt: "#E8E2D6",
        accent: "#B45309",
        textPrimary: "#111318",
        textMuted: "#525866",
        badgeBg: "#B45309",
        badgeText: "#FAFAFC",
      },
      frontStyle: "header_band",
      frontOverlayStyle: "solid_bar",
      frontOverlayOpacity: 0.88,
      finishStyle: "matte",
      casePlasticColor: "#cbd5e1",
      borderFrame: "double",
      backPattern: "grid",
    },
  },
  {
    id: "holo_limited",
    patch: {
      paletteMode: "custom",
      palette: {
        surface: "#0B0A14",
        surfaceAlt: "#171429",
        accent: "#EC4899",
        textPrimary: "#FDF4FF",
        textMuted: "#C4B5FD",
        badgeBg: "#EC4899",
        badgeText: "#FFFFFF",
      },
      frontStyle: "full_bleed",
      frontOverlayStyle: "gradient",
      frontOverlayOpacity: 0.68,
      finishStyle: "holographic",
      casePlasticColor: "#d97706",
      borderFrame: "retro_corner",
      backPattern: "dots",
    },
  },
];

export function defaultCasePlasticColor(template: BoxArtTemplate): string {
  switch (template) {
    case "bluray_case":
      return "#0b3d91";
    case "dvd_case":
      return "#14161c";
    case "cd_jewel":
      return "#cbd5e1";
    case "game_card":
    case "papercraft_insert":
    case "sticker_sheet":
      return "#181b22";
  }
}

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
        originYMm: 20,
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
        originYMm: 9,
        landscape: true,
      };
    case "cd_jewel":
      return {
        template,
        pageWidthMm: 210,
        pageHeightMm: 297,
        trimWidthMm: 150,
        trimHeightMm: 252,
        bleedMm: 3,
        spineWidthMm: 6.5,
        frontWidthMm: 120,
        backWidthMm: 137,
        originXMm: 30,
        originYMm: 18,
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
    case "papercraft_insert": {
      const tri = PHYSICAL_SPECS.triFold;
      return {
        template,
        pageWidthMm: 297,
        pageHeightMm: 210,
        trimWidthMm: tri.totalWidthMm,
        trimHeightMm: tri.totalHeightMm,
        bleedMm: 3,
        spineWidthMm: tri.baseWidthMm,
        frontWidthMm: tri.outerWidthMm,
        backWidthMm: tri.innerWidthMm,
        originXMm: (297 - tri.totalWidthMm) / 2,
        originYMm: 20,
        landscape: true,
      };
    }
    case "sticker_sheet":
      return {
        template,
        pageWidthMm: 210,
        pageHeightMm: 297,
        trimWidthMm: 176,
        trimHeightMm: 238,
        bleedMm: 2,
        spineWidthMm: 0,
        frontWidthMm: 84,
        backWidthMm: 84,
        originXMm: 17,
        originYMm: 24,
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

export function cloneTransform(t?: Partial<ImageSlotTransform> | null): ImageSlotTransform {
  return { ...DEFAULT_IMAGE_TRANSFORM, ...(t ?? {}) };
}

export function normalizeBoxArtDesign(raw: Partial<BoxArtDesign>): BoxArtDesign {
  const base = buildAutoDesign(null, raw.catalogNumber ?? "#001", raw.template ?? "bluray_case");
  const coverT = cloneTransform(raw.coverTransform ?? {
    zoom: raw.coverZoom ?? 1,
    offsetX: raw.coverOffsetX ?? 0,
    offsetY: raw.coverOffsetY ?? 0,
  });
  const heroT = cloneTransform(raw.heroTransform ?? {
    zoom: raw.heroZoom ?? 1,
    offsetX: raw.heroOffsetX ?? 0,
    offsetY: raw.heroOffsetY ?? 0,
  });
  return {
    ...base,
    ...raw,
    coverTransform: coverT,
    heroTransform: heroT,
    logoTransform: cloneTransform(raw.logoTransform ?? { fitMode: "contain" }),
    showLogo: raw.showLogo ?? true,
    backBgImagePath: raw.backBgImagePath ?? null,
    backBgTransform: cloneTransform(raw.backBgTransform),
    screenshotPaths: Array.isArray(raw.screenshotPaths) ? raw.screenshotPaths : [],
    screenshotTransforms: Array.isArray(raw.screenshotTransforms)
      ? raw.screenshotTransforms.map((t) => cloneTransform(t))
      : [],
    showScreenshots: raw.showScreenshots ?? true,
    spineImagePath: raw.spineImagePath ?? null,
    spineTransform: cloneTransform(raw.spineTransform),
    discImagePath: raw.discImagePath ?? null,
    discTransform: cloneTransform(raw.discTransform),
    fontFamily: raw.fontFamily ?? "sans",
    frontOverlayStyle: raw.frontOverlayStyle ?? "gradient",
    frontOverlayOpacity: raw.frontOverlayOpacity ?? 0.72,
    ageRating: raw.ageRating ?? null,
    editionBadge: raw.editionBadge ?? null,
    featureTags: Array.isArray(raw.featureTags) ? raw.featureTags : [],
    casePlasticColor:
      raw.casePlasticColor ?? defaultCasePlasticColor(raw.template ?? "bluray_case"),
    finishStyle: raw.finishStyle ?? "glossy",
    borderFrame: raw.borderFrame ?? "none",
    backPattern: raw.backPattern ?? "none",
    mediaHolder: raw.mediaHolder ?? "optical_disc",
    usbCradle: {
      connector: raw.usbCradle?.connector ?? "usb_a",
      bodyWidthMm:
        raw.usbCradle?.bodyWidthMm ?? PHYSICAL_SPECS.mediaHolder.usbDefaultWidthMm,
      bodyThicknessMm:
        raw.usbCradle?.bodyThicknessMm ??
        PHYSICAL_SPECS.mediaHolder.usbDefaultThicknessMm,
      bodyLengthMm:
        raw.usbCradle?.bodyLengthMm ?? PHYSICAL_SPECS.mediaHolder.usbDefaultLengthMm,
    },
    microSdBackupSlot: raw.microSdBackupSlot ?? false,
  };
}

export function getSlotTransform(design: BoxArtDesign, slot: ImageSlotId): ImageSlotTransform {
  switch (slot) {
    case "cover":
      return design.coverTransform;
    case "hero":
      return design.heroTransform;
    case "logo":
      return design.logoTransform;
    case "back_bg":
      return design.backBgTransform;
    case "spine":
      return design.spineTransform;
    case "disc":
      return design.discTransform;
    case "screenshot_0":
      return design.screenshotTransforms[0] ?? DEFAULT_IMAGE_TRANSFORM;
    case "screenshot_1":
      return design.screenshotTransforms[1] ?? DEFAULT_IMAGE_TRANSFORM;
    case "screenshot_2":
      return design.screenshotTransforms[2] ?? DEFAULT_IMAGE_TRANSFORM;
  }
}

export function getSlotImagePath(design: BoxArtDesign, slot: ImageSlotId): string | null {
  switch (slot) {
    case "cover":
      return design.coverImagePath;
    case "hero":
      return design.heroImagePath;
    case "logo":
      return design.logoImagePath;
    case "back_bg":
      return design.backBgImagePath;
    case "spine":
      return design.spineImagePath;
    case "disc":
      return design.discImagePath;
    case "screenshot_0":
      return design.screenshotPaths[0] ?? null;
    case "screenshot_1":
      return design.screenshotPaths[1] ?? null;
    case "screenshot_2":
      return design.screenshotPaths[2] ?? null;
  }
}

export function patchSlotTransform(
  design: BoxArtDesign,
  slot: ImageSlotId,
  patch: Partial<ImageSlotTransform>,
): Partial<BoxArtDesign> {
  const next = { ...getSlotTransform(design, slot), ...patch };
  switch (slot) {
    case "cover":
      return {
        coverTransform: next,
        coverZoom: next.zoom,
        coverOffsetX: next.offsetX,
        coverOffsetY: next.offsetY,
      };
    case "hero":
      return {
        heroTransform: next,
        heroZoom: next.zoom,
        heroOffsetX: next.offsetX,
        heroOffsetY: next.offsetY,
      };
    case "logo":
      return { logoTransform: next };
    case "back_bg":
      return { backBgTransform: next };
    case "spine":
      return { spineTransform: next };
    case "disc":
      return { discTransform: next };
    case "screenshot_0":
    case "screenshot_1":
    case "screenshot_2": {
      const idx = slot === "screenshot_0" ? 0 : slot === "screenshot_1" ? 1 : 2;
      const arr = [0, 1, 2].map((i) =>
        cloneTransform(design.screenshotTransforms[i]),
      );
      arr[idx] = next;
      return { screenshotTransforms: arr };
    }
  }
}

export function patchSlotImagePath(
  design: BoxArtDesign,
  slot: ImageSlotId,
  path: string | null,
): Partial<BoxArtDesign> {
  switch (slot) {
    case "cover":
      return { coverImagePath: path };
    case "hero":
      return { heroImagePath: path };
    case "logo":
      return { logoImagePath: path };
    case "back_bg":
      return { backBgImagePath: path };
    case "spine":
      return { spineImagePath: path };
    case "disc":
      return { discImagePath: path };
    case "screenshot_0":
    case "screenshot_1":
    case "screenshot_2": {
      const idx = slot === "screenshot_0" ? 0 : slot === "screenshot_1" ? 1 : 2;
      const next = [...design.screenshotPaths];
      while (next.length <= idx) next.push("");
      if (path) {
        next[idx] = path;
      } else {
        next[idx] = "";
      }
      // Trim trailing empty strings while preserving explicit indices up to last non-empty
      while (next.length > 0 && !next[next.length - 1]) {
        next.pop();
      }
      return { screenshotPaths: next.filter(Boolean) };
    }
  }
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

  const localGalleryScreenshots = (meta?.galleryAssets ?? [])
    .filter((a) => (a.kind === "screenshot" || a.kind === "background") && Boolean(a.localPath))
    .map((a) => a.localPath as string)
    .slice(0, 3);

  return {
    schemaVersion: 2,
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
    coverTransform: { ...DEFAULT_IMAGE_TRANSFORM },
    heroTransform: { ...DEFAULT_IMAGE_TRANSFORM },
    logoTransform: { ...DEFAULT_IMAGE_TRANSFORM, fitMode: "contain" },
    showLogo: true,
    backBgImagePath: null,
    backBgTransform: { ...DEFAULT_IMAGE_TRANSFORM },
    screenshotPaths: localGalleryScreenshots,
    screenshotTransforms: localGalleryScreenshots.map(() => ({ ...DEFAULT_IMAGE_TRANSFORM })),
    showScreenshots: true,
    spineImagePath: null,
    spineTransform: { ...DEFAULT_IMAGE_TRANSFORM },
    discImagePath: null,
    discTransform: { ...DEFAULT_IMAGE_TRANSFORM },
    fontFamily: "sans",
    frontOverlayStyle: "gradient",
    frontOverlayOpacity: 0.72,
    ageRating: null,
    editionBadge: null,
    featureTags: ["BLAKE3", "OFFLINE ARCHIVE"],
    casePlasticColor: defaultCasePlasticColor(template),
    finishStyle: "glossy",
    borderFrame: "none",
    backPattern: "none",
    mediaHolder: "optical_disc",
    usbCradle: {
      connector: "usb_a",
      bodyWidthMm: PHYSICAL_SPECS.mediaHolder.usbDefaultWidthMm,
      bodyThicknessMm: PHYSICAL_SPECS.mediaHolder.usbDefaultThicknessMm,
      bodyLengthMm: PHYSICAL_SPECS.mediaHolder.usbDefaultLengthMm,
    },
    microSdBackupSlot: false,
  };
}
