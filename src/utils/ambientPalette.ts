export interface AmbientPalette {
  primaryRgb: string;
  glowRgb: string;
  accentRgb: string;
}

export const DEFAULT_AMBIENT_PALETTE: AmbientPalette = {
  primaryRgb: "196 204 220",
  glowRgb: "148 163 184",
  accentRgb: "148 163 184",
};

const SAMPLE_SIZE = 32;
const MAX_PALETTE_CACHE_ENTRIES = 512;
const paletteCache = new Map<string, AmbientPalette>();
const inflightPaletteRequests = new Map<string, Promise<AmbientPalette>>();

function cachePalette(key: string, palette: AmbientPalette): void {
  if (paletteCache.size >= MAX_PALETTE_CACHE_ENTRIES && !paletteCache.has(key)) {
    const oldest = paletteCache.keys().next().value;
    if (oldest !== undefined) {
      paletteCache.delete(oldest);
    }
  }
  paletteCache.set(key, palette);
}

let sharedCanvas: HTMLCanvasElement | null = null;
let sharedCtx: CanvasRenderingContext2D | null = null;
let lastAppliedSignature = "";

function getSampleContext(): CanvasRenderingContext2D | null {
  if (typeof document === "undefined") return null;
  if (!sharedCanvas) {
    sharedCanvas = document.createElement("canvas");
    sharedCanvas.width = SAMPLE_SIZE;
    sharedCanvas.height = SAMPLE_SIZE;
    sharedCtx = sharedCanvas.getContext("2d", { willReadFrequently: true });
  }
  return sharedCtx;
}

function clampByte(v: number): number {
  return Math.min(255, Math.max(0, Math.round(v)));
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;

  if (d === 0) {
    return [0, 0, l];
  }

  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) {
    h = (gn - bn) / d + (gn < bn ? 6 : 0);
  } else if (max === gn) {
    h = (bn - rn) / d + 2;
  } else {
    h = (rn - gn) / d + 4;
  }
  return [h * 60, s, l];
}

function hueToChannel(p: number, q: number, t: number): number {
  let tn = t;
  if (tn < 0) tn += 1;
  if (tn > 1) tn -= 1;
  if (tn < 1 / 6) return p + (q - p) * 6 * tn;
  if (tn < 1 / 2) return q;
  if (tn < 2 / 3) return p + (q - p) * (2 / 3 - tn) * 6;
  return p;
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  if (s <= 0) {
    const v = clampByte(l * 255);
    return [v, v, v];
  }
  const hn = (((h % 360) + 360) % 360) / 360;
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [
    clampByte(hueToChannel(p, q, hn + 1 / 3) * 255),
    clampByte(hueToChannel(p, q, hn) * 255),
    clampByte(hueToChannel(p, q, hn - 1 / 3) * 255),
  ];
}

function formatRgb(rgb: [number, number, number]): string {
  return `${rgb[0]} ${rgb[1]} ${rgb[2]}`;
}

function normalizeForDarkUi(
  h: number,
  s: number,
  l: number,
): { primary: [number, number, number]; glow: [number, number, number] } {
  if (s >= 0.14) {
    const sNorm = Math.min(0.9, Math.max(s, s * 1.08));
    const primaryL = Math.min(0.64, Math.max(0.44, l));
    const glowL = Math.min(0.56, Math.max(0.38, l));
    return {
      primary: hslToRgb(h, sNorm, primaryL),
      glow: hslToRgb(h, sNorm, glowL),
    };
  }
  const primaryL = Math.min(0.7, Math.max(0.55, l));
  const glowL = Math.min(0.6, Math.max(0.45, l));
  return {
    primary: hslToRgb(h, s, primaryL),
    glow: hslToRgb(h, s, glowL),
  };
}

interface ColorBucket {
  weightSum: number;
  rSum: number;
  gSum: number;
  bSum: number;
}

