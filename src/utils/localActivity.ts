import type { GroupedGameEntry, LocalActivitySnapshot, UnifiedGameEntry } from "../types/ipc";
import { personalGameRating, personalGameTitle } from "./personalFilters";
import type { DisplayGroupItem, LibraryFilters } from "../components/library/types";

export type LibrarySort = LibraryFilters["sortBy"];
export const LIBRARY_SORTS: LibrarySort[] = ["title", "size", "lastPlayed", "playtime", "rating"];

export function nextLibrarySort(sort: LibrarySort): LibrarySort {
  return LIBRARY_SORTS[(LIBRARY_SORTS.indexOf(sort) + 1) % LIBRARY_SORTS.length];
}

export function groupLocalActivity(
  group: GroupedGameEntry,
  copy: UnifiedGameEntry,
  store: LibraryFilters["store"],
  snapshot: LocalActivitySnapshot | null,
) {
  const copies = store === "all" ? group.copies : [copy];
  const keys = new Set(copies.map((item) => `${item.store}:${item.storeAppId}`));
  const entries = [...keys].map((key) => snapshot?.games[key]).filter((item) => item != null);
  if (!entries.length) return null;
  return {
    elapsedMillis: entries.reduce((sum, item) => sum + item.elapsedMillis, 0),
    lastPlayed: Math.max(...entries.map((item) => item.lastPlayed)),
  };
}

export function compareLibraryItems(
  a: DisplayGroupItem,
  b: DisplayGroupItem,
  sort: LibrarySort,
  store: LibraryFilters["store"],
  snapshot: LocalActivitySnapshot | null,
  language: string,
) {
  const title = () =>
    personalGameTitle(a.group, a.displayCopy).localeCompare(
      personalGameTitle(b.group, b.displayCopy),
      language,
    );
  if (sort === "title") return title();
  if (sort === "size") return b.displayCopy.sizeBytes - a.displayCopy.sizeBytes || title();
  if (sort === "rating") {
    const rA = personalGameRating(a.group);
    const rB = personalGameRating(b.group);
    if (rA == null || rB == null) return rA != null ? -1 : rB != null ? 1 : title();
    return rB - rA || title();
  }
  const first = groupLocalActivity(a.group, a.displayCopy, store, snapshot);
  const second = groupLocalActivity(b.group, b.displayCopy, store, snapshot);
  if (!first || !second) return first ? -1 : second ? 1 : title();
  return (
    (sort === "playtime" ? second.elapsedMillis - first.elapsedMillis : second.lastPlayed - first.lastPlayed) ||
    title()
  );
}
