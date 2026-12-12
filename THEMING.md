# ColdShelf Theming

This document records the Phase 2.29 evaluation of open-source Playnite themes, describes the native ColdShelf theme contract (format v1), and lists the safety gates that apply to user-installable themes.

## 1. Playnite ecosystem research (inspiration only)

Playnite themes are WPF/XAML resource dictionaries with a `theme.yaml` manifest (`Id`, `Name`, `Author`, `Version`, `Mode`, `ThemeApiVersion`). Desktop and Fullscreen modes are separate theme types. A major `ThemeApiVersion` bump is breaking, and missing files fall back to the default theme. Themes are packed as `.pthm` archives with `Toolbox.exe pack` and distributed through the `JosefNemec/PlayniteAddonDatabase` index. `.pthm` packages cannot contain assemblies, but themes can host extension UI through `PART_*` and `PluginSettings` content controls. Sources: the Playnite theme tutorials at `api.playnite.link/docs/tutorials/themes/` (`various`, `manifestFile` and `distributionAndUpdates`).

### Inventory

| Theme | Mode | Repository / author | License | Theme API | Asset / extension dependencies | Status (last activity) |
| --- | --- | --- | --- | --- | --- | --- |
| Default Desktop | Desktop | JosefNemec/Playnite | MIT | 2.0.0 | Built-in XAML resources | Maintained (2026) |
| Default Fullscreen | Fullscreen | JosefNemec/Playnite | MIT | 2.0.0 | Built-in XAML resources | Maintained (2026) |
| Stardust | Desktop | darklinkpower | MIT | 2.8.0 | `icofont.ttf`; optional SuccessStory, ThemeExtras, ExtraMetadataLoader, BackgroundChanger | Maintained (2025) |
| Helium | Desktop | darklinkpower | MIT | 2.8.0 | Same icon font and optional extensions | Maintained (2025) |
| Harmony | Desktop | darklinkpower | MIT | 2.8.0 | Same icon font and optional extensions | Maintained (2026) |
| Mythic | Desktop | darklinkpower | MIT | 2.8.0 | Same icon font and optional extensions | Maintained (2025) |
| eMixedNiteMC | Desktop | MCC321-QC | MIT | 2.8.0 | Installed Lato font; several extensions | Maintained (2025) |
| DH_Dawn | Desktop | felixkmh | MIT | 2.4.0 | ThemeExtras | Unmaintained (2023) |
| Aniki ReMake | Fullscreen | Mike-Aniki | MIT | 2.10.0 | Aniki Helper extension; bundled fonts and videos | Maintained (2026) |
| Solaris | Fullscreen | And360red | MIT (release only) | 2.10.0 | No public source tree | Maintained (2026) |
| PS5ish | Fullscreen | davidkgriggs | MIT | 2.3.0 | PlayStation-style fonts and audio (trademark caveats) | Unmaintained (2022) |
| Playnite Modern UI | Fullscreen | davidkgriggs | MIT | 2.3.0 | Titillium fonts and audio | Unmaintained (2022) |

The theme code is MIT-licensed, but bundled fonts, icons, videos, audio and brand-like artwork can carry their own licenses or trademark restrictions.

### Concepts vs. implementation

The study kept two groups apart:

- **Visual concepts (adapted):**
  - a sidebar or filter rail beside a library grid;
  - 2:3 cover proportions;
  - a blurred hero background with a logo and metadata strip;
  - a fullscreen focus state that scales up the focused item, glows and dims its neighbours;
  - density and corner-radius variants;
  - a separate desktop and fullscreen (console) appearance.

  ColdShelf already had most of these layouts. Phase 2.29 added a palette, density, radius, interface scale, text size and motion layer on top of them.
- **Implementation assets (excluded):**
  - XAML;
  - `.pthm` packages;
  - `.dll` plugins and theme extensions;
  - PowerShell or other scripts;
  - binaries;
  - fonts, icons, audio, video and artwork.

No Playnite theme code or asset was copied, imported or executed. Every ColdShelf preset, token value and stylesheet rule was written independently for React 19 and Tailwind CSS v4.

## 2. Native theme contract (v1)

Themes are **data only**. The source of truth is `crates/coldshelf-core/src/themes.rs`, and the TypeScript types are generated into `src/types/generated/ipc-types.ts`.

- **Tokens:** eight hex colors.
  - `accent`
  - `surfaceBase`, `surfacePanel`, `surfacePlate`
  - `textPrimary`, `textMuted`
  - `focusRing`, `consoleFocus`
- **Layout preferences (per selection):**
  - `density`: `compact` | `normal` | `comfortable`
  - `radius`: `sharp` | `normal` | `round`
  - `uiScale`: `small` | `default` | `large` | `extra_large` (whole interface: root font size, so rem-based spacing grows too)
  - `textScale`: `small` | `default` | `large` | `extra_large` (text only, ×0.9 / ×1 / ×1.125 / ×1.25 on the system font stack; spacing, layout and Print Studio SVG output are unchanged; no external fonts)
  - `motion`: `full` | `reduced` | `off`
  - `accent`: an override, either `theme_default` or one of eight curated palettes
