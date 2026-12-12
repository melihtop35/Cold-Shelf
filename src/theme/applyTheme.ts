import type { AppearanceSettings, ThemeSelection, UiMode } from "../types/ipc";
import { mixHex } from "./colors";
import { resolveTheme, SHADES, selectionForMode, type ResolvedTheme } from "./presets";

/** Every inline custom property the theme engine may own on the root element. */
export const MANAGED_THEME_VARS: readonly string[] = [
  ...SHADES.map((shade) => `--color-amber-${shade}`),
  ...SHADES.map((shade) => `--color-zinc-${shade}`),
  "--surface-base",
  "--surface-panel",
  "--surface-plate",
  "--text-primary",
  "--text-muted",
  "--focus-ring",
  "--console-focus",
  "--console-focus-strong",
  "--console-bg",
  "--console-text",
];

export function themeCssVariables(resolved: ResolvedTheme): Record<string, string> {
  if (resolved.isBaseline) return {};
  const { tokens, accentScale, neutralScale } = resolved;
  const vars: Record<string, string> = {
    "--surface-base": tokens.surfaceBase,
    "--surface-panel": tokens.surfacePanel,
    "--surface-plate": tokens.surfacePlate,
    "--text-primary": tokens.textPrimary,
    "--text-muted": tokens.textMuted,
    "--focus-ring": tokens.focusRing,
    "--console-focus": tokens.consoleFocus,
    "--console-focus-strong": mixHex(tokens.consoleFocus, "#ffffff", 0.45),
    "--console-bg": resolved.consoleBackground,
    "--console-text": tokens.textPrimary,
  };
  for (const shade of SHADES) {
    vars[`--color-amber-${shade}`] = accentScale[shade];
    if (neutralScale) vars[`--color-zinc-${shade}`] = neutralScale[shade];
  }
  return vars;
}

export function applyThemeSelection(
  root: HTMLElement,
  selection: ThemeSelection,
  appearance: AppearanceSettings,
): ResolvedTheme {
  const resolved = resolveTheme(selection, appearance.customThemes);
  for (const name of MANAGED_THEME_VARS) root.style.removeProperty(name);
  for (const [name, value] of Object.entries(themeCssVariables(resolved))) {
    root.style.setProperty(name, value);
  }
  root.dataset.theme = resolved.themeId;
  root.dataset.density = selection.density;
  root.dataset.radius = selection.radius;
  root.dataset.uiScale = selection.uiScale;
  root.dataset.textScale = selection.textScale ?? "default";
  root.dataset.motion = selection.motion;
  return resolved;
}

/** Applies the desktop selection, or the console one when console mode has its own theme. */
export function applyAppearance(
  root: HTMLElement,
  appearance: AppearanceSettings,
  uiMode: UiMode,
): ResolvedTheme {
  return applyThemeSelection(root, selectionForMode(appearance, uiMode), appearance);
}