interface ScoredBucket {
  h: number;
  s: number;
  l: number;
  weightSum: number;
  score: number;
}

/**
 * Extracts a perceptual primary/glow/accent RGB palette directly from artwork RGBA pixels
 * using spatial center weighting and 4-bit-per-channel color quantization.
 */
export function extractPaletteFromPixels(
  data: Uint8ClampedArray,
  width: number,
  height: number,
): AmbientPalette | null {
  if (width <= 0 || height <= 0 || data.length < width * height * 4) {
    return null;
  }

  const buckets = new Map<number, ColorBucket>();
  let totalWeight = 0;
  let neutralWeight = 0;
  let neutralRSum = 0;
  let neutralGSum = 0;
  let neutralBSum = 0;

  const coreMinX = width * 0.1;
  const coreMaxX = width * 0.9;
  const coreMinY = height * 0.1;
  const coreMaxY = height * 0.9;

  for (let y = 0; y < height; y += 1) {
    const inCoreY = y >= coreMinY && y < coreMaxY;
    for (let x = 0; x < width; x += 1) {
      const idx = (y * width + x) * 4;
      const a = data[idx + 3];
      if (a < 128) continue;

      const r = data[idx];
      const g = data[idx + 1];
      const b = data[idx + 2];
      const [, , l] = rgbToHsl(r, g, b);

      const weight = inCoreY && x >= coreMinX && x < coreMaxX ? 1.35 : 0.6;
      if (l >= 0.12 && l <= 0.88) {
        neutralWeight += weight;
        neutralRSum += r * weight;
        neutralGSum += g * weight;
        neutralBSum += b * weight;
      }

      if (l < 0.08 || l > 0.94) continue;

      const key = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
      totalWeight += weight;
      const existing = buckets.get(key);
      if (existing) {
        existing.weightSum += weight;
        existing.rSum += r * weight;
        existing.gSum += g * weight;
        existing.bSum += b * weight;
      } else {
        buckets.set(key, {
          weightSum: weight,
          rSum: r * weight,
          gSum: g * weight,
          bSum: b * weight,
        });
      }
    }
  }

  if (buckets.size === 0) {
    if (neutralWeight <= 0) return null;
    const [nh, ns, nl] = rgbToHsl(
      neutralRSum / neutralWeight,
      neutralGSum / neutralWeight,
      neutralBSum / neutralWeight,
    );
    const norm = normalizeForDarkUi(nh, ns, nl);
    const primaryRgb = formatRgb(norm.primary);
    return {
      primaryRgb,
      glowRgb: formatRgb(norm.glow),
      accentRgb: primaryRgb,
    };
  }

  const scored: ScoredBucket[] = [];
  for (const bucket of buckets.values()) {
    const avgR = bucket.rSum / bucket.weightSum;
    const avgG = bucket.gSum / bucket.weightSum;
    const avgB = bucket.bSum / bucket.weightSum;
    const [h, s, l] = rgbToHsl(avgR, avgG, avgB);
    const lightnessScore = Math.max(0.15, 1 - Math.abs(l - 0.5) * 1.65);
    const chromaScore = 0.15 + Math.pow(s, 1.35) * 2.4;
    const areaScore = Math.pow(bucket.weightSum, 0.72);
    scored.push({
      h,
      s,
      l,
      weightSum: bucket.weightSum,
      score: areaScore * chromaScore * lightnessScore,
    });
  }

  scored.sort((a, b) => b.score - a.score);
  const primaryBucket = scored[0];
  if (!primaryBucket) return null;

  const minAccentWeight = totalWeight * 0.02;
  let accentBucket: ScoredBucket | null = null;
  for (let i = 1; i < scored.length; i += 1) {
    const cand = scored[i];
    if (cand.s < 0.2 || cand.weightSum < minAccentWeight) continue;
    const diff = Math.abs(cand.h - primaryBucket.h);
    const hueDist = Math.min(diff, 360 - diff);
    if (hueDist >= 35) {
      accentBucket = cand;
      break;
    }
  }

  const primaryNorm = normalizeForDarkUi(primaryBucket.h, primaryBucket.s, primaryBucket.l);
  const primaryRgb = formatRgb(primaryNorm.primary);
  const glowRgb = formatRgb(primaryNorm.glow);
  const accentRgb = accentBucket
    ? formatRgb(normalizeForDarkUi(accentBucket.h, accentBucket.s, accentBucket.l).primary)
    : primaryRgb;

  return {
    primaryRgb,
    glowRgb,
    accentRgb,
  };
}

