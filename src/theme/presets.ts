import type {
  AppearanceSettings,
  CustomTheme,
  ThemeAccent,
  ThemeSelection,
  ThemeTokens,
  UiMode,
} from "../types/ipc";
import { mixHex } from "./colors";

export const SHADES = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950] as const;
export type Shade = (typeof SHADES)[number];
export type ColorScale = Record<Shade, string>;

function scale(values: readonly string[]): ColorScale {
  return Object.fromEntries(SHADES.map((shade, i) => [shade, values[i]])) as ColorScale;
}

/** Tailwind palettes used for the accent swatches and built-in neutrals. */
export const PALETTES = {
  amber: scale(["#fffbeb", "#fef3c7", "#fde68a", "#fcd34d", "#fbbf24", "#f59e0b", "#d97706", "#b45309", "#92400e", "#78350f", "#451a03"]),
  orange: scale(["#fff7ed", "#ffedd5", "#fed7aa", "#fdba74", "#fb923c", "#f97316", "#ea580c", "#c2410c", "#9a3412", "#7c2d12", "#431407"]),
  rose: scale(["#fff1f2", "#ffe4e6", "#fecdd3", "#fda4af", "#fb7185", "#f43f5e", "#e11d48", "#be123c", "#9f1239", "#881337", "#4c0519"]),
  violet: scale(["#f5f3ff", "#ede9fe", "#ddd6fe", "#c4b5fd", "#a78bfa", "#8b5cf6", "#7c3aed", "#6d28d9", "#5b21b6", "#4c1d95", "#2e1065"]),
  sky: scale(["#f0f9ff", "#e0f2fe", "#bae6fd", "#7dd3fc", "#38bdf8", "#0ea5e9", "#0284c7", "#0369a1", "#075985", "#0c4a6e", "#082f49"]),
  teal: scale(["#f0fdfa", "#ccfbf1", "#99f6e4", "#5eead4", "#2dd4bf", "#14b8a6", "#0d9488", "#0f766e", "#115e59", "#134e4a", "#042f2e"]),
  emerald: scale(["#ecfdf5", "#d1fae5", "#a7f3d0", "#6ee7b7", "#34d399", "#10b981", "#059669", "#047857", "#065f46", "#064e3b", "#022c22"]),
  lime: scale(["#f7fee7", "#ecfccb", "#d9f99d", "#bef264", "#a3e635", "#84cc16", "#65a30d", "#4d7c0f", "#3f6212", "#365314", "#1a2e05"]),
  slate: scale(["#f8fafc", "#f1f5f9", "#e2e8f0", "#cbd5e1", "#94a3b8", "#64748b", "#475569", "#334155", "#1e293b", "#0f172a", "#020617"]),
  zinc: scale(["#fafafa", "#f4f4f5", "#e4e4e7", "#d4d4d8", "#a1a1aa", "#71717a", "#52525b", "#3f3f46", "#27272a", "#18181b", "#09090b"]),
} as const;

export type AccentPaletteName = Exclude<ThemeAccent, "theme_default">;
export const ACCENT_OPTIONS: readonly ThemeAccent[] = [
  "theme_default",
  "amber",
  "orange",
  "rose",
  "violet",
  "sky",
  "teal",
  "emerald",
  "lime",
];

export type BuiltinThemeId = "obsidian" | "midnight" | "emerald" | "crimson" | "high-contrast";
export const DEFAULT_THEME_ID: BuiltinThemeId = "obsidian";
export const MAX_CUSTOM_THEMES = 16;

export interface ThemePreset {
  id: BuiltinThemeId;
  tokens: ThemeTokens;
  accentPalette: AccentPaletteName;
  /** `null` keeps the stylesheet's zinc palette; `"derived"` tints it from the tokens. */
  neutral: ColorScale | "derived" | null;
  consoleBackground: string;
}

export const THEME_PRESETS: readonly ThemePreset[] = [
  {
    id: "obsidian",
    accentPalette: "amber",
    neutral: null,
    consoleBackground: "#07080b",
    tokens: {
      accent: "#f59e0b",
      surfaceBase: "#090a0d",
      surfacePanel: "#111318",
      surfacePlate: "#181b22",
      textPrimary: "#e6e8ee",
      textMuted: "#a1a1aa",
      focusRing: "#f59e0b",
      consoleFocus: "#fbbf24",
    },
  },
  {
    id: "midnight",
    accentPalette: "sky",
    neutral: PALETTES.slate,
    consoleBackground: "#050913",
    tokens: {
      accent: "#38bdf8",
      surfaceBase: "#070b14",
      surfacePanel: "#0d1424",
      surfacePlate: "#141d30",
      textPrimary: "#e2e8f0",
      textMuted: "#94a3b8",
      focusRing: "#38bdf8",
      consoleFocus: "#7dd3fc",
    },
  },
  {
    id: "emerald",
    accentPalette: "emerald",
    neutral: "derived",
    consoleBackground: "#040a07",
    tokens: {
      accent: "#10b981",
      surfaceBase: "#060d0a",
      surfacePanel: "#0c1612",
      surfacePlate: "#13201a",
      textPrimary: "#e3efe8",
      textMuted: "#9db5a8",
      focusRing: "#34d399",
      consoleFocus: "#6ee7b7",
    },
  },
  {
    id: "crimson",
    accentPalette: "rose",
    neutral: "derived",
    consoleBackground: "#0a0507",
    tokens: {
      accent: "#f43f5e",
      surfaceBase: "#0e0709",
      surfacePanel: "#181012",
      surfacePlate: "#22161a",
      textPrimary: "#f1e4e6",
      textMuted: "#bba3a8",
      focusRing: "#fb7185",
      consoleFocus: "#fda4af",
    },
  },
  {
    id: "high-contrast",
    accentPalette: "amber",
    neutral: scale(["#ffffff", "#fafafa", "#f4f4f5", "#e4e4e7", "#d4d4d8", "#b4b4bb", "#8a8a93", "#5c5c66", "#3a3a42", "#1c1c20", "#000000"]),
    consoleBackground: "#000000",
    tokens: {
      accent: "#fbbf24",
      surfaceBase: "#000000",
      surfacePanel: "#0a0a0a",
      surfacePlate: "#141414",
      textPrimary: "#ffffff",
      textMuted: "#d4d4d8",
      focusRing: "#fde047",
      consoleFocus: "#fde047",
    },
  },
];

