import {
  PHYSICAL_SPECS,
  type BoxArtDesign,
  type BoxArtTemplate,
  type TemplateGeometry,
} from "../../types/ipc";

export interface RectMm {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface FrontLayoutMetrics {
  u: number;
  pad: number;
  headerH: number;
  headerFont: number;
  headerStoreFont: number;
  headerCompact: boolean;
  artY: number;
  artH: number;
  footerH: number;
  overlayH: number;
  titleFont: number;
  titleY: number;
  maxTitleChars: number;
  subFont: number;
  subY: number;
  maxSubChars: number;
  badgeFont: number;
  badgeH: number;
  badgeRowY: number;
  storeBadgeRect: RectMm | null;
  catalogPos: { x: number; y: number } | null;
  ageRatingRect: RectMm | null;
  ageRatingFont: number;
  editionBadgeRect: RectMm | null;
  editionBadgeFont: number;
  logoBox: RectMm;
  placeholderBox: RectMm;
}

export interface SpineLayoutMetrics {
  isNarrow: boolean;
  cx: number;
  topAccentH: number;
  csFont: number;
  csY: number;
  catalogFont: number;
  catalogY: number | null;
  volumeFont: number;
  volumeY: number;
  storeBadgeRect: RectMm | null;
  storeFont: number;
  storeMaxChars: number;
  titleFont: number;
  titleTopY: number;
  titleBottomY: number;
  titleAnchorY: number;
  titleCentered: boolean;
  titleText: string;
}

export interface BackLayoutMetrics {
  isCompact: boolean;
  isMedium: boolean;
  pad: number;
  innerW: number;
  heroRect: RectMm | null;
  heroTitleFont: number;
  heroMaxChars: number;
  plainTitlePos: { x: number; y: number; font: number; maxChars: number } | null;
  metaPos: { x: number; y: number; font: number; maxChars: number } | null;
  descBox: RectMm | null;
  descFont: number;
  descLineH: number;
  descMaxLines: number;
  descMaxCharsPerLine: number;
  shotsBox: { y: number; shotW: number; shotH: number; gap: number } | null;
  tagsY: number | null;
  tagH: number;
  tagFont: number;
  bottomBlockY: number;
  bottomBlockH: number;
  tableRect: RectMm | null;
  specFont: number;
  rowStep: number;
  maxRows: number;
  valColX: number;
  maxValChars: number;
  qrRect: RectMm | null;
  verifyLabelPos: { x: number; y: number; font: number; maxChars: number } | null;
}

export interface StickerSlotMetrics {
  index: number;
  kindKey: string;
  rect: RectMm;
  coverRect: RectMm | null;
  qrRect: RectMm | null;
  textStartX: number;
  textMaxW: number;
  kindFont: number;
  kindMaxChars: number;
  titleFont: number;
  titleMaxChars: number;
  metaFont: number;
  metaMaxChars: number;
}

export const CALIBRATION_RULER_SPEC = PHYSICAL_SPECS.calibrationRuler;

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

export function getCropMarkBoxes(geom: TemplateGeometry): RectMm[] {
  if (geom.template === "cd_jewel") {
    const cdLay = PHYSICAL_SPECS.cdJewelLayout;
    const frontX = (geom.pageWidthMm - cdLay.bookletSizeMm) * 0.5;
    const trayX = (geom.pageWidthMm - cdLay.trayWidthMm) * 0.5;
    return [
      { x: frontX, y: geom.originYMm, w: cdLay.bookletSizeMm, h: cdLay.bookletSizeMm },
      {
        x: trayX,
        y: geom.originYMm + cdLay.trayOffsetYMm,
        w: cdLay.trayWidthMm,
        h: cdLay.trayHeightMm,
      },
    ];
  }
  return [
    {
      x: geom.originXMm,
      y: geom.originYMm,
      w: geom.trimWidthMm,
      h: geom.trimHeightMm,
    },
  ];
}

export function wrapPlainLines(
  text: string,
  maxCharsPerLine: number,
  maxLines: number,
): string[] {
  if (maxLines <= 0 || maxCharsPerLine <= 2) return [];
  const words = text.split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let cur = "";

  for (const word of words) {
    const candidate = cur ? `${cur} ${word}` : word;
    if (candidate.length <= maxCharsPerLine) {
      cur = candidate;
    } else {
      if (cur) {
        lines.push(cur);
        if (lines.length >= maxLines) break;
      }
      if (word.length > maxCharsPerLine) {
        cur = word.slice(0, maxCharsPerLine);
      } else {
        cur = word;
      }
    }
  }
  if (cur && lines.length < maxLines) {
    lines.push(cur);
  }
  if (lines.length === maxLines && words.length > 0) {
    const joinedLen = lines.join(" ").length;
    if (joinedLen + 2 < text.trim().length) {
      const last = lines[maxLines - 1];
      if (last.length > 2) {
        lines[maxLines - 1] = `${last.slice(0, last.length - 1)}…`;
      }
    }
  }
  return lines;
}

export function computeFrontLayout(
  panelW: number,
  panelH: number,
  design: BoxArtDesign,
  storeLabel: string,
  originX = 0,
  originY = 0,
): FrontLayoutMetrics {
  const bd = PHYSICAL_SPECS.templates.blurayCase;
  const u = clamp(Math.min(panelW / bd.frontWidthMm, panelH / bd.trimHeightMm), 0.48, 1.0);
  const pad = Math.max(3.2, 5.0 * u);

  const headerH = design.frontStyle === "header_band" ? Math.max(7.0, 11.5 * u) : 0;
  const headerFont = Math.max(1.85, 3.0 * u);
  const headerStoreFont = Math.max(1.6, 2.4 * u);
  const headerCompact = panelW < 85;
  const artY = originY + headerH;
  const artH = Math.max(20, panelH - headerH);

  const hasSub = Boolean(design.subtitle?.trim());
  const titleFont = Math.max(2.4, 3.8 * u);
  const subFont = Math.max(1.7, 2.5 * u);
  const subStep = hasSub ? Math.max(2.9, 4.0 * u) : 0;
  const titleStep = Math.max(3.6, 5.4 * u);
  const badgeFont = Math.max(1.55, 2.2 * u);
  const badgeH = Math.max(4.0, 5.4 * u);
  const hasLeftBadgeRow = design.showStoreBadge || design.showCatalogNumber;

  const subY = originY + panelH - pad * 0.55;
  const titleY = subY - (hasSub ? subStep : 0);
  const badgeRowY = titleY - titleStep - (hasLeftBadgeRow ? badgeH * 0.85 : 0);

  const upperStore = storeLabel.toUpperCase();
  const maxStoreBadgeW = panelW * 0.42;
  const storeBadgeW = clamp(upperStore.length * badgeFont * 0.68 + 3.2, 10 * u, maxStoreBadgeW);
  const storeBadgeRect = design.showStoreBadge
    ? { x: originX + pad, y: badgeRowY, w: storeBadgeW, h: badgeH }
    : null;

  const catStartX = originX + pad + (storeBadgeRect ? storeBadgeRect.w + 2.0 : 0);
  const catalogEstW = design.showCatalogNumber ? design.catalogNumber.length * badgeFont * 0.68 + 2.0 : 0;
  const catalogPos = design.showCatalogNumber
    ? { x: catStartX, y: badgeRowY + badgeH * 0.72 }
    : null;

  const edText = design.editionBadge?.trim() ?? "";
  let editionBadgeRect: RectMm | null = null;
  const editionBadgeFont = Math.max(1.55, 2.1 * u);
  if (edText) {
    const edW = clamp(edText.length * editionBadgeFont * 0.72 + 4.8, 14 * u, panelW * 0.58);
    const edH = Math.max(4.0, 5.6 * u);
    editionBadgeRect = {
      x: originX + panelW - pad - edW,
      y: artY + pad,
      w: edW,
      h: edH,
    };
  }

  const ageText = design.ageRating?.trim() ?? "";
  const ageRatingFont = Math.max(1.5, 2.0 * u);
  let ageRatingRect: RectMm | null = null;
  if (ageText) {
    const rw = clamp(ageText.length * ageRatingFont * 0.7 + 4.0, 10.5 * u, 24 * u);
    const rh = Math.max(4.2, 5.8 * u);
    const leftEndX = catStartX + (design.showCatalogNumber ? catalogEstW : 0);
    const rxBottom = originX + panelW - pad - rw;
    const fitsBottomRow = hasLeftBadgeRow ? leftEndX + 2.5 <= rxBottom : true;

    if (fitsBottomRow) {
      ageRatingRect = {
        x: rxBottom,
        y: hasLeftBadgeRow ? badgeRowY - (rh - badgeH) * 0.5 : titleY - titleStep - rh,
        w: rw,
        h: rh,
      };
    } else {
      ageRatingRect = {
        x: originX + pad,
        y: artY + pad,
        w: rw,
        h: rh,
      };
    }
  }

  const footerTop = Math.min(
    titleY - titleStep,
    hasLeftBadgeRow ? badgeRowY : titleY - titleStep,
    ageRatingRect && ageRatingRect.y > artY + artH * 0.4 ? ageRatingRect.y : panelH,
  );
  const footerH = clamp(originY + panelH - footerTop + pad * 0.8, 11, panelH * 0.42);
  const overlayH =
    design.frontOverlayStyle === "minimal"
      ? footerH * 0.85
      : design.frontOverlayStyle === "solid_bar"
        ? footerH + 1.0
        : footerH + 4.0;

  const topReserve =
    pad + Math.max(editionBadgeRect ? editionBadgeRect.h + 2.0 : 0, ageRatingRect && ageRatingRect.y <= artY + pad + 1 ? ageRatingRect.h + 2.0 : 0);
  const logoH = clamp(artH * 0.14, 8.5, 18.0);
  const logoW = Math.min(panelW - pad * 2, 68 * u);
  const logoY = Math.max(
    artY + topReserve,
    originY + panelH - footerH - logoH - 2.0,
  );
  const logoBox: RectMm = {
    x: originX + pad,
    y: logoY,
    w: logoW,
    h: Math.max(6, Math.min(logoH, originY + panelH - footerH - logoY - 1.5)),
  };

  const placeholderBox: RectMm = {
    x: originX + pad,
    y: artY + topReserve,
    w: Math.max(10, panelW - pad * 2),
    h: Math.max(10, artH - topReserve - footerH - pad),
  };

  return {
    u,
    pad,
    headerH,
    headerFont,
    headerStoreFont,
    headerCompact,
    artY,
    artH,
    footerH,
    overlayH,
    titleFont,
    titleY,
    maxTitleChars: Math.max(12, Math.floor((panelW - pad * 2) / (titleFont * 0.58))),
    subFont,
    subY,
    maxSubChars: Math.max(14, Math.floor((panelW - pad * 2) / (subFont * 0.54))),
    badgeFont,
    badgeH,
    badgeRowY,
    storeBadgeRect,
    catalogPos,
    ageRatingRect,
    ageRatingFont,
    editionBadgeRect,
    editionBadgeFont,
    logoBox,
    placeholderBox,
  };
}

export function computeSpineLayout(
  panelW: number,
  panelH: number,
  design: BoxArtDesign,
  storeLabel: string,
  originX = 0,
  originY = 0,
): SpineLayoutMetrics {
  const isNarrow = panelW < 10.0;
  const cx = originX + panelW * 0.5;
  const topAccentH = isNarrow ? 1.8 : 2.2;
  const csFont = isNarrow ? 1.55 : 2.1;
  const csY = originY + (isNarrow ? 6.0 : 7.5);
  const catalogFont = 1.85;
  const catalogY = !isNarrow && design.showCatalogNumber ? originY + 13.5 : null;

  const volumeFont = isNarrow ? 1.45 : 1.95;
  const volumeY = originY + panelH - (isNarrow ? 2.5 : 3.2);

  const storePadX = isNarrow ? 1.0 : 2.2;
  const storeH = isNarrow ? 4.0 : 5.0;
  const storeY = volumeY - (isNarrow ? 7.0 : 9.2);
  const storeBadgeRect = design.showStoreBadge
    ? {
        x: originX + storePadX,
        y: storeY,
        w: Math.max(3.6, panelW - storePadX * 2),
        h: storeH,
      }
    : null;
  const storeFont = isNarrow ? 1.25 : 1.7;
  const storeMaxChars = isNarrow ? 4 : 6;

  const topReserve = isNarrow ? csY + 3.0 : (catalogY ?? csY) + 5.0;
  const bottomReserve = storeBadgeRect ? storeBadgeRect.y - 3.5 : volumeY - 4.0;
  const titleFont = clamp(panelW * 0.34, 2.15, 3.15);
  const availH = Math.max(12, bottomReserve - topReserve);
  const maxTitleChars = Math.max(8, Math.floor(availH / (titleFont * 0.58)));

  const rawTitle =
    isNarrow && design.showCatalogNumber
      ? `${design.catalogNumber} · ${design.title}`
      : design.title;
  const titleText =
    rawTitle.length > maxTitleChars ? `${rawTitle.slice(0, maxTitleChars - 1)}…` : rawTitle;

  const centered = design.spineAlignment !== "top";
  const titleAnchorY = centered ? (topReserve + bottomReserve) * 0.5 : topReserve + 1.5;

  void storeLabel;
  return {
    isNarrow,
    cx,
    topAccentH,
    csFont,
    csY,
    catalogFont,
    catalogY,
    volumeFont,
    volumeY,
    storeBadgeRect,
    storeFont,
    storeMaxChars,
    titleFont,
    titleTopY: topReserve,
    titleBottomY: bottomReserve,
    titleAnchorY,
    titleCentered: centered,
    titleText,
  };
}

export function computeBackLayout(
  panelW: number,
  panelH: number,
  design: BoxArtDesign,
  visibleShotCount: number,
  hasMetaLine: boolean,
  originX = 0,
  originY = 0,
): BackLayoutMetrics {
  const isCompact = panelW < 80 || panelH < 105;
  const isMedium = !isCompact && (panelW < 110 || panelH < 135);
  const pad = isCompact ? 3.5 : isMedium ? 5.0 : 6.5;
  const innerW = Math.max(16, panelW - pad * 2);

  // Reserve Bottom Specs + QR Zone First
  const qrSize = !design.showQrCode ? 0 : isCompact ? 14.0 : isMedium ? 18.5 : 23.0;
  const qrGap = design.showQrCode ? (isCompact ? 2.5 : isMedium ? 3.0 : 4.0) : 0;
  const tableW = design.showQrCode ? Math.max(14, innerW - qrSize - qrGap) : innerW;
  const specFont = isCompact ? 1.48 : isMedium ? 1.82 : 2.05;
  const rowStep = isCompact ? 3.2 : isMedium ? 4.1 : 4.8;
  const maxRows = isCompact ? 4 : isMedium ? 5 : 6;
  const keyColW = isCompact ? 13.0 : isMedium ? 17.5 : 21.0;
  const valColW = Math.max(6, tableW - keyColW - 3.0);
  const maxValChars = Math.max(5, Math.floor(valColW / (specFont * 0.62)));

  const tableNeededH = design.showSpecsTable ? maxRows * rowStep + 3.6 : 0;
  const verifyFont = isCompact ? 1.3 : 1.7;
  const qrNeededH = design.showQrCode ? qrSize + verifyFont + 1.8 : 0;
  const bottomBlockH = Math.max(tableNeededH, qrNeededH);
  const bottomBlockY = originY + panelH - pad - bottomBlockH;
  const maxUpperY = bottomBlockY - (isCompact ? 2.2 : 3.2);

  let cursorY = originY + pad;

  // Hero Strip or Plain Title
  let heroRect: RectMm | null = null;
  let plainTitlePos: BackLayoutMetrics["plainTitlePos"] = null;
  const heroTitleFont = isCompact ? 2.3 : isMedium ? 3.0 : 3.6;
  const heroMaxChars = Math.max(12, Math.floor((innerW - 4) / (heroTitleFont * 0.58)));

  if (design.showHeroStrip) {
    const heroH = clamp(
      panelH * (isCompact ? 0.18 : isMedium ? 0.2 : 0.22),
      isCompact ? 12.5 : isMedium ? 18.0 : 25.0,
      isCompact ? 17.0 : isMedium ? 26.0 : 36.0,
    );
    heroRect = { x: originX + pad, y: cursorY, w: innerW, h: heroH };
    cursorY += heroH + (isCompact ? 2.2 : 3.6);
  } else {
    const tFont = isCompact ? 2.8 : isMedium ? 3.5 : 4.1;
    plainTitlePos = {
      x: originX + pad,
      y: cursorY + tFont + 1.2,
      font: tFont,
      maxChars: Math.max(12, Math.floor(innerW / (tFont * 0.58))),
    };
    cursorY += tFont + (isCompact ? 3.2 : 5.0);
  }

  // Meta Line
  let metaPos: BackLayoutMetrics["metaPos"] = null;
  const metaFont = isCompact ? 1.55 : isMedium ? 2.0 : 2.35;
  const metaStep = metaFont + (isCompact ? 1.8 : 2.6);
  if (hasMetaLine && cursorY + metaStep <= maxUpperY) {
    metaPos = {
      x: originX + pad,
      y: cursorY + metaFont + 0.4,
      font: metaFont,
      maxChars: Math.max(12, Math.floor(innerW / (metaFont * 0.6))),
    };
    cursorY += metaStep;
  }

  // Budget middle area between Synopsis, Screenshots, and Feature Tags strictly <= maxUpperY
  const availMid = Math.max(0, maxUpperY - cursorY);
  const tagH = isCompact ? 3.6 : 4.4;
  const tagFont = isCompact ? 1.35 : 1.75;
  const wantTags = design.featureTags.filter((s) => s.trim()).length > 0;
  const tagsNeed = wantTags ? tagH + 1.8 : 0;

  const shotGap = isCompact ? 1.8 : 2.4;
  const wantShots = design.showScreenshots && visibleShotCount > 0 && !isCompact;
  const shotW = wantShots ? (innerW - shotGap * (visibleShotCount - 1)) / visibleShotCount : 0;
  const desiredShotH = wantShots ? Math.min(isMedium ? 14.0 : 19.0, shotW * 0.56) : 0;

  let shotsH = 0;
  if (wantShots && availMid >= desiredShotH + tagsNeed + (design.showDescription ? 10.0 : 2.0)) {
    shotsH = desiredShotH;
  }

  const descFont = isCompact ? 1.7 : isMedium ? 2.1 : 2.45;
  const descLineH = descFont * 1.42;
  let descBox: RectMm | null = null;
  let descMaxLines = 0;
  const descMaxCharsPerLine = Math.max(16, Math.floor(innerW / (descFont * 0.54)));

  if (design.showDescription) {
    const descAvail = Math.max(0, maxUpperY - cursorY - (shotsH > 0 ? shotsH + 2.4 : 0) - tagsNeed - 1.2);
    descMaxLines = Math.min(isCompact ? 4 : 6, Math.floor(descAvail / descLineH));
    if (descMaxLines >= 1) {
      const boxH = descMaxLines * descLineH + 1.2;
      descBox = { x: originX + pad, y: cursorY, w: innerW, h: boxH };
      cursorY += boxH + (isCompact ? 1.2 : 2.0);
    }
  }

  let shotsBox: BackLayoutMetrics["shotsBox"] = null;
  if (shotsH > 0 && cursorY + shotsH <= maxUpperY - tagsNeed) {
    shotsBox = { y: cursorY, shotW, shotH: shotsH, gap: shotGap };
    cursorY += shotsH + 2.6;
  }

  let tagsY: number | null = null;
  if (wantTags && cursorY + tagH <= maxUpperY) {
    tagsY = cursorY;
  }

  const tableRect =
    design.showSpecsTable && bottomBlockH > 8
      ? {
          x: originX + pad,
          y: bottomBlockY,
          w: tableW,
          h: bottomBlockH,
        }
      : null;

  const qrRect = design.showQrCode
    ? {
        x: originX + panelW - pad - qrSize,
        y: originY + panelH - pad - qrNeededH,
        w: qrSize,
        h: qrSize,
      }
    : null;

  const verifyLabelPos = qrRect
    ? {
        x: qrRect.x,
        y: qrRect.y + qrRect.h + verifyFont + 1.0,
        font: verifyFont,
        maxChars: Math.max(6, Math.floor(qrRect.w / (verifyFont * 0.6))),
      }
    : null;

  return {
    isCompact,
    isMedium,
    pad,
    innerW,
    heroRect,
    heroTitleFont,
    heroMaxChars,
    plainTitlePos,
    metaPos,
    descBox,
    descFont,
    descLineH,
    descMaxLines,
    descMaxCharsPerLine,
    shotsBox,
    tagsY,
    tagH,
    tagFont,
    bottomBlockY,
    bottomBlockH,
    tableRect,
    specFont,
    rowStep,
    maxRows,
    valColX: originX + pad + keyColW,
    maxValChars,
    qrRect,
    verifyLabelPos,
  };
}

export function computeStickerSlots(
  x0: number,
  y0: number,
  design: BoxArtDesign,
  hasCover: boolean,
): StickerSlotMetrics[] {
  const stk = PHYSICAL_SPECS.stickerSheet;
  const keyMap: Record<string, string> = {
    usb_spine_a: "views.print.canvas.stickers.usbSpineA",
    usb_spine_b: "views.print.canvas.stickers.usbSpineB",
    microsd_a: "views.print.canvas.stickers.microsdA",
    microsd_b: "views.print.canvas.stickers.microsdB",
    disc_seal_a: "views.print.canvas.stickers.discSealA",
    disc_seal_b: "views.print.canvas.stickers.discSealB",
  };

  return stk.zones.map((zone, index) => {
    const dx = zone.xMm - stk.originXMm;
    const dy = zone.yMm - stk.originYMm;
    const rect: RectMm = { x: x0 + dx, y: y0 + dy, w: zone.wMm, h: zone.hMm };
    const isTall = rect.h >= 55;
    const accentW = stk.accentBarWidthMm;
    const coverRect =
      isTall && hasCover
        ? {
            x: rect.x + accentW + 3.5,
            y: rect.y + 6,
            w: stk.coverThumbWMm,
            h: stk.coverThumbHMm,
          }
        : null;
    const qrSize = design.showQrCode ? (isTall ? stk.tallQrMm : stk.shortQrMm) : 0;
    const qrRect =
      qrSize > 0
        ? {
            x: rect.x + rect.w - qrSize - 4,
            y: rect.y + (rect.h - qrSize) * 0.5,
            w: qrSize,
            h: qrSize,
          }
        : null;

    const textStartX = coverRect ? coverRect.x + coverRect.w + 4.5 : rect.x + accentW + 4;
    const textEndX = qrRect ? qrRect.x - 3.5 : rect.x + rect.w - 4;
    const textMaxW = Math.max(16, textEndX - textStartX);

    const kindFont = isTall ? 2.3 : 1.85;
    const titleFont = isTall ? 4.0 : 2.9;
    const metaFont = isTall ? 2.4 : 1.95;

    return {
      index,
      kindKey: keyMap[zone.id] ?? zone.id,
      rect,
      coverRect,
      qrRect,
      textStartX,
      textMaxW,
      kindFont,
      kindMaxChars: Math.max(8, Math.floor(textMaxW / (kindFont * 0.62))),
      titleFont,
      titleMaxChars: Math.max(8, Math.floor(textMaxW / (titleFont * 0.58))),
      metaFont,
      metaMaxChars: Math.max(10, Math.floor(textMaxW / (metaFont * 0.6))),
    };
  });
}

export function getTemplateTrimBoxes(template: BoxArtTemplate, geom: TemplateGeometry): RectMm[] {
  return getCropMarkBoxes({ ...geom, template });
}
