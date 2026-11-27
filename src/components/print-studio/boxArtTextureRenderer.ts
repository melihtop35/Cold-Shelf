import type { TFunction } from "i18next";
import {
  formatBytes,
  PHYSICAL_SPECS,
  type BoxArtDesign,
  type ImageSlotTransform,
  type QrMatrixDto,
} from "../../types/ipc";
import { localizeBuildVersion, localizeMediaLabel } from "../../utils/i18nFormat";
import {
  computeBackLayout,
  computeFrontLayout,
  computeSpineLayout,
  computeStickerSlots,
  wrapPlainLines,
} from "./layoutMetrics";
import { DEFAULT_IMAGE_TRANSFORM } from "./templates";

export interface LoadedSlotImages {
  cover: HTMLImageElement | null;
  hero: HTMLImageElement | null;
  logo: HTMLImageElement | null;
  backBg: HTMLImageElement | null;
  spine: HTMLImageElement | null;
  disc: HTMLImageElement | null;
  screenshots: Array<HTMLImageElement | null>;
}

const IMAGE_CACHE = new Map<string, Promise<HTMLImageElement | null>>();
const IMAGE_CACHE_MAX = 64;

export function loadHtmlImage(src: string | null | undefined): Promise<HTMLImageElement | null> {
  if (!src || typeof Image === "undefined") return Promise.resolve(null);
  const cached = IMAGE_CACHE.get(src);
  if (cached) return cached;

  const promise = new Promise<HTMLImageElement | null>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => {
      IMAGE_CACHE.delete(src);
      resolve(null);
    };
    img.src = src;
  });

  if (IMAGE_CACHE.size >= IMAGE_CACHE_MAX) {
    const oldestKey = IMAGE_CACHE.keys().next().value;
    if (oldestKey !== undefined) {
      IMAGE_CACHE.delete(oldestKey);
    }
  }
  IMAGE_CACHE.set(src, promise);
  return promise;
}

export interface ComputedSlotImageRect {
  drawX: number;
  drawY: number;
  drawW: number;
  drawH: number;
  cx: number;
  cy: number;
}

export function computeSlotImageRect(
  iw: number,
  ih: number,
  rx: number,
  ry: number,
  rw: number,
  rh: number,
  t: ImageSlotTransform,
  mmToUnit = 1,
): ComputedSlotImageRect {
  const safeW = Math.max(1, iw);
  const safeH = Math.max(1, ih);
  const imgAspect = safeW / safeH;
  const boxAspect = Math.max(0.01, rw / Math.max(0.01, rh));
  const zoom = Math.max(0.35, Math.min(3.5, t.zoom || 1));

  let drawW: number;
  let drawH: number;
  if (t.fitMode === "contain") {
    if (imgAspect > boxAspect) {
      drawW = rw * zoom;
      drawH = drawW / imgAspect;
    } else {
      drawH = rh * zoom;
      drawW = drawH * imgAspect;
    }
  } else if (imgAspect > boxAspect) {
    drawH = rh * zoom;
    drawW = drawH * imgAspect;
  } else {
    drawW = rw * zoom;
    drawH = drawW / imgAspect;
  }

  const cx = rx + rw * 0.5 + (t.offsetX || 0) * mmToUnit;
  const cy = ry + rh * 0.5 + (t.offsetY || 0) * mmToUnit;

  return {
    drawX: cx - drawW * 0.5,
    drawY: cy - drawH * 0.5,
    drawW,
    drawH,
    cx,
    cy,
  };
}

function resolveFontStack(fontFamily: string): string {
  switch (fontFamily) {
    case "mono":
      return "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
    case "serif":
      return "Georgia, 'Times New Roman', serif";
    case "display":
      return "'Segoe UI', Impact, 'Arial Black', sans-serif";
    default:
      return "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif";
  }
}

export function drawTransformedImageToCanvas(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  rx: number,
  ry: number,
  rw: number,
  rh: number,
  t: ImageSlotTransform,
  mmToPx: number,
) {
  const iw = img.naturalWidth || img.width;
  const ih = img.naturalHeight || img.height;
  if (iw <= 0 || ih <= 0) return;

  const { drawW, drawH, cx, cy } = computeSlotImageRect(iw, ih, rx, ry, rw, rh, t, mmToPx);

  ctx.save();
  ctx.beginPath();
  ctx.rect(rx, ry, rw, rh);
  ctx.clip();

  ctx.globalAlpha = Math.max(0, Math.min(1, t.opacity ?? 1));
  if ("filter" in ctx) {
    const b = Math.round((t.brightness ?? 1) * 100);
    const c = Math.round((t.contrast ?? 1) * 100);
    const s = Math.round((t.saturation ?? 1) * 100);
    ctx.filter = `brightness(${b}%) contrast(${c}%) saturate(${s}%)`;
  }

  ctx.translate(cx, cy);
  if (Math.abs(t.rotationDeg || 0) > 0.05) {
    ctx.rotate(((t.rotationDeg || 0) * Math.PI) / 180);
  }
  ctx.scale(t.flipX ? -1 : 1, t.flipY ? -1 : 1);
  ctx.drawImage(img, -drawW * 0.5, -drawH * 0.5, drawW, drawH);
  ctx.restore();
}

