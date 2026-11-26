import { afterEach, describe, expect, it } from "vitest";
import {
  applyAmbientPalette,
  clearAmbientPaletteCache,
  DEFAULT_AMBIENT_PALETTE,
  extractAmbientPalette,
  extractPaletteFromPixels,
} from "../utils/ambientPalette";

function parseRgb(rgb: string): [number, number, number] {
  const parts = rgb.split(" ").map(Number);
  return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0];
}

function makeSolidBuffer(
  width: number,
  height: number,
  fill: (x: number, y: number) => [number, number, number, number],
): Uint8ClampedArray {
  const buf = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const [r, g, b, a] = fill(x, y);
      const idx = (y * width + x) * 4;
      buf[idx] = r;
      buf[idx + 1] = g;
      buf[idx + 2] = b;
      buf[idx + 3] = a;
    }
  }
  return buf;
}

describe("dynamic ambientPalette RGB extraction", () => {
  afterEach(() => {
    clearAmbientPaletteCache();
  });

  it("extracts crimson red from red-dominant artwork on dark background", () => {
    const data = makeSolidBuffer(32, 32, (x, y) => {
      if (x >= 8 && x < 24 && y >= 6 && y < 26) {
        return [210, 32, 38, 255];
      }
      return [12, 12, 14, 255];
    });

    const palette = extractPaletteFromPixels(data, 32, 32);
    expect(palette).not.toBeNull();
    const [r, g, b] = parseRgb(palette!.primaryRgb);
    expect(r).toBeGreaterThan(170);
    expect(g).toBeLessThan(80);
    expect(b).toBeLessThan(80);
  });

  it("extracts cyan/blue from cyan-blue artwork", () => {
    const data = makeSolidBuffer(32, 32, (x, y) => {
      if (x >= 6 && x < 26 && y >= 6 && y < 26) {
        return [24, 175, 230, 255];
      }
      return [10, 14, 20, 255];
    });

    const palette = extractPaletteFromPixels(data, 32, 32);
    expect(palette).not.toBeNull();
    const [r, g, b] = parseRgb(palette!.primaryRgb);
    expect(b).toBeGreaterThan(170);
    expect(g).toBeGreaterThan(120);
    expect(r).toBeLessThan(70);
  });

  it("extracts warm yellow from yellow-dominant artwork", () => {
    const data = makeSolidBuffer(32, 32, (x, y) => {
      if (x >= 6 && x < 26 && y >= 6 && y < 26) {
        return [240, 205, 30, 255];
      }
      return [16, 16, 16, 255];
    });

    const palette = extractPaletteFromPixels(data, 32, 32);
    expect(palette).not.toBeNull();
    const [r, g, b] = parseRgb(palette!.primaryRgb);
    expect(r).toBeGreaterThan(180);
    expect(g).toBeGreaterThan(150);
    expect(b).toBeLessThan(80);
  });

  it("preserves balanced neutral RGB for monochrome grayscale artwork", () => {
    const data = makeSolidBuffer(32, 32, (x, y) => {
      const shade = (x + y) % 2 === 0 ? 128 : 165;
      return [shade, shade, shade, 255];
    });

    const palette = extractPaletteFromPixels(data, 32, 32);
    expect(palette).not.toBeNull();
    const [r, g, b] = parseRgb(palette!.primaryRgb);
    expect(Math.abs(r - g)).toBeLessThanOrEqual(2);
    expect(Math.abs(g - b)).toBeLessThanOrEqual(2);
    expect(r).toBeGreaterThanOrEqual(120);
  });

  it("weights center artwork higher than outer border banners", () => {
    // Outer 3px border is neon green, inner core has rich purple subject
    const data = makeSolidBuffer(32, 32, (x, y) => {
      const isBorder = x < 3 || x >= 29 || y < 3 || y >= 29;
      if (isBorder) return [30, 220, 60, 255];
      if (x >= 8 && x < 24 && y >= 8 && y < 24) {
        return [155, 45, 220, 255];
      }
      return [12, 12, 15, 255];
    });

    const palette = extractPaletteFromPixels(data, 32, 32);
    expect(palette).not.toBeNull();
    const [r, g, b] = parseRgb(palette!.primaryRgb);
    // Purple subject should dominate over border green
    expect(b).toBeGreaterThan(g);
    expect(r).toBeGreaterThan(g);
  });

  it("applies CSS variables and resets cleanly when disabled", () => {
    const sample = {
      primaryRgb: "40 180 240",
      glowRgb: "25 140 210",
      accentRgb: "235 90 120",
    };

    applyAmbientPalette(sample, true);
    expect(document.documentElement.dataset.ambient).toBe("on");
    expect(document.documentElement.style.getPropertyValue("--ambient-primary")).toBe(
      "40 180 240",
    );
    expect(document.documentElement.style.getPropertyValue("--ambient-glow")).toBe(
      "25 140 210",
    );

    applyAmbientPalette(sample, false);
    expect(document.documentElement.dataset.ambient).toBe("off");
    expect(document.documentElement.style.getPropertyValue("--ambient-primary")).toBe(
      DEFAULT_AMBIENT_PALETTE.primaryRgb,
    );
    expect(document.documentElement.style.getPropertyValue("--ambient-glow")).toBe(
      DEFAULT_AMBIENT_PALETTE.glowRgb,
    );
  });

  it("returns neutral default palette when no image source is available (no hardcoded game colors)", async () => {
    const palette = await extractAmbientPalette(null, "Cyberpunk 2077");
    expect(palette).toEqual(DEFAULT_AMBIENT_PALETTE);
  });
});
