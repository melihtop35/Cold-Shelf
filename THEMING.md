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

### Phase 2.30 — Code-Based User Theming (`.cstheme` v2) & Component SDK (v1)

Phase 2.30 extends the v1 data-only theme contract with opt-in, sanitized code-based theme packages (`*.cstheme`) and a restricted Component SDK (v1). All existing v1 `*.coldshelf-theme.json` files remain supported unchanged.

#### Opt-in controls & Safe Mode
- **Disabled by default:** `appearance.codeThemesEnabled` defaults to `false`. Custom CSS, bundled backgrounds/fonts, and SDK components never run until the user explicitly enables code-based themes in **Settings → General → Appearance**.
- **Theme Safe Mode:** `appearance.themeSafeMode` provides an instant kill-switch (accessible on Desktop and in Console Mode) that unloads all custom CSS, bundled media backgrounds, and SDK widgets while keeping color tokens active.
- **Protected surfaces:** Safety dialogs (`[role="alertdialog"]`, quit guards) and the Theme Package / Safe Mode panel (`[data-coldshelf-protected="true"]`) are protected from custom CSS selectors, and numeric `z-index` values are clamped to `-10..=25`.

#### `.cstheme` v2 package format & limits
- Container: `CSTH\x02` magic bytes + Zstd-compressed deterministic GNU tar stream containing `theme.json` (`format: "coldshelf-theme"`, `formatVersion: 2`), optional `style.css`, declared assets under `assets/{fonts,images,icons,media}/`, and optional components under `components/`.
- Bounded extraction & parsing: compressed ≤ **24 MiB**, decompressed ≤ **32 MiB** (anti-compression-bomb guard), ≤ **64** entries, regular files only (no symlinks/devices), and strict 1-to-1 match between tar entries and manifest declarations (undeclared extra files are rejected).
- Asset validation:
  - Fonts (`.woff2`, `.woff`, `.ttf`, `.otf`): ≤ **4 MiB** each, ≤ **8** `@font-face` rules, magic-byte verified.
  - Images (`.png`, `.jpg`/`.jpeg`, `.webp`): ≤ **6 MiB** each, ≤ **4096×4096** pixels.
  - Icons (`.png`, `.webp` ≤ **512 KiB** / ≤ **512×512**; static `.svg` ≤ **128 KiB**): SVGs reject `<script>`, event handlers (`on*=`), `<!DOCTYPE`/`<!ENTITY`, `<foreignObject>`, `<animate>`/`<set>`, `javascript:`/`vbscript:`, and external URLs while permitting standard W3C SVG/XLink namespace URIs.
  - Videos (`.webm`, `.mp4`): ≤ **16 MiB** each, ≤ **2** videos per package, played only when `motion === "full"` and OS `prefers-reduced-motion` is not active; paused automatically when hidden.

#### CSS sanitization & scoping
- `style.css` ≤ **128 KiB**, ≤ **500** rules, nesting depth ≤ **4**.
- Hard-rejected: `@import`, `@namespace`, `@layer`, `@font-face` (must use `style.fontFaces`), `@page`, `@property`, `@charset`, `</style`, `expression()`, `javascript:`/`vbscript:`, `-moz-binding`, `content: url(...)`, unknown `@media` queries, and all remote/non-`theme-asset://` URLs.
- All selectors are scoped to `:root[data-theme="<theme_id>"][data-code-theme="active"]`, `@keyframes` identifiers are prefixed per theme, `!important` is stripped from layout-breaking properties on global selectors, and `:root[data-motion="off"]` disables theme animations.

#### Integrity, Ed25519 signing & trust states
- Every package carries a SHA-256 `manifestDigest` covering the canonical manifest JSON and all sorted file hashes. Installed files on disk are re-verified on every runtime load.
- Optional **Ed25519** signatures (domain-separated `coldshelf-theme-v2\n<manifestDigest>`, powered by `ring`) classify packages as:
  - `signed_trusted`: valid signature from a user-pinned key in `appearance.trustedThemeKeys`.
  - `signed_untrusted_key`: valid signature from an unrecognized key (user may optionally pin the key fingerprint during preview).
  - `unsigned_integrity_only`: no signature; SHA-256 integrity only.
- Invalid or mismatched signatures are always rejected. The install preview dialog displays trust state, requested permissions, component slots/scopes, CSS warnings, and WCAG contrast ratios before anything is written to disk.

