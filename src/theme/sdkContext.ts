import type { ThemeSdkDataScope } from "../types/ipc";

/** Strictly redacted, read-only context shared with SDK components (zero paths or credentials). */
export interface ThemeSdkContext {
  theme: {
    id: string;
    name: string;
    mode: "desktop" | "console";
    accent: string;
  };
  library: {
    totalGames: number;
    installedCount: number;
    archivedCount: number;
    cloudCount: number;
    filteredCount: number;
  };
  focused: {
    title: string;
    store: string;
    releaseYear: string;
    genres: string;
    status: string;
  } | null;
}

export const DEFAULT_SDK_CONTEXT: ThemeSdkContext = {
  theme: {
    id: "obsidian",
    name: "Obsidian",
    mode: "desktop",
    accent: "#f59e0b",
  },
  library: {
    totalGames: 0,
    installedCount: 0,
    archivedCount: 0,
    cloudCount: 0,
    filteredCount: 0,
  },
  focused: null,
};

/** Returns a copy of `context` containing only the fields covered by `allowedScopes`. */
export function filterContextByScopes(
  context: ThemeSdkContext,
  allowedScopes: readonly ThemeSdkDataScope[],
): Partial<ThemeSdkContext> {
  const scopes = new Set(allowedScopes);
  const out: Partial<ThemeSdkContext> = {};
  if (scopes.has("theme_tokens")) out.theme = context.theme;
  if (scopes.has("library_summary")) out.library = context.library;
  if (scopes.has("focused_game")) out.focused = context.focused;
  return out;
}

function readTokenValue(
  token: string,
  context: ThemeSdkContext,
  scopes: ReadonlySet<ThemeSdkDataScope>,
): string {
  switch (token) {
    case "theme.id":
      return scopes.has("theme_tokens") ? context.theme.id : "";
    case "theme.name":
      return scopes.has("theme_tokens") ? context.theme.name : "";
    case "theme.mode":
      return scopes.has("theme_tokens") ? context.theme.mode : "";
    case "theme.accent":
      return scopes.has("theme_tokens") ? context.theme.accent : "";
    case "library.totalGames":
      return scopes.has("library_summary") ? String(context.library.totalGames) : "";
    case "library.installedCount":
      return scopes.has("library_summary") ? String(context.library.installedCount) : "";
    case "library.archivedCount":
      return scopes.has("library_summary") ? String(context.library.archivedCount) : "";
    case "library.cloudCount":
      return scopes.has("library_summary") ? String(context.library.cloudCount) : "";
    case "library.filteredCount":
      return scopes.has("library_summary") ? String(context.library.filteredCount) : "";
    case "focused.title":
      return scopes.has("focused_game") ? (context.focused?.title ?? "") : "";
    case "focused.store":
      return scopes.has("focused_game") ? (context.focused?.store ?? "") : "";
    case "focused.releaseYear":
      return scopes.has("focused_game") ? (context.focused?.releaseYear ?? "") : "";
    case "focused.genres":
      return scopes.has("focused_game") ? (context.focused?.genres ?? "") : "";
    case "focused.status":
      return scopes.has("focused_game") ? (context.focused?.status ?? "") : "";
    default:
      return "";
  }
}

/** Replaces allowlisted `{{token}}` placeholders strictly respecting declared `allowedScopes`. */
export function interpolateSdkTemplate(
  template: string,
  context: ThemeSdkContext,
  allowedScopes: readonly ThemeSdkDataScope[],
): string {
  const scopes = new Set(allowedScopes);
  return template.replace(/\{\{\s*([^}\s]+)\s*\}\}/g, (_, token: string) =>
    readTokenValue(token, context, scopes),
  );
}
