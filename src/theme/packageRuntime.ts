import { convertFileSrc } from "@tauri-apps/api/core";
import { isTauriRuntime, type ThemePackageRuntimePayload } from "../types/ipc";

const FONT_STYLE_ID = "coldshelf-custom-theme-fonts";
const CSS_STYLE_ID = "coldshelf-custom-theme-css";

/** Maps a verified absolute theme asset path to a safe WebView asset URL. */
export function resolveThemeAssetUrl(filePath: string): string {
  if (!filePath) return "";
  if (filePath.startsWith("data:") || filePath.startsWith("blob:")) {
    return filePath;
  }
  if (isTauriRuntime()) {
    return convertFileSrc(filePath);
  }
  return filePath;
}

/** Builds the custom-protocol iframe URL for a verified sandboxed HTML SDK component. */
export function buildSdkComponentUrl(themeId: string, componentId: string): string {
  const safeTheme = encodeURIComponent(themeId);
  const safeComp = encodeURIComponent(componentId);
  const isWindows =
    typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);
  const origin = isWindows ? "http://coldshelf-sdk.localhost" : "coldshelf-sdk://localhost";
  return `${origin}/${safeTheme}/component/${safeComp}`;
}

function isCssDefenseClean(css: string): boolean {
  const lower = css.toLowerCase();
  if (
    lower.includes("</style") ||
    lower.includes("@import") ||
    lower.includes("javascript:") ||
    lower.includes("vbscript:") ||
    lower.includes("expression(") ||
    lower.includes("http://") ||
    lower.includes("https://")
  ) {
    return false;
  }
  return true;
}

function rewriteAssetUrls(
  css: string,
  assetFilePaths: Readonly<Record<string, string | undefined>>,
): string {
  return css.replace(/url\(\s*["']?theme-asset:\/\/([^"')]+)["']?\s*\)/g, (_, relPath: string) => {
    const filePath = assetFilePaths[relPath];
    if (!filePath) return "none";
    const safeUrl = resolveThemeAssetUrl(filePath).replace(/"/g, "%22");
    return `url("${safeUrl}")`;
  });
}

function buildFontFaceCss(payload: ThemePackageRuntimePayload): string {
  const rules: string[] = [];
  for (const face of payload.fontFaces) {
    const url = resolveThemeAssetUrl(face.filePath).replace(/"/g, "%22");
    const family = face.family.replace(/[^A-Za-z0-9 _-]/g, "");
    const weight = face.weight.replace(/[^A-Za-z0-9 ]/g, "") || "400";
    const style = face.style === "italic" ? "italic" : "normal";
    if (!family || !url) continue;
    const format = face.mime.includes("woff2")
      ? "woff2"
      : face.mime.includes("woff")
        ? "woff"
        : face.mime.includes("otf")
          ? "opentype"
          : "truetype";
    rules.push(
      `@font-face { font-family: "${family}"; src: url("${url}") format("${format}"); font-weight: ${weight}; font-style: ${style}; font-display: swap; }`,
    );
  }
  return rules.join("\n");
}

function removeStyleById(doc: Document, id: string): void {
  doc.getElementById(id)?.remove();
}

function upsertStyleById(doc: Document, id: string, cssText: string): void {
  if (!cssText.trim()) {
    removeStyleById(doc, id);
    return;
  }
  let el = doc.getElementById(id) as HTMLStyleElement | null;
  if (!el) {
    el = doc.createElement("style");
    el.id = id;
    el.dataset.coldshelfThemeStyle = "true";
    doc.head.appendChild(el);
  }
  el.textContent = cssText;
}

/** Removes any injected `.cstheme` v2 font/CSS tags and deactivates `[data-code-theme]`. */
export function clearThemePackageRuntime(root: HTMLElement): void {
  const doc = root.ownerDocument;
  removeStyleById(doc, FONT_STYLE_ID);
  removeStyleById(doc, CSS_STYLE_ID);
  delete root.dataset.codeTheme;
}

/**
 * Applies a verified `.cstheme` v2 runtime payload with defense-in-depth checks.
 * Clears everything immediately when code themes are disabled or Safe Mode is active.
 */
export function applyThemePackageRuntime(
  root: HTMLElement,
  payload: ThemePackageRuntimePayload | null,
  options: { enabled: boolean; safeMode: boolean; expectedThemeId: string },
): boolean {
  if (
    !options.enabled ||
    options.safeMode ||
    !payload ||
    payload.themeId !== options.expectedThemeId
  ) {
    clearThemePackageRuntime(root);
    return false;
  }
  if (!isCssDefenseClean(payload.sanitizedCss)) {
    clearThemePackageRuntime(root);
    return false;
  }

  const doc = root.ownerDocument;
  const fontsCss = buildFontFaceCss(payload);
  const rewrittenCss = rewriteAssetUrls(payload.sanitizedCss, payload.assetFilePaths);

  upsertStyleById(doc, FONT_STYLE_ID, fontsCss);
  upsertStyleById(doc, CSS_STYLE_ID, rewrittenCss);
  root.dataset.codeTheme = "active";
  return true;
}
