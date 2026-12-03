import { normalizeBoxArtDesign } from "../components/print-studio/templates";
import type {
  ArchiveManifestSummary,
  BoxArtDesign,
  SavedPrintDesign,
  UnifiedGameEntry,
  VaultGameSummary,
} from "../types/ipc";

export interface ParsedSavedDesign {
  saved: SavedPrintDesign;
  design: BoxArtDesign;
}

export interface VaultCollageLayout {
  cols: number;
  rows: number;
  firstColSpan: number;
  firstRowSpan: number;
}

export function normalizePath(p?: string | null): string {
  if (!p) return "";
  return p.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function normalizeTitle(t?: string | null): string {
  if (!t) return "";
  return t.trim().toLowerCase();
}

export function parseSavedPrintDesigns(list: unknown): ParsedSavedDesign[] {
  if (!Array.isArray(list)) return [];
  const parsedList: ParsedSavedDesign[] = [];
  for (const raw of list) {
    if (!raw || typeof raw !== "object") continue;
    const item = raw as SavedPrintDesign;
    if (typeof item.designJson !== "string") continue;
    try {
      const normalized = normalizeBoxArtDesign(
        JSON.parse(item.designJson) as Partial<BoxArtDesign>,
      );
      parsedList.push({
        saved: item,
        design: { ...normalized, designId: item.designId },
      });
    } catch {
      // Ignore malformed design JSON entries
    }
  }
  return parsedList;
}

function findGameByStoreAndTitle(
  games: UnifiedGameEntry[],
  store: string,
  title: string,
): UnifiedGameEntry | null {
  const normStore = store.toLowerCase();
  const normTitle = normalizeTitle(title);
  if (!normTitle) return null;
  return (
    games.find(
      (g) => g.store.toLowerCase() === normStore && normalizeTitle(g.title) === normTitle,
    ) ??
    games.find((g) => normalizeTitle(g.title) === normTitle) ??
    null
  );
}

function findDesignByMeta(
  savedDesigns: ParsedSavedDesign[],
  primaryKey: string | null,
  archiveId: string | null | undefined,
  store: string,
  title: string,
): ParsedSavedDesign | null {
  if (primaryKey) {
    const byKey = savedDesigns.find((entry) => entry.saved.gameKey === primaryKey);
    if (byKey) return byKey;
  }
  if (archiveId) {
    const byArchive = savedDesigns.find(
      (entry) => entry.design.archiveId && entry.design.archiveId === archiveId,
    );
    if (byArchive) return byArchive;
  }
  const normStore = store.toLowerCase();
  const normTitle = normalizeTitle(title);
  if (!normTitle) return null;

  const matchesTitle = (entry: ParsedSavedDesign) =>
    normalizeTitle(entry.saved.gameTitle) === normTitle ||
    normalizeTitle(entry.design.title) === normTitle;

  return (
    savedDesigns.find(
      (entry) => entry.design.store.toLowerCase() === normStore && matchesTitle(entry),
    ) ??
    savedDesigns.find(matchesTitle) ??
    null
  );
}

export function matchManifestGame(
  manifest: ArchiveManifestSummary,
  games: UnifiedGameEntry[],
): UnifiedGameEntry | null {
  const byArchiveId = games.find((g) =>
    g.shelfArchives.some((a) => a.archiveId === manifest.archiveId),
  );
  if (byArchiveId) return byArchiveId;

  const normManifestPath = normalizePath(manifest.archivePath);
  if (normManifestPath) {
    const byArchivePath = games.find((g) =>
      g.shelfArchives.some((a) => normalizePath(a.archivePath) === normManifestPath),
    );
    if (byArchivePath) return byArchivePath;
  }

  return findGameByStoreAndTitle(games, manifest.store, manifest.gameTitle);
}

export function matchManifestDesign(
  manifest: ArchiveManifestSummary,
  matchedGame: UnifiedGameEntry | null,
  savedDesigns: ParsedSavedDesign[],
): ParsedSavedDesign | null {
  const primaryKey = matchedGame ? `${matchedGame.store}:${matchedGame.storeAppId}` : null;
  return findDesignByMeta(
    savedDesigns,
    primaryKey,
    manifest.archiveId,
    manifest.store,
    manifest.gameTitle,
  );
}

export function matchVaultGame(
  vaultGame: VaultGameSummary,
  games: UnifiedGameEntry[],
): UnifiedGameEntry | null {
  const exact = games.find(
    (g) => g.store === vaultGame.store && g.storeAppId === vaultGame.storeAppId,
  );
  if (exact) return exact;

  const byArchiveId = games.find((g) =>
    g.shelfArchives.some((a) => a.archiveId === vaultGame.archiveId),
  );
  if (byArchiveId) return byArchiveId;

  return findGameByStoreAndTitle(games, vaultGame.store, vaultGame.title);
}

export function matchVaultDesign(
  vaultGame: VaultGameSummary,
  matchedGame: UnifiedGameEntry | null,
  savedDesigns: ParsedSavedDesign[],
): ParsedSavedDesign | null {
  const vaultKey = `${vaultGame.store}:${vaultGame.storeAppId}`;
  const byVaultKey = savedDesigns.find((entry) => entry.saved.gameKey === vaultKey);
  if (byVaultKey) return byVaultKey;

  const matchedKey = matchedGame ? `${matchedGame.store}:${matchedGame.storeAppId}` : null;
  return findDesignByMeta(
    savedDesigns,
    matchedKey,
    vaultGame.archiveId,
    vaultGame.store,
    vaultGame.title,
  );
}

export function resolveCoverArtPath(
  design: BoxArtDesign | null,
  game: UnifiedGameEntry | null,
  saved?: SavedPrintDesign | null,
): string | null {
  return (
    design?.coverImagePath ??
    game?.metadata?.coverPath ??
    design?.heroImagePath ??
    game?.metadata?.heroPath ??
    game?.metadata?.iconPath ??
    saved?.previewThumbPath ??
    null
  );
}

export function resolveLogoArtPath(
  design: BoxArtDesign | null,
  game: UnifiedGameEntry | null,
): string | null {
  return design?.logoImagePath ?? game?.metadata?.logoPath ?? null;
}

export function computeVaultCollageLayout(count: number): VaultCollageLayout {
  if (count <= 1) {
    return { cols: 1, rows: 1, firstColSpan: 1, firstRowSpan: 1 };
  }
  if (count === 2) {
    return { cols: 2, rows: 1, firstColSpan: 1, firstRowSpan: 1 };
  }
  if (count === 3) {
    return { cols: 2, rows: 2, firstColSpan: 1, firstRowSpan: 2 };
  }
  if (count === 4) {
    return { cols: 2, rows: 2, firstColSpan: 1, firstRowSpan: 1 };
  }
  if (count === 5) {
    return { cols: 3, rows: 2, firstColSpan: 2, firstRowSpan: 1 };
  }
  if (count === 6) {
    return { cols: 3, rows: 2, firstColSpan: 1, firstRowSpan: 1 };
  }
  const cols = Math.ceil(Math.sqrt(count));
  const rows = Math.ceil(count / cols);
  const missing = cols * rows - count;
  return { cols, rows, firstColSpan: 1 + missing, firstRowSpan: 1 };
}
