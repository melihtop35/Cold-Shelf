import { describe, expect, it } from "vitest";
import type { StoreKind } from "../types/ipc";
import { getStoreButtonTheme, STORE_THEME } from "../utils/storeTheme";

const ALL_STORES: StoreKind[] = [
  "steam",
  "gog",
  "epic",
  "ea",
  "ubisoft",
  "amazon",
  "xbox",
  "playstation",
  "manual",
];

function relativeLuminance(hex: string): number {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const linearize = (c: number) =>
    c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  return 0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b);
}

function contrastRatio(hexA: string, hexB: string): number {
  const l1 = relativeLuminance(hexA);
  const l2 = relativeLuminance(hexB);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

describe("Store button brand theme & WCAG AA compliance", () => {
  it("defines distinct brand themes with interactive and modal styling states for every StoreKind", () => {
    for (const store of ALL_STORES) {
      const theme = getStoreButtonTheme(store);
      expect(STORE_THEME[store]).toBe(theme);
      expect(theme.accentHex).toMatch(/^#[0-9a-f]{6}$/i);
      expect(theme.buttonClass).toContain("hover:");
      expect(theme.buttonClass).toContain("active:");
      expect(theme.buttonClass).toContain("focus-visible:");
      expect(theme.buttonClass).toContain("disabled:");
      expect(theme.topBarClass).toContain("bg-gradient-to-r");
      expect(theme.modalBorderClass.length).toBeGreaterThan(0);
      expect(theme.heroGlowBackground).toContain("radial-gradient");
      expect(theme.posterBorderClass.length).toBeGreaterThan(0);
      expect(theme.watermarkColorClass.length).toBeGreaterThan(0);
      expect(theme.activeTabClass.length).toBeGreaterThan(0);
      expect(theme.telemetryBorderClass).toContain("border-l-2");
      expect(theme.accentTextClass.length).toBeGreaterThan(0);
      expect(theme.closeButtonHoverClass).toContain("hover:");
    }
  });

  it("ensures every store action button meets WCAG AA (>= 4.5:1) text contrast", () => {
    for (const store of ALL_STORES) {
      const theme = getStoreButtonTheme(store);
      const ratio = contrastRatio(theme.backgroundHex, theme.textHex);
      expect(ratio, `${store} contrast ratio (${ratio.toFixed(2)})`).toBeGreaterThanOrEqual(4.5);
    }
  });
});