export function findPreset(id: string): ThemePreset | undefined {
  return THEME_PRESETS.find((preset) => preset.id === id);
}

export const DEFAULT_THEME_SELECTION: ThemeSelection = {
  themeId: DEFAULT_THEME_ID,
  accent: "theme_default",
  density: "normal",
  radius: "normal",
  uiScale: "default",
  textScale: "default",
  motion: "full",
};

export const DEFAULT_APPEARANCE: AppearanceSettings = {
  desktop: DEFAULT_THEME_SELECTION,
  consoleFollowsDesktop: true,
  console: DEFAULT_THEME_SELECTION,
  customThemes: [],
  codeThemesEnabled: false,
  themeSafeMode: false,
  trustedThemeKeys: [],
};

/** Accent ramp derived from one hex value, used by imported custom themes. */
export function deriveAccentScale(accent: string): ColorScale {
  return scale([
    mixHex(accent, "#ffffff", 0.9),
    mixHex(accent, "#ffffff", 0.8),
    mixHex(accent, "#ffffff", 0.6),
    mixHex(accent, "#ffffff", 0.4),
    mixHex(accent, "#ffffff", 0.2),
    accent,
    mixHex(accent, "#000000", 0.15),
    mixHex(accent, "#000000", 0.32),
    mixHex(accent, "#000000", 0.48),
    mixHex(accent, "#000000", 0.6),
    mixHex(accent, "#000000", 0.75),
  ]);
}

/** Neutral ramp anchored on surfaces and text so `zinc-*` utilities follow the theme. */
export function deriveNeutralScale(tokens: ThemeTokens): ColorScale {
  const { surfaceBase, surfacePanel, surfacePlate, textMuted, textPrimary } = tokens;
  return scale([
    mixHex(textPrimary, "#ffffff", 0.5),
    textPrimary,
    mixHex(textMuted, textPrimary, 0.8),
    mixHex(textMuted, textPrimary, 0.55),
    textMuted,
    mixHex(surfacePlate, textMuted, 0.72),
    mixHex(surfacePlate, textMuted, 0.5),
    mixHex(surfacePlate, textMuted, 0.3),
    mixHex(surfacePlate, textMuted, 0.12),
    surfacePanel,
    surfaceBase,
  ]);
}

export interface ResolvedTheme {
  themeId: string;
  /** True when nothing deviates from the stylesheet defaults (Obsidian + amber). */
  isBaseline: boolean;
  tokens: ThemeTokens;
  accentScale: ColorScale;
  neutralScale: ColorScale | null;
  consoleBackground: string;
}

/**
 * Resolves the effective palette for a selection. Unknown ids fall back to
 * Obsidian so a deleted custom theme can never leave the UI unstyled.
 */
export function resolveTheme(
  selection: ThemeSelection,
  customThemes: readonly CustomTheme[],
): ResolvedTheme {
  const preset = findPreset(selection.themeId);
  const custom = preset ? undefined : customThemes.find((theme) => theme.id === selection.themeId);
  const base = preset ?? (custom ? undefined : findPreset(DEFAULT_THEME_ID)!);
  const themeId = base?.id ?? custom!.id;
  const baseTokens = base?.tokens ?? custom!.tokens;

  let accentScale: ColorScale;
  let tokens: ThemeTokens = { ...baseTokens };
  if (selection.accent !== "theme_default") {
    accentScale = PALETTES[selection.accent];
    tokens = {
      ...tokens,
      accent: accentScale[500],
      focusRing: accentScale[500],
      consoleFocus: accentScale[400],
    };
  } else {
    accentScale = base ? PALETTES[base.accentPalette] : deriveAccentScale(baseTokens.accent);
  }

  const neutralScale =
    !base || base.neutral === "derived" ? deriveNeutralScale(baseTokens) : base.neutral;
  const consoleBackground = base?.consoleBackground ?? mixHex(baseTokens.surfaceBase, "#000000", 0.25);
  const isBaseline =
    themeId === DEFAULT_THEME_ID && (selection.accent === "theme_default" || selection.accent === "amber");
  return { themeId, isBaseline, tokens, accentScale, neutralScale, consoleBackground };
}

export function selectionForMode(
  appearance: AppearanceSettings | undefined,
  uiMode: UiMode,
): ThemeSelection {
  const resolved = appearance ?? DEFAULT_APPEARANCE;
  return uiMode === "console" && !resolved.consoleFollowsDesktop ? resolved.console : resolved.desktop;
}
