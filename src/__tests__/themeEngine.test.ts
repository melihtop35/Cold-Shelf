import { describe, expect, it } from "vitest";
import type { AppearanceSettings, CustomTheme, ThemeTokens } from "../types/ipc";
import { applyAppearance, MANAGED_THEME_VARS } from "../theme/applyTheme";
import {
  addCustomTheme,
  removeCustomTheme,
  setConsoleFollowsDesktop,
  updateSelection,
} from "../theme/appearanceState";
import { contrastRatio, isHexColor, relativeLuminance } from "../theme/colors";
import {
  ACCENT_OPTIONS,
  DEFAULT_APPEARANCE,
  DEFAULT_THEME_SELECTION,
  PALETTES,
  resolveTheme,
  THEME_PRESETS,
} from "../theme/presets";

const SURFACE_KEYS = ["surfaceBase", "surfacePanel", "surfacePlate"] as const;

/** Mirrors `coldshelf_core::themes::validate_theme_tokens` so exports never fail the backend gate. */
function assertTokensValid(tokens: ThemeTokens, minText = 4.5) {
  for (const value of Object.values(tokens)) expect(isHexColor(value)).toBe(true);
  for (const key of SURFACE_KEYS) expect(relativeLuminance(tokens[key])).toBeLessThanOrEqual(0.08);
  for (const key of SURFACE_KEYS) {
    expect(contrastRatio(tokens.textPrimary, tokens[key])).toBeGreaterThanOrEqual(minText);
    expect(contrastRatio(tokens.textMuted, tokens[key])).toBeGreaterThanOrEqual(minText);
  }
  for (const key of ["focusRing", "consoleFocus", "accent"] as const) {
    expect(contrastRatio(tokens[key], tokens.surfaceBase)).toBeGreaterThanOrEqual(3);
  }
}

const CUSTOM: CustomTheme = {
  id: "custom-ice",
  name: "Ice",
  author: null,
  tokens: {
    accent: "#60a5fa",
    surfaceBase: "#05070c",
    surfacePanel: "#0b0f18",
    surfacePlate: "#121826",
    textPrimary: "#e8eef8",
    textMuted: "#9aa8bf",
    focusRing: "#60a5fa",
    consoleFocus: "#93c5fd",
  },
};

describe("theme presets", () => {
  it("ships five presets whose tokens pass the backend contrast gate", () => {
    expect(THEME_PRESETS.map((preset) => preset.id)).toEqual([
      "obsidian",
      "midnight",
      "emerald",
      "crimson",
      "high-contrast",
    ]);
    for (const preset of THEME_PRESETS) {
      assertTokensValid(preset.tokens, preset.id === "high-contrast" ? 7 : 4.5);
    }
  });

  it("keeps every accent override exportable on every preset", () => {
    for (const preset of THEME_PRESETS) {
      for (const accent of ACCENT_OPTIONS) {
        const resolved = resolveTheme({ ...DEFAULT_THEME_SELECTION, themeId: preset.id, accent }, []);
        assertTokensValid(resolved.tokens, 4.5);
      }
    }
  });

  it("falls back to Obsidian for unknown theme ids and resolves custom themes", () => {
    expect(resolveTheme({ ...DEFAULT_THEME_SELECTION, themeId: "custom-gone" }, []).themeId).toBe("obsidian");
    const custom = resolveTheme({ ...DEFAULT_THEME_SELECTION, themeId: CUSTOM.id }, [CUSTOM]);
    expect(custom.themeId).toBe(CUSTOM.id);
    expect(custom.accentScale[500]).toBe(CUSTOM.tokens.accent);
    expect(custom.neutralScale?.[950]).toBe(CUSTOM.tokens.surfaceBase);
  });
});

describe("applyAppearance", () => {
  it("leaves the stylesheet untouched for the Obsidian baseline", () => {
    const root = document.createElement("div");
    root.style.setProperty("--color-amber-500", "#ff0000");
    applyAppearance(root, DEFAULT_APPEARANCE, "desktop");
    for (const name of MANAGED_THEME_VARS) expect(root.style.getPropertyValue(name)).toBe("");
    expect(root.dataset.theme).toBe("obsidian");
    expect(root.dataset.density).toBe("normal");
    expect(root.dataset.motion).toBe("full");
    expect(root.dataset.textScale).toBe("default");
  });

  it("overrides accent and neutral variables and data attributes for other presets", () => {
    const root = document.createElement("div");
    const appearance: AppearanceSettings = {
      ...DEFAULT_APPEARANCE,
      desktop: {
        ...DEFAULT_THEME_SELECTION,
        themeId: "midnight",
        accent: "violet",
        density: "compact",
        radius: "round",
        uiScale: "large",
        textScale: "extra_large",
        motion: "off",
      },
    };
    applyAppearance(root, appearance, "desktop");
    expect(root.style.getPropertyValue("--color-amber-500")).toBe(PALETTES.violet[500]);
    expect(root.style.getPropertyValue("--color-zinc-900")).toBe(PALETTES.slate[900]);
    expect(root.style.getPropertyValue("--surface-base")).toBe("#070b14");
    expect(root.style.getPropertyValue("--focus-ring")).toBe(PALETTES.violet[500]);
    expect(root.dataset).toMatchObject({
      theme: "midnight",
      density: "compact",
      radius: "round",
      uiScale: "large",
      textScale: "extra_large",
      motion: "off",
    });

    applyAppearance(root, DEFAULT_APPEARANCE, "desktop");
    expect(root.style.getPropertyValue("--color-amber-500")).toBe("");
  });

  it("uses the separate console theme only in console mode when not following desktop", () => {
    const root = document.createElement("div");
    const appearance: AppearanceSettings = {
      ...DEFAULT_APPEARANCE,
      consoleFollowsDesktop: false,
      console: { ...DEFAULT_THEME_SELECTION, themeId: "crimson" },
    };
    expect(applyAppearance(root, appearance, "desktop").themeId).toBe("obsidian");
    expect(applyAppearance(root, appearance, "console").themeId).toBe("crimson");
    expect(applyAppearance(root, { ...appearance, consoleFollowsDesktop: true }, "console").themeId).toBe(
      "obsidian",
    );
  });
});

describe("appearance state helpers", () => {
  it("edits desktop while the console follows it and seeds an independent console theme", () => {
    const edited = updateSelection(DEFAULT_APPEARANCE, "console", { themeId: "emerald" });
    expect(edited.desktop.themeId).toBe("emerald");
    expect(edited.console.themeId).toBe("obsidian");

    const split = setConsoleFollowsDesktop(edited, false);
    expect(split.console.themeId).toBe("emerald");
    expect(updateSelection(split, "console", { themeId: "crimson" }).desktop.themeId).toBe("emerald");
  });

  it("selects imported themes and resets selections when a custom theme is deleted", () => {
    const withCustom = addCustomTheme(
      setConsoleFollowsDesktop(DEFAULT_APPEARANCE, false),
      CUSTOM,
      "console",
    );
    expect(withCustom.customThemes).toHaveLength(1);
    expect(withCustom.console.themeId).toBe(CUSTOM.id);

    const replaced = addCustomTheme(withCustom, { ...CUSTOM, name: "Ice v2" }, "desktop");
    expect(replaced.customThemes).toHaveLength(1);
    expect(replaced.desktop.themeId).toBe(CUSTOM.id);

    const removed = removeCustomTheme(replaced, CUSTOM.id);
    expect(removed.customThemes).toHaveLength(0);
    expect(removed.desktop.themeId).toBe("obsidian");
    expect(removed.console.themeId).toBe("obsidian");
  });
});
