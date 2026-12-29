import type { AppearanceSettings, CustomTheme, ThemeSelection } from "../types/ipc";
import { DEFAULT_APPEARANCE, DEFAULT_THEME_ID, THEME_PRESETS } from "./presets";

export type AppearanceTarget = "desktop" | "console";

export function normalizeAppearance(appearance: AppearanceSettings | undefined): AppearanceSettings {
  return appearance ?? DEFAULT_APPEARANCE;
}

/** The console selection is only editable once console mode stops following desktop. */
export function effectiveTarget(appearance: AppearanceSettings, target: AppearanceTarget): AppearanceTarget {
  return target === "console" && !appearance.consoleFollowsDesktop ? "console" : "desktop";
}

export function updateSelection(
  appearance: AppearanceSettings,
  target: AppearanceTarget,
  patch: Partial<ThemeSelection>,
): AppearanceSettings {
  const key = effectiveTarget(appearance, target);
  return { ...appearance, [key]: { ...appearance[key], ...patch } };
}

export function setConsoleFollowsDesktop(
  appearance: AppearanceSettings,
  follows: boolean,
): AppearanceSettings {
  // Seed an independent console theme from the desktop one so the switch is not jarring.
  if (!follows && appearance.consoleFollowsDesktop) {
    return { ...appearance, consoleFollowsDesktop: false, console: { ...appearance.desktop } };
  }
  return { ...appearance, consoleFollowsDesktop: follows };
}

export function addCustomTheme(
  appearance: AppearanceSettings,
  theme: CustomTheme,
  target: AppearanceTarget,
): AppearanceSettings {
  const others = appearance.customThemes.filter((existing) => existing.id !== theme.id);
  const next = { ...appearance, customThemes: [...others, theme] };
  return updateSelection(next, target, { themeId: theme.id });
}

/** Removes a custom theme and moves any selection that used it back to Obsidian. */
export function removeCustomTheme(appearance: AppearanceSettings, id: string): AppearanceSettings {
  const reset = (selection: ThemeSelection): ThemeSelection =>
    selection.themeId === id ? { ...selection, themeId: DEFAULT_THEME_ID } : selection;
  return {
    ...appearance,
    desktop: reset(appearance.desktop),
    console: reset(appearance.console),
    customThemes: appearance.customThemes.filter((theme) => theme.id !== id),
  };
}

export function resetAppearance(appearance: AppearanceSettings): AppearanceSettings {
  return {
    ...DEFAULT_APPEARANCE,
    customThemes: appearance.customThemes,
    trustedThemeKeys: appearance.trustedThemeKeys,
  };
}

export function setCodeThemesEnabled(
  appearance: AppearanceSettings,
  enabled: boolean,
): AppearanceSettings {
  return { ...appearance, codeThemesEnabled: enabled };
}

export function setThemeSafeMode(
  appearance: AppearanceSettings,
  safeMode: boolean,
): AppearanceSettings {
  return { ...appearance, themeSafeMode: safeMode };
}

export interface ThemeOption {
  id: string;
  builtin: boolean;
  isPackage: boolean;
  trustState?: CustomTheme["package"] extends infer P
    ? P extends { trustState: infer T }
      ? T
      : never
    : never;
  /** i18n key for built-ins, literal name for imported themes. */
  label: string;
  swatch: { base: string; panel: string; accent: string; text: string };
}

export function listThemeOptions(customThemes: readonly CustomTheme[]): ThemeOption[] {
  return [
    ...THEME_PRESETS.map((preset) => ({
      id: preset.id,
      builtin: true,
      isPackage: false,
      label: `appearance.presets.${preset.id}`,
      swatch: {
        base: preset.tokens.surfaceBase,
        panel: preset.tokens.surfacePlate,
        accent: preset.tokens.accent,
        text: preset.tokens.textPrimary,
      },
    })),
    ...customThemes.map((theme) => ({
      id: theme.id,
      builtin: false,
      isPackage: Boolean(theme.package),
      trustState: theme.package?.trustState,
      label: theme.name,
      swatch: {
        base: theme.tokens.surfaceBase,
        panel: theme.tokens.surfacePlate,
        accent: theme.tokens.accent,
        text: theme.tokens.textPrimary,
      },
    })),
  ];
}