#### Component SDK (v1)
- Fixed slots only: `library_header`, `library_footer`, `shelf_header`, `console_banner` (height clamped to **32–180 px**, wrapped in React `ErrorBoundary`).
- Two isolated modes:
  - **`declarative` (`.json`, ≤ 32 KiB):** Pure React AST renderer (`stack`, `row`, `text`, `badge`, `stat`, `progress`, `divider`, `spacer`, `image`), max 64 nodes / depth 6, zero scripts. `{{token}}` placeholders are gated strictly by declared `dataScopes` (`theme_tokens`, `library_summary`, `focused_game`).
  - **`sandbox_iframe` (`.html`, ≤ 64 KiB):** Served via the dedicated `coldshelf-sdk://` custom URI scheme with strict HTTP CSP (`default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'`), `sandbox="allow-scripts"` (no `allow-same-origin`), and `referrerPolicy="no-referrer"`. Because an opaque `null` origin rejects `'self'` script loads, the frozen read-only `window.ColdShelfSDK` (`onContext`, `getContext`, `reportHeight`) bridge is inlined synchronously before the author HTML with zero filesystem, IPC, credential, or network access.
#### Semantic layout hooks (`data-cs-part`)
To let code-based themes reorganize layout without relying on brittle Tailwind class names, ColdShelf exposes stable `data-cs-part` attributes (also listed under `semanticParts` in `coldshelf theme sdk-schema`) with zero visual impact on the default Obsidian theme:

| Group | `data-cs-part` values | Extra attributes |
| --- | --- | --- |
| App shell | `shell`, `main`, `section-banner`, `hud-footer`, `sdk-slot` | `data-cs-slot="<slot>"` on `sdk-slot` |
| Navigation bar | `topbar`, `topbar-brand`, `topbar-nav`, `topbar-tab`, `topbar-status` | `data-section="library\|shelf\|media\|print\|settings"` on `topbar-tab` |
| Library layout | `library-root`, `library-hero`, `library-stats`, `library-stat-card`, `library-filters`, `library-personal-filters`, `library-bulk-btn`, `library-cloud-banner`, `library-grid`, `game-card` | `data-library-view-mode` on `library-grid`, `data-focused` on `game-card` |
| Console Mode | `console-shell`, `console-deck`, `console-main` | `data-console-tab` on tabs |

Because `position: fixed` sidebars and `z-index` values are clamped to `-10..=25`, drawers, modals, and quit guards (`z-40`/`z-50`) stay accessible above custom layouts. Theme authors should wrap full sidebar/grid reorganizations in `@media (min-width: 1024px)` so narrow viewports remain usable.

#### Showcase package
- A signed radical-transformation example is included at `examples/themes/stardeck-2401.cstheme` (source in `examples/themes/stardeck-2401/`). Using `data-cs-part` hooks, dual bundled TrueType fonts (`Orbital Display` / `Orbital Mono`), a procedural 1280×720 orbital starfield PNG backdrop, and 2 static SVGs, it transforms ColdShelf into an LCARS/orbital command deck with a fixed 238 px left vertical command rail, curved-elbow section banner, 2-column asymmetric Hero + vertical Stats tower, pill filter deck, sculpted data cartridges (`26px 6px 26px 6px`), declarative `archive-ribbon.json`, interactive HTML+CSS+JS `orbital-bridge.html` (`RADAR | SPECTRUM | ORBIT` `<canvas>`, circular SVG vault gauge, `OPAQUE ORIGIN · SDK FROZEN` pill, `reportHeight()` toggle), and `stardeck-console.html` (rotating SVG radar HUD).

#### SDK CLI commands
- `coldshelf theme init <dir> [--name <name>] [--author <author>] [--with-component]`
- `coldshelf theme keygen --out <key-file> [--json]`
- `coldshelf theme pack <source-dir> --output <file.cstheme> [--sign-key <key-file>] [--json]`
- `coldshelf theme verify <file.cstheme> [--json]`
- `coldshelf theme sdk-schema`

#### Threat model summary (Phase 2.30)

| Risk | Mitigation |
| --- | --- |
| Arbitrary JS / IPC / filesystem access | `coldshelf-sdk://` iframe uses `sandbox="allow-scripts"` without `allow-same-origin`, strict CSP, and no Tauri capability grant (`capabilities/default.json` remains `main`-only). Static pattern validation rejects `__TAURI__`, network URLs, `<iframe`, `document.cookie`, etc. |
| CSS overlay / hiding safety dialogs | Selectors targeting `[role="alertdialog"]`, `data-coldshelf-protected`, `iframe`, `script`, etc. are rejected; `z-index` is clamped to `<= 25`; global `!important` layout overrides are stripped; Safe Mode kills all v2 CSS immediately. |
| Compression bombs / path traversal | Bounded Zstd decompression (32 MiB cap), regular-file-only tar check, POSIX relative path validation, and exact manifest-to-entry matching. |
| Tampered installed package | SHA-256 + Ed25519 signature re-verified on every runtime and protocol component load. |
| External tracking / network exfil | Remote URLs rejected in CSS, SVGs, and sandboxed HTML; `connect-src 'none'` inside SDK iframes. |
| Data-only legacy compatibility | v1 JSON themes keep working unchanged; v2 stays off unless explicitly enabled. |

A theme marketplace, remote auto-updates, Playnite theme import, and Phase 3 external-launcher bridges remain unauthorized.