function drawQrOnCanvas(
  ctx: CanvasRenderingContext2D,
  qrMatrix: QrMatrixDto | null,
  x: number,
  y: number,
  size: number,
) {
  ctx.fillStyle = "#F8FAFC";
  ctx.fillRect(x, y, size, size);
  if (!qrMatrix || qrMatrix.side <= 0) {
    ctx.fillStyle = "rgba(30, 41, 59, 0.25)";
    ctx.fillRect(x + size * 0.14, y + size * 0.14, size * 0.72, size * 0.72);
    return;
  }
  const pad = size * 0.06;
  const inner = Math.max(4, size - pad * 2);
  const cell = inner / qrMatrix.side;
  ctx.fillStyle = "#090A0D";
  for (let i = 0; i < qrMatrix.modules.length; i++) {
    if (!qrMatrix.modules[i]) continue;
    const r = Math.floor(i / qrMatrix.side);
    const c = i % qrMatrix.side;
    ctx.fillRect(x + pad + c * cell, y + pad + r * cell, cell * 1.04, cell * 1.04);
  }
}

function drawBorderFrameCanvas(
  ctx: CanvasRenderingContext2D,
  frame: string,
  accent: string,
  w: number,
  h: number,
  s: number,
) {
  if (frame === "thin") {
    ctx.strokeStyle = accent;
    ctx.lineWidth = 0.4 * s;
    ctx.strokeRect(2.5 * s, 2.5 * s, w - 5 * s, h - 5 * s);
  } else if (frame === "double") {
    ctx.strokeStyle = accent;
    ctx.lineWidth = 0.45 * s;
    ctx.strokeRect(2.2 * s, 2.2 * s, w - 4.4 * s, h - 4.4 * s);
    ctx.globalAlpha = 0.6;
    ctx.lineWidth = 0.22 * s;
    ctx.strokeRect(3.8 * s, 3.8 * s, w - 7.6 * s, h - 7.6 * s);
    ctx.globalAlpha = 1;
  } else if (frame === "retro_corner") {
    const m = 2.6 * s;
    const l = 8 * s;
    ctx.strokeStyle = accent;
    ctx.lineWidth = 0.6 * s;
    for (const [cx, sx] of [
      [m, 1],
      [w - m, -1],
    ] as const) {
      for (const [cy, sy] of [
        [m, 1],
        [h - m, -1],
      ] as const) {
        ctx.beginPath();
        ctx.moveTo(cx + sx * l, cy);
        ctx.lineTo(cx, cy);
        ctx.lineTo(cx, cy + sy * l);
        ctx.stroke();
      }
    }
  }
}

