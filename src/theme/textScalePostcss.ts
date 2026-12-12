/**
 * Build-time PostCSS plugin behind the appearance "text size" setting.
 *
 * It rewrites absolute `font-size` declarations (Tailwind `text-*` utilities,
 * arbitrary `text-[11px]` classes and app CSS) to multiply by
 * `--cs-text-scale`. The variable falls back to 1, so the default rendering is
 * unchanged; `src/index.css` sets it from `:root[data-text-scale]`. Relative
 * sizes (`em`, `%`, keywords) already inherit the scaled parent and are left
 * alone so they never compound, and spacing/layout never changes.
 */

export const TEXT_SCALE_VAR = "--cs-text-scale";

const RELATIVE_UNIT = /\d(?:em|ex|ch|lh|%)(?![a-z])/i;
const ABSOLUTE_UNIT = /\d(?:px|rem|pt|vw|vh|vmin|vmax|svh|dvh|lvh)(?![a-z])/i;
const TAILWIND_TEXT_VAR = /^var\(--text-[\w-]+\)$/;

/** Returns the scaled declaration value, or `null` when it must stay untouched. */
export function scaleFontSizeValue(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed || trimmed.includes(TEXT_SCALE_VAR) || RELATIVE_UNIT.test(trimmed)) return null;
  if (!ABSOLUTE_UNIT.test(trimmed) && !TAILWIND_TEXT_VAR.test(trimmed)) return null;
  return `calc(${trimmed} * var(${TEXT_SCALE_VAR}, 1))`;
}

interface FontSizeDeclaration {
  value: string;
}

export function textScalePostcss() {
  return {
    postcssPlugin: "coldshelf-text-scale",
    Declaration: {
      "font-size": (decl: FontSizeDeclaration) => {
        const scaled = scaleFontSizeValue(decl.value);
        if (scaled) decl.value = scaled;
      },
    },
  };
}
textScalePostcss.postcss = true as const;
