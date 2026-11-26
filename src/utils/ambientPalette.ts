export interface AmbientPalette {
  primaryRgb: string;
  glowRgb: string;
  accentRgb: string;
}

export const DEFAULT_AMBIENT_PALETTE: AmbientPalette = {
  primaryRgb: "56 189 248",
  glowRgb: "14 165 233",
  accentRgb: "16 185 129",
};

const SEED_PALETTES: AmbientPalette[] = [
  { primaryRgb: "56 189 248", glowRgb: "14 165 233", accentRgb: "16 185 129" },
  { primaryRgb: "168 85 247", glowRgb: "139 92 246", accentRgb: "56 189 248" },
  { primaryRgb: "245 158 11", glowRgb: "234 88 12", accentRgb: "56 189 248" },
  { primaryRgb: "16 185 129", glowRgb: "20 184 166", accentRgb: "99 102 241" },
  { primaryRgb: "244 63 94", glowRgb: "225 29 72", accentRgb: "245 158 11" },
];

export function seedPaletteFromTitle(seedKey?: string): AmbientPalette {
  if (!seedKey) return DEFAULT_AMBIENT_PALETTE;
  let hash = 0;
  for (let i = 0; i < seedKey.length; i += 1) {
    hash = (hash * 31 + seedKey.charCodeAt(i)) >>> 0;
  }
  return SEED_PALETTES[hash % SEED_PALETTES.length] ?? DEFAULT_AMBIENT_PALETTE;
}

export async function extractAmbientPalette(
  imageSrc?: string | null,
  seedKey?: string,
): Promise<AmbientPalette> {
  const fallback = seedPaletteFromTitle(seedKey);
  if (!imageSrc || typeof document === "undefined" || typeof Image === "undefined") {
    return fallback;
  }

  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = 32;
        canvas.height = 32;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(fallback);
          return;
        }
        ctx.drawImage(img, 0, 0, 32, 32);
        const { data } = ctx.getImageData(0, 0, 32, 32);
        let rSum = 0;
        let gSum = 0;
        let bSum = 0;
        let count = 0;
        let bestSat = -1;
        let bestRgb = fallback.accentRgb;

        for (let i = 0; i < data.length; i += 4) {
          const r = data[i];
          const g = data[i + 1];
          const b = data[i + 2];
          const a = data[i + 3];
          if (a < 128) continue;
          const max = Math.max(r, g, b);
          const min = Math.min(r, g, b);
          const luma = 0.299 * r + 0.587 * g + 0.114 * b;
          if (luma < 24 || luma > 235) continue;

          rSum += r;
          gSum += g;
          bSum += b;
          count += 1;

          const sat = max === 0 ? 0 : (max - min) / max;
          if (sat > bestSat) {
            bestSat = sat;
            bestRgb = `${r} ${g} ${b}`;
          }
        }

        if (count === 0) {
          resolve(fallback);
          return;
        }

        const avgR = Math.min(255, Math.max(40, Math.round(rSum / count)));
        const avgG = Math.min(255, Math.max(40, Math.round(gSum / count)));
        const avgB = Math.min(255, Math.max(40, Math.round(bSum / count)));

        resolve({
          primaryRgb: `${avgR} ${avgG} ${avgB}`,
          glowRgb: `${avgR} ${avgG} ${avgB}`,
          accentRgb: bestRgb,
        });
      } catch {
        resolve(fallback);
      }
    };
    img.onerror = () => resolve(fallback);
    img.src = imageSrc;
  });
}

export function applyAmbientPalette(palette: AmbientPalette, enabled: boolean): void {
  if (typeof document === "undefined") return;
  const target = enabled ? palette : DEFAULT_AMBIENT_PALETTE;
  const root = document.documentElement;
  root.style.setProperty("--ambient-primary", target.primaryRgb);
  root.style.setProperty("--ambient-glow", target.glowRgb);
  root.style.setProperty("--ambient-accent", target.accentRgb);
}