export function renderFrontCanvas(
  design: BoxArtDesign,
  images: LoadedSlotImages,
  t: TFunction,
  panelWmm = 129.5,
  panelHmm = 161,
): HTMLCanvasElement {
  const w = 1024;
  const h = Math.max(512, Math.round((panelHmm / panelWmm) * w));
  const s = w / panelWmm;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  const storeText = t(`stores.${design.store}`);
  const L = computeFrontLayout(panelWmm, panelHmm, design, storeText, 0, 0);
  const headerH = L.headerH * s;

  ctx.fillStyle = pal.surface;
  ctx.fillRect(0, 0, w, h);

  if (headerH > 0) {
    ctx.fillStyle = pal.surfaceAlt;
    ctx.fillRect(0, 0, w, headerH);
    ctx.fillStyle = pal.accent;
    ctx.fillRect(0, headerH - 0.7 * s, w, 0.7 * s);
    ctx.fillStyle = pal.accent;
    ctx.font = `bold ${L.headerFont * s}px ${font}`;
    ctx.fillText(
      L.headerCompact ? "COLDSHELF" : t("views.print.canvas.headerBand"),
      L.pad * s,
      L.headerH * 0.66 * s,
    );
    if (design.showStoreBadge) {
      ctx.fillStyle = pal.textPrimary;
      ctx.font = `${L.headerStoreFont * s}px monospace`;
      ctx.textAlign = "right";
      ctx.fillText(storeText.toUpperCase(), w - L.pad * s, L.headerH * 0.66 * s);
      ctx.textAlign = "left";
    }
  }

  const artY = headerH;
  const artH = h - headerH;
  if (images.cover) {
    drawTransformedImageToCanvas(
      ctx,
      images.cover,
      0,
      artY,
      w,
      artH,
      design.coverTransform ?? DEFAULT_IMAGE_TRANSFORM,
      s,
    );

    const ovAlpha = Math.max(0, Math.min(1, design.frontOverlayOpacity ?? 0.72));
    if (design.frontOverlayStyle === "minimal") {
      ctx.fillStyle = `rgba(9,10,13,${ovAlpha * 0.72})`;
      ctx.fillRect(0, h - L.overlayH * s, w, L.overlayH * s);
    } else if (design.frontOverlayStyle === "solid_bar") {
      ctx.save();
      ctx.globalAlpha = Math.max(0.88, ovAlpha);
      ctx.fillStyle = pal.surfaceAlt;
      ctx.fillRect(0, h - L.overlayH * s, w, L.overlayH * s);
      ctx.globalAlpha = 1;
      ctx.fillStyle = pal.accent;
      ctx.fillRect(0, h - (L.overlayH + 0.5) * s, w, 0.5 * s);
      ctx.restore();
    } else if (design.frontOverlayStyle !== "none") {
      const grad = ctx.createLinearGradient(0, h - L.overlayH * s, 0, h);
      grad.addColorStop(0, "rgba(9,10,13,0)");
      grad.addColorStop(0.35, `rgba(9,10,13,${ovAlpha * 0.65})`);
      grad.addColorStop(1, `rgba(9,10,13,${Math.min(0.95, ovAlpha + 0.15)})`);
      ctx.fillStyle = grad;
      ctx.fillRect(0, h - L.overlayH * s, w, L.overlayH * s);
    }
  } else {
    const pb = L.placeholderBox;
    ctx.fillStyle = pal.surfaceAlt;
    ctx.fillRect(pb.x * s, pb.y * s, pb.w * s, pb.h * s);
    ctx.fillStyle = pal.accent;
    ctx.fillRect(pb.x * s, pb.y * s, Math.max(1.5, 2.4 * L.u) * s, pb.h * s);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${Math.max(3.2, 5.6 * L.u) * s}px ${font}`;
    ctx.fillText(
      design.title.slice(0, L.maxTitleChars),
      (pb.x + L.pad + 1.5) * s,
      (pb.y + Math.min(18, pb.h * 0.35)) * s,
    );
    if (design.developer) {
      ctx.fillStyle = pal.textMuted;
      ctx.font = `${Math.max(2.0, 3.0 * L.u) * s}px ${font}`;
      ctx.fillText(
        design.developer.slice(0, L.maxSubChars),
        (pb.x + L.pad + 1.5) * s,
        (pb.y + Math.min(25, pb.h * 0.35 + 6.5 * L.u)) * s,
      );
    }
  }

  if (design.showLogo && images.logo) {
    const lb = L.logoBox;
    drawTransformedImageToCanvas(
      ctx,
      images.logo,
      lb.x * s,
      lb.y * s,
      lb.w * s,
      lb.h * s,
      { ...design.logoTransform, fitMode: design.logoTransform?.fitMode || "contain" },
      s,
    );
  }

  if (L.editionBadgeRect && design.editionBadge?.trim()) {
    const eb = L.editionBadgeRect;
    const txt = design.editionBadge.trim().toUpperCase().slice(0, 24);
    ctx.fillStyle = pal.badgeBg;
    ctx.fillRect(eb.x * s, eb.y * s, eb.w * s, eb.h * s);
    ctx.fillStyle = pal.badgeText;
    ctx.font = `bold ${L.editionBadgeFont * s}px ${font}`;
    ctx.textAlign = "center";
    ctx.fillText(txt, (eb.x + eb.w * 0.5) * s, (eb.y + eb.h * 0.7) * s);
    ctx.textAlign = "left";
  }

  if (L.ageRatingRect && design.ageRating?.trim()) {
    const ar = L.ageRatingRect;
    const txt = design.ageRating.trim().slice(0, 10);
    ctx.fillStyle = "rgba(15,17,22,0.92)";
    ctx.fillRect(ar.x * s, ar.y * s, ar.w * s, ar.h * s);
    ctx.strokeStyle = pal.accent;
    ctx.lineWidth = 0.24 * s;
    ctx.strokeRect(ar.x * s, ar.y * s, ar.w * s, ar.h * s);
    ctx.fillStyle = "#F5F7FA";
    ctx.font = `bold ${L.ageRatingFont * s}px monospace`;
    ctx.textAlign = "center";
    ctx.fillText(txt, (ar.x + ar.w * 0.5) * s, (ar.y + ar.h * 0.7) * s);
    ctx.textAlign = "left";
  }

  if (L.storeBadgeRect) {
    const sb = L.storeBadgeRect;
    ctx.fillStyle = pal.badgeBg;
    ctx.fillRect(sb.x * s, sb.y * s, sb.w * s, sb.h * s);
    ctx.fillStyle = pal.badgeText;
    ctx.font = `bold ${L.badgeFont * s}px ${font}`;
    ctx.textAlign = "center";
    ctx.fillText(storeText.toUpperCase(), (sb.x + sb.w * 0.5) * s, (sb.y + sb.h * 0.72) * s);
    ctx.textAlign = "left";
  }
  if (L.catalogPos) {
    ctx.fillStyle = pal.accent;
    ctx.font = `bold ${L.badgeFont * s}px monospace`;
    ctx.fillText(design.catalogNumber, L.catalogPos.x * s, L.catalogPos.y * s);
  }

  ctx.fillStyle = "#F5F7FA";
  ctx.font = `bold ${L.titleFont * s}px ${font}`;
  ctx.fillText(design.title.slice(0, L.maxTitleChars), L.pad * s, L.titleY * s);
  if (design.subtitle) {
    ctx.fillStyle = "#D1D5DB";
    ctx.font = `${L.subFont * s}px ${font}`;
    ctx.fillText(design.subtitle.slice(0, L.maxSubChars), L.pad * s, L.subY * s);
  }

  drawBorderFrameCanvas(ctx, design.borderFrame, pal.accent, w, h, s);
  return canvas;
}

export function renderSpineCanvas(
  design: BoxArtDesign,
  images: LoadedSlotImages,
  t: TFunction,
  spineWmm = 14,
  panelHmm = 161,
): HTMLCanvasElement {
  const h = 1024;
  const w = Math.max(72, Math.round((spineWmm / panelHmm) * h));
  const s = h / panelHmm;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  const storeText = t(`stores.${design.store}`).toUpperCase();
  const S = computeSpineLayout(spineWmm, panelHmm, design, storeText, 0, 0);

  ctx.fillStyle = pal.surfaceAlt;
  ctx.fillRect(0, 0, w, h);

  if (images.spine) {
    drawTransformedImageToCanvas(ctx, images.spine, 0, 0, w, h, design.spineTransform, s);
    ctx.fillStyle = pal.surfaceAlt;
    ctx.globalAlpha = 0.45;
    ctx.fillRect(0, 0, w, h);
    ctx.globalAlpha = 1;
  }

  ctx.fillStyle = pal.accent;
  ctx.fillRect(0, 0, w, S.topAccentH * s);

  ctx.textAlign = "center";
  ctx.fillStyle = pal.accent;
  ctx.font = `bold ${S.csFont * s}px monospace`;
  ctx.fillText("CS", S.cx * s, S.csY * s);

  if (S.catalogY !== null) {
    ctx.fillStyle = pal.textMuted;
    ctx.font = `${S.catalogFont * s}px monospace`;
    ctx.fillText(design.catalogNumber.slice(0, 6), S.cx * s, S.catalogY * s);
  }

  ctx.save();
  ctx.translate(S.cx * s, S.titleAnchorY * s);
  ctx.rotate(Math.PI * 0.5);
  ctx.textAlign = S.titleCentered ? "center" : "left";
  ctx.textBaseline = "middle";
  ctx.fillStyle = pal.textPrimary;
  ctx.font = `${design.spineTitleBold ? "bold " : ""}${S.titleFont * s}px ${font}`;
  ctx.fillText(S.titleText, 0, 0);
  ctx.restore();

  if (S.storeBadgeRect) {
    const sb = S.storeBadgeRect;
    ctx.fillStyle = pal.badgeBg;
    ctx.fillRect(sb.x * s, sb.y * s, sb.w * s, sb.h * s);
    ctx.fillStyle = pal.badgeText;
    ctx.font = `bold ${S.storeFont * s}px ${font}`;
    ctx.textAlign = "center";
    ctx.fillText(storeText.slice(0, S.storeMaxChars), S.cx * s, (sb.y + sb.h * 0.72) * s);
  }
  ctx.fillStyle = pal.textMuted;
  ctx.font = `${S.volumeFont * s}px monospace`;
  ctx.textAlign = "center";
  ctx.fillText(`${design.volumeIndex}/${design.totalVolumes}`, S.cx * s, S.volumeY * s);
  ctx.textAlign = "left";
  return canvas;
}

export function renderBackCanvas(
  design: BoxArtDesign,
  images: LoadedSlotImages,
  qrMatrix: QrMatrixDto | null,
  t: TFunction,
  panelWmm = 129.5,
  panelHmm = 161,
): HTMLCanvasElement {
  const w = 1024;
  const h = Math.max(512, Math.round((panelHmm / panelWmm) * w));
  const s = w / panelWmm;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  ctx.fillStyle = pal.surface;
  ctx.fillRect(0, 0, w, h);

  if (images.backBg) {
    drawTransformedImageToCanvas(ctx, images.backBg, 0, 0, w, h, design.backBgTransform, s);
    ctx.save();
    ctx.globalAlpha = 0.72;
    ctx.fillStyle = pal.surface;
    ctx.fillRect(0, 0, w, h);
    ctx.restore();
  }

  if (design.backPattern === "grid") {
    ctx.save();
    ctx.strokeStyle = pal.accent;
    ctx.globalAlpha = 0.14;
    ctx.lineWidth = 0.18 * s;
    for (let x = 8 * s; x < w; x += 8 * s) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
      ctx.stroke();
    }
    for (let y = 8 * s; y < h; y += 8 * s) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }
    ctx.restore();
  } else if (design.backPattern === "scanlines") {
    ctx.save();
    ctx.strokeStyle = pal.accent;
    ctx.globalAlpha = 0.12;
    ctx.lineWidth = 0.2 * s;
    for (let y = 3 * s; y < h; y += 3 * s) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }
    ctx.restore();
  } else if (design.backPattern === "dots") {
    ctx.save();
    ctx.fillStyle = pal.accent;
    ctx.globalAlpha = 0.18;
    for (let y = 6 * s; y < h - 4 * s; y += 7 * s) {
      for (let x = 6 * s; x < w - 4 * s; x += 7 * s) {
        ctx.fillRect(x, y, 0.7 * s, 0.7 * s);
      }
    }
    ctx.restore();
  }

  const activeShots = images.screenshots
    .map((img, i) => ({ img, idx: i }))
    .filter((x): x is { img: HTMLImageElement; idx: number } => Boolean(x.img))
    .slice(0, 3);
  const metaParts = [design.releaseYear, design.developer, design.genres.slice(0, 2).join(" / ")].filter(
    Boolean,
  );

  const B = computeBackLayout(panelWmm, panelHmm, design, activeShots.length, metaParts.length > 0, 0, 0);

  if (B.heroRect) {
    const hr = B.heroRect;
    ctx.fillStyle = pal.surfaceAlt;
    ctx.fillRect(hr.x * s, hr.y * s, hr.w * s, hr.h * s);
    const heroImg = images.hero ?? images.cover;
    if (heroImg) {
      drawTransformedImageToCanvas(
        ctx,
        heroImg,
        hr.x * s,
        hr.y * s,
        hr.w * s,
        hr.h * s,
        design.heroTransform ?? DEFAULT_IMAGE_TRANSFORM,
        s,
      );
      const scrimH = Math.min(9, hr.h * 0.42);
      ctx.save();
      ctx.globalAlpha = 0.8;
      ctx.fillStyle = pal.surface;
      ctx.fillRect(hr.x * s, (hr.y + hr.h - scrimH) * s, hr.w * s, scrimH * s);
      ctx.restore();
    }
    ctx.strokeStyle = pal.accent;
    ctx.lineWidth = 0.25 * s;
    ctx.strokeRect(hr.x * s, hr.y * s, hr.w * s, hr.h * s);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${B.heroTitleFont * s}px ${font}`;
    ctx.fillText(design.title.slice(0, B.heroMaxChars), (hr.x + 2.5) * s, (hr.y + hr.h - 2.2) * s);
  } else if (B.plainTitlePos) {
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${B.plainTitlePos.font * s}px ${font}`;
    ctx.fillText(
      design.title.slice(0, B.plainTitlePos.maxChars),
      B.plainTitlePos.x * s,
      B.plainTitlePos.y * s,
    );
  }

  if (B.metaPos && metaParts.length > 0) {
    ctx.fillStyle = pal.accent;
    ctx.font = `${B.metaPos.font * s}px monospace`;
    ctx.fillText(
      metaParts.join(" · ").slice(0, B.metaPos.maxChars),
      B.metaPos.x * s,
      B.metaPos.y * s,
    );
  }

  if (B.descBox && B.descMaxLines > 0) {
    const synopsis = design.description?.trim() || t("views.print.canvas.defaultSynopsis");
    const lines = wrapPlainLines(synopsis, B.descMaxCharsPerLine, B.descMaxLines);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `${B.descFont * s}px ${font}`;
    lines.forEach((line, li) => {
      ctx.fillText(line, B.descBox!.x * s, (B.descBox!.y + (li + 0.85) * B.descLineH) * s);
    });
  }

  if (B.shotsBox && activeShots.length > 0) {
    activeShots.forEach(({ img, idx }, pos) => {
      const sx = (B.pad + pos * (B.shotsBox!.shotW + B.shotsBox!.gap)) * s;
      const sy = B.shotsBox!.y * s;
      const tr = design.screenshotTransforms[idx] ?? DEFAULT_IMAGE_TRANSFORM;
      drawTransformedImageToCanvas(ctx, img, sx, sy, B.shotsBox!.shotW * s, B.shotsBox!.shotH * s, tr, s);
      ctx.strokeStyle = pal.accent;
      ctx.lineWidth = 0.22 * s;
      ctx.strokeRect(sx, sy, B.shotsBox!.shotW * s, B.shotsBox!.shotH * s);
    });
  }

  if (B.tagsY !== null) {
    let tx = B.pad;
    ctx.font = `bold ${B.tagFont * s}px monospace`;
    for (const tag of design.featureTags.slice(0, 4)) {
      const clean = tag.trim().toUpperCase().slice(0, 14);
      if (!clean) continue;
      const tw = Math.max(11, Math.min(34, clean.length * B.tagFont * 0.82 + 3.2));
      if (tx + tw > panelWmm - B.pad) break;
      ctx.fillStyle = pal.surfaceAlt;
      ctx.fillRect(tx * s, B.tagsY * s, tw * s, B.tagH * s);
      ctx.strokeStyle = pal.accent;
      ctx.lineWidth = 0.18 * s;
      ctx.strokeRect(tx * s, B.tagsY * s, tw * s, B.tagH * s);
      ctx.fillStyle = pal.accent;
      ctx.textAlign = "center";
      ctx.fillText(clean, (tx + tw * 0.5) * s, (B.tagsY + B.tagH * 0.7) * s);
      ctx.textAlign = "left";
      tx += tw + 1.8;
    }
  }

  if (B.tableRect) {
    const tb = B.tableRect;
    ctx.fillStyle = pal.surfaceAlt;
    ctx.fillRect(tb.x * s, tb.y * s, tb.w * s, tb.h * s);
    ctx.strokeStyle = pal.accent;
    ctx.lineWidth = 0.2 * s;
    ctx.strokeRect(tb.x * s, tb.y * s, tb.w * s, tb.h * s);

    const rows: Array<[string, string]> = [
      [t("views.print.canvas.specs.catalog"), design.catalogNumber],
      [t("views.print.canvas.specs.store"), t(`stores.${design.store}`).toUpperCase()],
      [t("views.print.canvas.specs.build"), localizeBuildVersion(t, design.buildVersion)],
      [
        t("views.print.canvas.specs.volume"),
        `${design.volumeIndex}/${design.totalVolumes} (${
          design.mediaLabel ? localizeMediaLabel(t, design.mediaLabel) : t("app.name")
        })`,
      ],
      [
        t("views.print.canvas.specs.payload"),
        `${formatBytes(design.originalSizeBytes)} / ${formatBytes(design.compressedSizeBytes)}`,
      ],
      [
        t("views.print.canvas.specs.archive"),
        design.archiveId ?? t("views.print.canvas.pendingArchive"),
      ],
    ];
    rows.slice(0, B.maxRows).forEach(([k, v], idx) => {
      const ry = (tb.y + 3.8 + idx * B.rowStep) * s;
      if (ry > (tb.y + tb.h - 1.4) * s) return;
      ctx.fillStyle = pal.accent;
      ctx.font = `${B.specFont * s}px monospace`;
      ctx.fillText(k, (tb.x + 2.2) * s, ry);
      ctx.fillStyle = pal.textPrimary;
      ctx.fillText(v.slice(0, B.maxValChars), B.valColX * s, ry);
    });
  }

  if (B.qrRect) {
    drawQrOnCanvas(ctx, qrMatrix, B.qrRect.x * s, B.qrRect.y * s, B.qrRect.w * s);
    if (B.verifyLabelPos) {
      ctx.fillStyle = pal.textMuted;
      ctx.font = `${B.verifyLabelPos.font * s}px monospace`;
      ctx.fillText(
        t("views.print.canvas.verifyManifest").slice(0, B.verifyLabelPos.maxChars),
        B.verifyLabelPos.x * s,
        B.verifyLabelPos.y * s,
      );
    }
  }

  return canvas;
}

export function renderPapercraftTrayCanvas(design: BoxArtDesign, t: TFunction): HTMLCanvasElement {
  const tri = PHYSICAL_SPECS.triFold;
  const mh = PHYSICAL_SPECS.mediaHolder;
  const panelW = tri.baseWidthMm;
  const panelH = tri.bodyHeightMm;
  const w = 640;
  const h = Math.round((panelH / panelW) * w);
  const s = w / panelW;
  const cx = panelW * 0.5;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  ctx.fillStyle = pal.surfaceAlt;
  ctx.fillRect(0, 0, w, h);

  ctx.textAlign = "center";
  ctx.fillStyle = pal.accent;
  ctx.font = `bold ${2.5 * s}px ${font}`;
  ctx.fillText(t("views.print.canvas.papercraft.title"), cx * s, 10 * s);
  ctx.fillStyle = pal.textMuted;
  ctx.font = `${1.7 * s}px monospace`;
  ctx.fillText(
    `${tri.innerWidthMm.toFixed(1)} / ${tri.baseWidthMm.toFixed(1)} / ${tri.outerWidthMm.toFixed(1)} mm`,
    cx * s,
    15 * s,
  );

  ctx.strokeStyle = pal.accent;
  ctx.lineWidth = 0.42 * s;
  ctx.setLineDash([2 * s, 1.4 * s]);

  const midY = panelH * 0.48;
  if (design.mediaHolder === "micro_sd") {
    const sw = mh.microSdPocketWMm;
    const sh = mh.microSdPocketHMm;
    const offsets = design.microSdBackupSlot ? [-10, 10] : [0];
    for (const dx of offsets) {
      ctx.strokeRect((cx + dx - sw * 0.5) * s, (midY - sh * 0.5) * s, sw * s, sh * s);
    }
    ctx.setLineDash([]);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${1.9 * s}px monospace`;
    ctx.fillText(`MICROSD (${sw.toFixed(1)}x${sh.toFixed(1)} mm)`, cx * s, (midY + sh * 0.5 + 7) * s);
  } else if (design.mediaHolder === "full_sd") {
    const sw = mh.fullSdPocketWMm;
    const sh = mh.fullSdPocketHMm;
    ctx.strokeRect((cx - sw * 0.5) * s, (midY - sh * 0.5) * s, sw * s, sh * s);
    ctx.setLineDash([]);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${1.9 * s}px monospace`;
    ctx.fillText(`FULL SD (${sw.toFixed(1)}x${sh.toFixed(1)} mm)`, cx * s, (midY + sh * 0.5 + 7) * s);
  } else if (design.mediaHolder === "modular_usb") {
    const usb = design.usbCradle;
    const bw = usb.bodyWidthMm + mh.usbClearanceMm;
    const bl = usb.bodyLengthMm + mh.usbClearanceMm;
    const dockW = usb.connector === "usb_c" ? mh.usbCSocketWMm : mh.usbASocketWMm;
    const dockD = usb.connector === "usb_c" ? mh.usbCSocketDMm : mh.usbASocketDMm;
    const topY = (panelH - (bl + dockD)) * 0.5;
    ctx.strokeRect((cx - dockW * 0.5) * s, topY * s, dockW * s, dockD * s);
    ctx.strokeRect((cx - bw * 0.5) * s, (topY + dockD) * s, bw * s, bl * s);
    ctx.setLineDash([]);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${1.8 * s}px monospace`;
    ctx.fillText(
      `USB ${usb.bodyWidthMm}x${usb.bodyThicknessMm}x${usb.bodyLengthMm}mm`,
      cx * s,
      (topY + dockD + bl * 0.5) * s,
    );
  } else {
    ctx.strokeRect((cx - 32) * s, (panelH * 0.5 - 32) * s, 64 * s, 64 * s);
    ctx.setLineDash([]);
    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${1.9 * s}px monospace`;
    ctx.fillText(t("views.print.canvas.papercraft.pocketLabel"), cx * s, panelH * 0.5 * s);
  }

  ctx.fillStyle = pal.textMuted;
  ctx.font = `${1.85 * s}px monospace`;
  ctx.fillText(
    `${design.catalogNumber} · VOL ${design.volumeIndex}/${design.totalVolumes}`,
    cx * s,
    h - 6 * s,
  );
  ctx.textAlign = "left";
  return canvas;
}

export function renderDiscCanvas(
  design: BoxArtDesign,
  images: LoadedSlotImages,
  t: TFunction,
): HTMLCanvasElement {
  const size = 1024;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  const cx = size * 0.5;
  const cy = size * 0.5;

  ctx.fillStyle = pal.surface;
  ctx.fillRect(0, 0, size, size);

  const discArt = images.disc ?? images.cover ?? images.hero;
  if (discArt) {
    drawTransformedImageToCanvas(
      ctx,
      discArt,
      0,
      0,
      size,
      size,
      images.disc ? design.discTransform : design.coverTransform,
      size / 120,
    );
    ctx.fillStyle = "rgba(9, 10, 13, 0.45)";
    ctx.fillRect(0, 0, size, size);
  } else {
    const grad = ctx.createRadialGradient(cx, cy, size * 0.1, cx, cy, size * 0.52);
    grad.addColorStop(0, pal.surfaceAlt);
    grad.addColorStop(1, pal.surface);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, size, size);
  }

  ctx.strokeStyle = pal.accent;
  ctx.lineWidth = 14;
  ctx.beginPath();
  ctx.arc(cx, cy, size * 0.46, 0, Math.PI * 2);
  ctx.stroke();

  ctx.textAlign = "center";
  ctx.fillStyle = "#F8FAFC";
  ctx.font = `bold 44px ${font}`;
  ctx.fillText(design.title.slice(0, 26), cx, size * 0.24);

  ctx.fillStyle = pal.accent;
  ctx.font = "bold 24px monospace";
  ctx.fillText(
    `${design.catalogNumber} · ${t(`stores.${design.store}`).toUpperCase()}`,
    cx,
    size * 0.78,
  );

  ctx.fillStyle = "#D1D5DB";
  ctx.font = "20px monospace";
  ctx.fillText(
    `COLDSHELF ARCHIVE · VOL ${design.volumeIndex}/${design.totalVolumes}`,
    cx,
    size * 0.84,
  );
  ctx.textAlign = "left";

  // Clear center hub ring
  ctx.fillStyle = "rgba(226, 232, 240, 0.88)";
  ctx.beginPath();
  ctx.arc(cx, cy, size * 0.14, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#0F172A";
  ctx.beginPath();
  ctx.arc(cx, cy, size * 0.065, 0, Math.PI * 2);
  ctx.fill();

  return canvas;
}

export function renderStickerSheetCanvas(
  design: BoxArtDesign,
  qrMatrix: QrMatrixDto | null,
  t: TFunction,
  coverImg: HTMLImageElement | null = null,
): HTMLCanvasElement {
  const w = 1024;
  const h = Math.round((297 / 210) * w);
  const s = w / 210;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const pal = design.palette;
  const font = resolveFontStack(design.fontFamily);
  ctx.fillStyle = "#FCFCFA";
  ctx.fillRect(0, 0, w, h);

  const x0 = 17;
  const y0 = 24;
  ctx.fillStyle = "#181B22";
  ctx.font = `bold ${3.4 * s}px ${font}`;
  ctx.fillText(
    t("views.print.canvas.stickers.sheetTitle", {
      title: design.title.slice(0, 38),
      catalog: design.catalogNumber,
    }),
    x0 * s,
    (y0 - 7) * s,
  );

  const stickers = computeStickerSlots(x0, y0, design, Boolean(coverImg));
  const storeText = t(`stores.${design.store}`).toUpperCase();

  for (const st of stickers) {
    const lb = st.rect;
    ctx.fillStyle = pal.surface;
    ctx.fillRect(lb.x * s, lb.y * s, lb.w * s, lb.h * s);
    ctx.fillStyle = pal.accent;
    ctx.fillRect(lb.x * s, lb.y * s, 3 * s, lb.h * s);
    ctx.strokeStyle = pal.accent;
    ctx.lineWidth = 0.35 * s;
    ctx.strokeRect(lb.x * s, lb.y * s, lb.w * s, lb.h * s);

    if (st.coverRect && coverImg) {
      drawTransformedImageToCanvas(
        ctx,
        coverImg,
        st.coverRect.x * s,
        st.coverRect.y * s,
        st.coverRect.w * s,
        st.coverRect.h * s,
        DEFAULT_IMAGE_TRANSFORM,
        s,
      );
      ctx.strokeStyle = pal.accent;
      ctx.lineWidth = 0.2 * s;
      ctx.strokeRect(st.coverRect.x * s, st.coverRect.y * s, st.coverRect.w * s, st.coverRect.h * s);
    }

    ctx.fillStyle = pal.accent;
    ctx.font = `bold ${st.kindFont * s}px monospace`;
    ctx.fillText(
      t(st.kindKey).slice(0, st.kindMaxChars),
      st.textStartX * s,
      (lb.y + (lb.h >= 55 ? 12 : 8.5)) * s,
    );

    ctx.fillStyle = pal.textPrimary;
    ctx.font = `bold ${st.titleFont * s}px ${font}`;
    ctx.fillText(
      design.title.slice(0, st.titleMaxChars),
      st.textStartX * s,
      (lb.y + (lb.h >= 55 ? 23 : 16.5)) * s,
    );

    const metaLine = `${design.catalogNumber} · ${storeText} · v${localizeBuildVersion(t, design.buildVersion)}`;
    ctx.fillStyle = pal.textMuted;
    ctx.font = `${st.metaFont * s}px monospace`;
    ctx.fillText(
      metaLine.slice(0, st.metaMaxChars),
      st.textStartX * s,
      (lb.y + (lb.h >= 55 ? 32 : 24)) * s,
    );

    if (lb.h >= 55 && design.developer) {
      ctx.fillText(
        design.developer.slice(0, st.metaMaxChars),
        st.textStartX * s,
        (lb.y + 40) * s,
      );
    }

    if (st.qrRect) {
      drawQrOnCanvas(ctx, qrMatrix, st.qrRect.x * s, st.qrRect.y * s, st.qrRect.w * s);
    }
  }

  return canvas;
}