export function getCachedAmbientPalette(cacheKey?: string | null): AmbientPalette | null {
  if (!cacheKey) return null;
  return paletteCache.get(cacheKey) ?? null;
}

export function clearAmbientPaletteCache(): void {
  paletteCache.clear();
  inflightPaletteRequests.clear();
  lastAppliedSignature = "";
}

export function invalidateAmbientPalettePaths(paths: Array<string | null | undefined>): void {
  for (const p of paths) {
    if (!p) continue;
    paletteCache.delete(p);
    inflightPaletteRequests.delete(p);
  }
}

/**
 * Synchronously samples an already-decoded HTMLImageElement using a shared 32x32 canvas.
 */
export function extractPaletteFromImageElement(
  img: HTMLImageElement,
  cacheKey?: string | null,
): AmbientPalette | null {
  if (cacheKey && paletteCache.has(cacheKey)) {
    return paletteCache.get(cacheKey) ?? null;
  }
  if (!img.complete || img.naturalWidth === 0 || img.naturalHeight === 0) {
    return null;
  }
  const ctx = getSampleContext();
  if (!ctx) return null;

  try {
    ctx.clearRect(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
    ctx.drawImage(img, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
    const { data } = ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
    const palette = extractPaletteFromPixels(data, SAMPLE_SIZE, SAMPLE_SIZE);
    if (palette && cacheKey) {
      cachePalette(cacheKey, palette);
    }
    return palette;
  } catch {
    return null;
  }
}

export async function extractAmbientPalette(
  imageSrc?: string | null,
  cacheKey?: string | null,
): Promise<AmbientPalette> {
  if (cacheKey && paletteCache.has(cacheKey)) {
    return paletteCache.get(cacheKey) ?? DEFAULT_AMBIENT_PALETTE;
  }
  if (!imageSrc || typeof document === "undefined" || typeof Image === "undefined") {
    return DEFAULT_AMBIENT_PALETTE;
  }

  const inflightKey = cacheKey || imageSrc;
  const existing = inflightPaletteRequests.get(inflightKey);
  if (existing) return existing;

  const req = new Promise<AmbientPalette>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const extracted = extractPaletteFromImageElement(img, cacheKey);
      inflightPaletteRequests.delete(inflightKey);
      resolve(extracted ?? DEFAULT_AMBIENT_PALETTE);
    };
    img.onerror = () => {
      inflightPaletteRequests.delete(inflightKey);
      resolve(DEFAULT_AMBIENT_PALETTE);
    };
    img.src = imageSrc;
  });

  inflightPaletteRequests.set(inflightKey, req);
  return req;
}

export function applyAmbientPalette(palette: AmbientPalette, enabled: boolean): void {
  if (typeof document === "undefined") return;
  const target = enabled ? palette : DEFAULT_AMBIENT_PALETTE;
  const mode = enabled ? "on" : "off";
  const signature = `${mode}|${target.primaryRgb}|${target.glowRgb}|${target.accentRgb}`;
  if (signature === lastAppliedSignature) return;
  lastAppliedSignature = signature;

  const root = document.documentElement;
  root.dataset.ambient = mode;
  root.style.setProperty("--ambient-primary", target.primaryRgb);
  root.style.setProperty("--ambient-glow", target.glowRgb);
  root.style.setProperty("--ambient-accent", target.accentRgb);
}
