import type {
  BoxArtScene,
  ImageSlotTransform,
  SceneFontRole,
  SceneImageSlot,
  ScenePanelKind,
  ScenePrimitive,
  SceneRect,
  SceneTextAlign,
} from "../../types/ipc";

const IMAGE_CACHE = new Map<string, Promise<HTMLImageElement | null>>();
const IMAGE_CACHE_MAX = 64;

export type SlotUrlMap = Partial<Record<SceneImageSlot, string | null>>;
export type NaturalSizeMap = Record<string, { w: number; h: number }>;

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

export function resolveSceneFontFamily(role: SceneFontRole): string {
  switch (role) {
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

export function buildSlotSvgTransform(
  cx: number,
  cy: number,
  t: ImageSlotTransform,
): string | undefined {
  const ops: string[] = [];
  if (Math.abs(t.rotationDeg) > 0.05) {
    ops.push(`rotate(${t.rotationDeg} ${cx} ${cy})`);
  }
  if (t.flipX || t.flipY) {
    ops.push(
      `translate(${cx} ${cy}) scale(${t.flipX ? -1 : 1} ${t.flipY ? -1 : 1}) translate(${-cx} ${-cy})`,
    );
  }
  return ops.length > 0 ? ops.join(" ") : undefined;
}

export function buildSlotCssFilter(t: ImageSlotTransform): string | undefined {
  const b = t.brightness ?? 1;
  const c = t.contrast ?? 1;
  const s = t.saturation ?? 1;
  if (Math.abs(b - 1) < 0.01 && Math.abs(c - 1) < 0.01 && Math.abs(s - 1) < 0.01) {
    return undefined;
  }
  return `brightness(${b}) contrast(${c}) saturate(${s})`;
}

export function buildQrPathData(
  x: number,
  y: number,
  size: number,
  side: number,
  modules: boolean[],
): string {
  if (side <= 0) return "";
  const pad = 1.2;
  const inner = Math.max(2, size - pad * 2);
  const cell = inner / side;
  const parts: string[] = [];
  for (let i = 0; i < modules.length; i++) {
    if (!modules[i]) continue;
    const r = Math.floor(i / side);
    const c = i % side;
    const mx = (x + pad + c * cell).toFixed(3);
    const my = (y + pad + r * cell).toFixed(3);
    const cw = (cell * 1.03).toFixed(3);
    parts.push(`M${mx} ${my}h${cw}v${cw}h-${cw}z`);
  }
  return parts.join("");
}

function escapeXml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function svgTextAnchor(align: SceneTextAlign): "start" | "middle" | "end" {
  switch (align) {
    case "center":
      return "middle";
    case "right":
      return "end";
    default:
      return "start";
  }
}

function isSafeEmbeddedUrl(url: string | null | undefined): url is string {
  if (!url) return false;
  return url.startsWith("data:");
}

function serializePrimitiveToSvg(
  prim: ScenePrimitive,
  idx: number,
  slotUrls: SlotUrlMap,
  naturalSizes: NaturalSizeMap,
): string {
  switch (prim.kind) {
    case "rect": {
      const fill = prim.fill ? escapeXml(prim.fill) : "none";
      const stroke = prim.stroke ? escapeXml(prim.stroke) : "none";
      return `<rect x="${prim.x}" y="${prim.y}" width="${prim.w}" height="${prim.h}" fill="${fill}" fill-opacity="${prim.fillOpacity}" stroke="${stroke}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.strokeOpacity}"/>`;
    }
    case "rounded_rect": {
      const fill = prim.fill ? escapeXml(prim.fill) : "none";
      const stroke = prim.stroke ? escapeXml(prim.stroke) : "none";
      return `<rect x="${prim.x}" y="${prim.y}" width="${prim.w}" height="${prim.h}" rx="${prim.rx}" ry="${prim.ry}" fill="${fill}" fill-opacity="${prim.fillOpacity}" stroke="${stroke}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.strokeOpacity}"/>`;
    }
    case "circle": {
      const fill = prim.fill ? escapeXml(prim.fill) : "none";
      const stroke = prim.stroke ? escapeXml(prim.stroke) : "none";
      return `<circle cx="${prim.cx}" cy="${prim.cy}" r="${prim.r}" fill="${fill}" fill-opacity="${prim.fillOpacity}" stroke="${stroke}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.strokeOpacity}"/>`;
    }
    case "line":
      return `<line x1="${prim.x1}" y1="${prim.y1}" x2="${prim.x2}" y2="${prim.y2}" stroke="${escapeXml(prim.stroke)}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.opacity}"/>`;
    case "dashed_line":
      return `<line x1="${prim.x1}" y1="${prim.y1}" x2="${prim.x2}" y2="${prim.y2}" stroke="${escapeXml(prim.stroke)}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.opacity}" stroke-dasharray="${prim.dashMm} ${prim.gapMm}"/>`;
    case "polygon": {
      const pts = prim.points.map(([px, py]) => `${px},${py}`).join(" ");
      const fill = prim.fill ? escapeXml(prim.fill) : "none";
      const stroke = prim.stroke ? escapeXml(prim.stroke) : "none";
      return `<polygon points="${pts}" fill="${fill}" fill-opacity="${prim.fillOpacity}" stroke="${stroke}" stroke-width="${prim.strokeWidth}" stroke-opacity="${prim.strokeOpacity}"/>`;
    }
    case "clipped_image": {
      const url = slotUrls[prim.slot];
      // Embed only data: URIs inside SVG-to-Canvas serialization to prevent canvas tainting
      if (!isSafeEmbeddedUrl(url)) return "";
      const clipId = `texclip-${idx}-${escapeXml(prim.clipId)}`;
      const effectiveFit: "cover" | "contain" =
        prim.transform.fitMode === "contain" ||
        (prim.defaultFitContain && prim.transform.fitMode !== "cover")
          ? "contain"
          : "cover";
      const dim = naturalSizes[url];
      let ix = prim.x;
      let iy = prim.y;
      let iw = prim.w * prim.transform.zoom;
      let ih = prim.h * prim.transform.zoom;
      let cx = prim.x + prim.w * 0.5 + prim.transform.offsetX;
      let cy = prim.y + prim.h * 0.5 + prim.transform.offsetY;
      let preserve = effectiveFit === "contain" ? "xMidYMid meet" : "xMidYMid slice";

      if (dim && dim.w > 0 && dim.h > 0) {
        const rect = computeSlotImageRect(
          dim.w,
          dim.h,
          prim.x,
          prim.y,
          prim.w,
          prim.h,
          { ...prim.transform, fitMode: effectiveFit },
          1,
        );
        ix = rect.drawX;
        iy = rect.drawY;
        iw = rect.drawW;
        ih = rect.drawH;
        cx = rect.cx;
        cy = rect.cy;
        preserve = "none";
      } else {
        ix = prim.x + (prim.w - iw) * 0.5 + prim.transform.offsetX;
        iy = prim.y + (prim.h - ih) * 0.5 + prim.transform.offsetY;
      }

      const tf = buildSlotSvgTransform(cx, cy, prim.transform);
      const tfAttr = tf ? ` transform="${escapeXml(tf)}"` : "";
      const filterCss = buildSlotCssFilter(prim.transform);
      const styleAttr = filterCss ? ` style="filter:${escapeXml(filterCss)}"` : "";
      return `<g clip-path="url(#${clipId})" opacity="${prim.transform.opacity}"><defs><clipPath id="${clipId}"><rect x="${prim.x}" y="${prim.y}" width="${prim.w}" height="${prim.h}"/></clipPath></defs><image href="${escapeXml(url)}" x="${ix}" y="${iy}" width="${iw}" height="${ih}" preserveAspectRatio="${preserve}"${tfAttr}${styleAttr}/></g>`;
    }
    case "text_line": {
      const fontWeight =
        prim.fontRole === "body_bold" || prim.fontRole === "display" ? "bold" : "normal";
      const anchor = svgTextAnchor(prim.align);
      const rotAttr =
        Math.abs(prim.rotationDeg) > 0.05
          ? ` transform="rotate(${prim.rotationDeg} ${prim.x} ${prim.y})"`
          : "";
      return `<text x="${prim.x}" y="${prim.y}" fill="${escapeXml(prim.color)}" fill-opacity="${prim.opacity}" font-size="${prim.sizeMm}" font-weight="${fontWeight}" font-family="${escapeXml(resolveSceneFontFamily(prim.fontRole))}" text-anchor="${anchor}"${rotAttr}>${escapeXml(prim.text)}</text>`;
    }
    case "qr_matrix": {
      const d = buildQrPathData(prim.x, prim.y, prim.size, prim.side, prim.modules);
      return `<g><rect x="${prim.x}" y="${prim.y}" width="${prim.size}" height="${prim.size}" fill="${escapeXml(prim.bgColor)}"/><path d="${d}" fill="${escapeXml(prim.fgColor)}"/></g>`;
    }
    case "store_badge":
      return `<g><rect x="${prim.x}" y="${prim.y}" width="${prim.w}" height="${prim.h}" rx="0.6" fill="${escapeXml(prim.bgColor)}"/><text x="${prim.x + prim.w * 0.5}" y="${prim.y + prim.h * 0.72}" text-anchor="middle" fill="${escapeXml(prim.textColor)}" font-size="${prim.fontSizeMm}" font-weight="bold" font-family="system-ui, sans-serif">${escapeXml(prim.label)}</text></g>`;
    case "calibration_ruler":
    case "crop_mark":
      return "";
  }
}

export function serializeSceneToSvgString(
  scene: BoxArtScene,
  viewRect: SceneRect,
  slotUrls: SlotUrlMap,
  naturalSizes: NaturalSizeMap,
  pixelWidth: number,
  pixelHeight: number,
): string {
  const body = scene.primitives
    .map((prim, idx) => serializePrimitiveToSvg(prim, idx, slotUrls, naturalSizes))
    .filter(Boolean)
    .join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${pixelWidth}" height="${pixelHeight}" viewBox="${viewRect.x} ${viewRect.y} ${viewRect.w} ${viewRect.h}">${body}</svg>`;
}

export async function rasterizeSvgToCanvas(
  svgMarkup: string,
  widthPx: number,
  heightPx: number,
): Promise<HTMLCanvasElement> {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(2, Math.round(widthPx));
  canvas.height = Math.max(2, Math.round(heightPx));
  const ctx = canvas.getContext("2d");
  if (!ctx || typeof Image === "undefined") {
    return canvas;
  }

  const encoded = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgMarkup)}`;
  const img = await new Promise<HTMLImageElement | null>((resolve) => {
    const el = new Image();
    el.onload = () => resolve(el);
    el.onerror = () => resolve(null);
    el.src = encoded;
  });

  if (img) {
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  }
  return canvas;
}

export async function rasterizeScenePanelToCanvas(
  scene: BoxArtScene,
  panelKind: ScenePanelKind,
  slotUrls: SlotUrlMap,
  naturalSizes: NaturalSizeMap,
  maxWidthPx = 1024,
): Promise<HTMLCanvasElement> {
  const panel = scene.panels.find((p) => p.kind === panelKind);
  const viewRect: SceneRect = panel?.rect ?? {
    x: 0,
    y: 0,
    w: Math.max(1, scene.widthMm),
    h: Math.max(1, scene.heightMm),
  };
  const widthPx =
    panelKind === "spine"
      ? 256
      : Math.max(256, Math.round(maxWidthPx));
  const heightPx = Math.max(
    256,
    Math.round((viewRect.h / Math.max(0.1, viewRect.w)) * widthPx),
  );
  const svg = serializeSceneToSvgString(
    scene,
    viewRect,
    slotUrls,
    naturalSizes,
    widthPx,
    heightPx,
  );
  return rasterizeSvgToCanvas(svg, widthPx, heightPx);
}