- **Settings:** `AppSettings.appearance` holds:
  - a `desktop` selection;
  - a `console` selection;
  - `consoleFollowsDesktop` (default `true`);
  - up to 16 `customThemes`.

  A damaged appearance block falls back to the defaults without resetting other settings. `save_settings` rejects invalid themes and selections that point to missing custom themes.
- **First-party presets:**
  - Obsidian (the default, visually identical to the pre-theme UI)
  - Midnight
  - Emerald
  - Crimson
  - High Contrast (AAA text contrast)

  The palettes live in `src/theme/presets.ts`.
- **Contrast rules (enforced for imports, exports and saves):**
  - Text and muted text need at least 4.5:1 against all three surfaces.
  - Focus ring, console focus and accent need at least 3:1 against `surfaceBase`.
  - Surfaces must stay dark (relative luminance ≤ 0.08).

  Vitest checks every preset and accent combination against the same rules.
- **Application:**
  - `src/theme/applyTheme.ts` sets inline CSS custom properties on `<html>`: the Tailwind `--color-amber-*` accent and `--color-zinc-*` neutral scales, plus `--surface-*`, `--text-*`, `--focus-ring` and `--console-*`.
  - It also sets the `data-theme`, `data-density`, `data-radius`, `data-ui-scale`, `data-text-scale` and `data-motion` attributes, which `src/index.css` maps to `--spacing`, `--radius-*`, the root font size, `--cs-text-scale` and the animation rules.
  - The build-time PostCSS plugin `src/theme/textScalePostcss.ts` (registered in `vite.config.ts`) rewrites absolute `font-size` declarations, including Tailwind `text-*` and arbitrary `text-[11px]` utilities, to `calc(<size> * var(--cs-text-scale, 1))`. Relative sizes (`em`, `%`, keywords) are left alone so scaling never compounds, and the fallback of `1` keeps the default rendering identical. Inline `fontSize` styles are not scaled.
  - `prefers-reduced-motion` is still honoured whatever the motion setting.
- **Scope:** themes style UI only.
  - Archive and export logic, metadata providers, authentication, IPC bridges, and filesystem or process permissions are outside theme reach.
  - Localization, keyboard and gamepad navigation, and both interaction models remain unchanged.
  - Console mode can follow the desktop theme or use its own selection, which can be edited with a controller in Console Settings.

## 3. Theme file format

Settings → General → Appearance can export the active palette as `*.coldshelf-theme.json` and import such files:

```json
{
  "format": "coldshelf-theme",
  "formatVersion": 1,
  "name": "My Theme",
  "author": "Optional",
  "tokens": { "accent": "#f59e0b", "surfaceBase": "#090a0d", "...": "..." },
  "integrity": { "algorithm": "sha256", "digest": "<hex>" }
}
```

The digest is the SHA-256 of the canonical JSON payload (`format`, `formatVersion`, `name`, `author`, `tokens`, in that order). It detects damaged or edited files; it does **not** prove who wrote the file.

## 4. Threat model and safety gates

| Risk | Gate |
| --- | --- |
| Code execution or privilege escalation | Files contain only colors and text. There is no CSS, script, URL, font, image or plugin field, and no IPC or filesystem access. |
| Malformed or oversized input | 64 KiB cap, UTF-8 only, strict schema (`deny_unknown_fields`), deterministic `serde_json` parsing, and name/author length and control-character limits. |
| Tampering or corruption | SHA-256 integrity digest verified before preview. |
| Unreadable or inaccessible UI | WCAG contrast and luminance rules; unknown theme ids fall back to Obsidian. |
| Silent installation | Explicit opt-in: a file picker, a preview with measured contrast ratios and a replace warning, then confirmation before saving. |
| Upgrade compatibility | `formatVersion` must equal `1`; future versions are rejected rather than guessed. |
| Data loss | Themes never touch library data, Fix Match, personal metadata or other settings. A damaged appearance block is isolated. |

### Deferred / not authorized

Phase 2.29 does **not** add:

- signed or publisher-verified packages;
- asset packages (fonts or images);
- a theme marketplace or remote repository;
- automatic updates;
- the import of Playnite themes;
- a Phase 3 external-launcher bridge.

Any of these would need a new threat model, permission review and roadmap approval.

### Planned future theming roadmap (Phase 2.30)

Future phases aim to expand ColdShelf beyond data-only color palettes into a full code-based theming ecosystem, subject to dedicated security reviews and sandboxing:

- **Custom CSS / Style Packages:** CSS-based theme packages enabling authors to customize layout, shadows, animations, and typography rules rather than only color tokens.
- **Asset Packages:** Support for bundling custom fonts, icons, and background images or videos within themes, gated by strict format, size, and path validation.
- **Plugin / Component SDK:** A later-stage SDK allowing authors to build custom UI components inside strict sandbox and Content Security Policy (CSP) boundaries, without exposing filesystem, IPC, or process execution privileges.
