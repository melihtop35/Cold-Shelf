import { describe, expect, it } from "vitest";
import "../i18n";
import {
  CALIBRATION_RULER_SPEC,
  computeBackLayout,
  computeFrontLayout,
  computeSpineLayout,
  computeStickerSlots,
  getCropMarkBoxes,
  type RectMm,
} from "../components/print-studio/layoutMetrics";
import { ALL_TEMPLATES, buildAutoDesign, getTemplateGeometry } from "../components/print-studio/templates";
import { papercraftLayout } from "../components/print-studio/papercraftLayout";
import { PHYSICAL_SPECS } from "../types/ipc";

function rectsOverlap(a: RectMm, b: RectMm): boolean {
  return (
    a.x < b.x + b.w - 0.01 &&
    a.x + a.w - 0.01 > b.x &&
    a.y < b.y + b.h - 0.01 &&
    a.y + a.h - 0.01 > b.y
  );
}

describe("Print Studio Template Geometry & Non-Overlapping Layouts", () => {
  const sampleDesign = {
    ...buildAutoDesign(null, "#004", "bluray_case"),
    title: "Super Long Collector Edition Game Title For Overflow Check",
    subtitle: "Definitive Preservation Release Edition",
    developer: "Nordic Studio Interactive",
    releaseYear: "2025",
    genres: ["Action", "Adventure"],
    editionBadge: "COLLECTOR'S EDITION",
    ageRating: "PEGI 18",
    featureTags: ["BLAKE3", "RS-PARITY", "DRM-FREE", "A4-300DPI"],
    frontStyle: "header_band" as const,
  };

  it("keeps trim, bleed, and crop marks within A4 page bounds and clear of calibration ruler for all 6 templates", () => {
    for (const tpl of ALL_TEMPLATES) {
      const geom = getTemplateGeometry(tpl);
      const rulerTopY = geom.pageHeightMm - CALIBRATION_RULER_SPEC.bottomOffsetMm - CALIBRATION_RULER_SPEC.majorTickMm;
      const cropBoxes = getCropMarkBoxes(geom);
      expect(cropBoxes.length).toBeGreaterThan(0);

      for (const box of cropBoxes) {
        expect(box.x).toBeGreaterThanOrEqual(geom.bleedMm);
        expect(box.y).toBeGreaterThanOrEqual(geom.bleedMm);
        expect(box.x + box.w + geom.bleedMm).toBeLessThanOrEqual(geom.pageWidthMm);
        expect(box.y + box.h + geom.bleedMm).toBeLessThanOrEqual(geom.pageHeightMm);

        const bottomCropEnd = box.y + box.h + geom.bleedMm + 5.5;
        expect(bottomCropEnd).toBeLessThan(rulerTopY);
      }
    }
  });

  it("computes non-overlapping front badges/footer/logo boxes even on compact GameCard (63x88mm)", () => {
    const panels: Array<[number, number]> = [
      [129.5, 161],
      [129.5, 183],
      [120, 120],
      [PHYSICAL_SPECS.triFold.outerWidthMm, PHYSICAL_SPECS.triFold.bodyHeightMm],
      [63, 88],
    ];

    for (const [w, h] of panels) {
      const f = computeFrontLayout(w, h, sampleDesign, "STEAM");
      expect(f.placeholderBox.w).toBeGreaterThanOrEqual(10);
      expect(f.placeholderBox.h).toBeGreaterThanOrEqual(10);
      expect(f.titleY).toBeLessThanOrEqual(h);
      expect(f.subY).toBeLessThanOrEqual(h);
      expect(f.logoBox.y + f.logoBox.h).toBeLessThanOrEqual(h - f.footerH + 0.01);

      if (f.storeBadgeRect && f.ageRatingRect) {
        expect(rectsOverlap(f.storeBadgeRect, f.ageRatingRect)).toBe(false);
      }
      if (f.editionBadgeRect && f.ageRatingRect) {
        expect(rectsOverlap(f.editionBadgeRect, f.ageRatingRect)).toBe(false);
      }
      if (f.storeBadgeRect) {
        expect(f.storeBadgeRect.x + f.storeBadgeRect.w).toBeLessThanOrEqual(w - f.pad + 0.01);
      }
    }
  });

  it("computes strict non-overlapping back layouts across Full, Medium, and Compact GameCard sizes", () => {
    const backs: Array<[number, number]> = [
      [129.5, 161],
      [129.5, 183],
      [137, 118],
      [PHYSICAL_SPECS.triFold.innerWidthMm, PHYSICAL_SPECS.triFold.bodyHeightMm],
      [63, 88],
    ];

    for (const [w, h] of backs) {
      const b = computeBackLayout(w, h, sampleDesign, 3, true);
      expect(b.tableRect).not.toBeNull();
      expect(b.qrRect).not.toBeNull();
      if (b.tableRect && b.qrRect) {
        expect(rectsOverlap(b.tableRect, b.qrRect)).toBe(false);
        expect(b.tableRect.x + b.tableRect.w).toBeLessThanOrEqual(b.qrRect.x);
      }
      if (b.heroRect) {
        expect(b.heroRect.y + b.heroRect.h).toBeLessThan(b.bottomBlockY);
      }
      if (b.descBox) {
        expect(b.descBox.y + b.descBox.h).toBeLessThanOrEqual(b.bottomBlockY);
      }
      if (b.shotsBox) {
        expect(b.shotsBox.y + b.shotsBox.shotH).toBeLessThanOrEqual(b.bottomBlockY);
      }
      if (b.tagsY !== null) {
        expect(b.tagsY + b.tagH).toBeLessThanOrEqual(b.bottomBlockY);
      }
    }
  });

  it("handles narrow 6.5mm CD jewel spine and standard 14mm spines cleanly", () => {
    for (const [w, h] of [
      [14, 161],
      [14, 183],
      [6.5, 118],
    ] as const) {
      const s = computeSpineLayout(w, h, sampleDesign, "STEAM");
      expect(s.titleTopY).toBeGreaterThan(s.csY);
      expect(s.titleBottomY).toBeGreaterThan(s.titleTopY + 20);
      if (s.storeBadgeRect) {
        expect(s.storeBadgeRect.x).toBeGreaterThanOrEqual(0);
        expect(s.storeBadgeRect.x + s.storeBadgeRect.w).toBeLessThanOrEqual(w);
        expect(s.storeBadgeRect.y).toBeGreaterThan(s.titleBottomY);
        expect(s.volumeY).toBeGreaterThan(s.storeBadgeRect.y + s.storeBadgeRect.h);
      }
    }
  });

  it("places 6 symmetric sticker zones cleanly inside 176x238mm sheet without overlap", () => {
    const geom = getTemplateGeometry("sticker_sheet");
    const slots = computeStickerSlots(geom.originXMm, geom.originYMm, sampleDesign, true);
    expect(slots).toHaveLength(6);

    for (let i = 0; i < slots.length; i++) {
      const a = slots[i];
      expect(a.rect.x).toBeGreaterThanOrEqual(geom.originXMm);
      expect(a.rect.x + a.rect.w).toBeLessThanOrEqual(geom.originXMm + geom.trimWidthMm);
      expect(a.rect.y + a.rect.h).toBeLessThanOrEqual(geom.originYMm + geom.trimHeightMm);
      expect(a.textMaxW).toBeGreaterThanOrEqual(30);
      if (a.qrRect && a.coverRect) {
        expect(rectsOverlap(a.coverRect, a.qrRect)).toBe(false);
      }
      for (let j = i + 1; j < slots.length; j++) {
        expect(rectsOverlap(a.rect, slots[j].rect)).toBe(false);
      }
    }
  });

  it("keeps the default book sleeve geometry consistent with the physical material and disc", () => {
    const geom = getTemplateGeometry("papercraft_insert");
    const design = buildAutoDesign(null, "#001", "papercraft_insert");
    const paper = papercraftLayout(design);
    expect(geom.trimWidthMm).toBeCloseTo(paper.width, 3);
    expect(geom.trimHeightMm).toBeCloseTo(paper.height, 3);
    expect(geom.backWidthMm).toBeCloseTo(paper.panelWidth, 3);
    expect(geom.spineWidthMm).toBeCloseTo(paper.spine, 3);
    expect(geom.frontWidthMm).toBeCloseTo(paper.panelWidth, 3);
  });

  it("adapts book sleeve dimensions to media and material without exceeding A4", () => {
    const design = buildAutoDesign(null, "#001", "papercraft_insert");
    for (const thickness of [0.1, 1]) {
      design.cardstockThicknessMm = thickness;
      for (const holder of ["optical_disc", "micro_sd", "full_sd", "modular_usb"] as const) {
        design.mediaHolder = holder;
        design.usbCradle.bodyThicknessMm = 15;
        const layout = papercraftLayout(design);
        expect(layout.width).toBeLessThanOrEqual(287);
        expect(layout.height).toBeLessThanOrEqual(200);
        expect(layout.panelWidth).toBe(holder === "optical_disc" ? 126 : 100);
      }
    }
    design.mediaHolder = "modular_usb";
    design.cardstockThicknessMm = 1;
    expect(papercraftLayout(design).spine).toBe(18);
    expect(papercraftLayout(design).width).toBe(243);
  });
});
