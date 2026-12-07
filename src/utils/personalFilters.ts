import type { GroupedGameEntry, PersonalGameData, UnifiedGameEntry } from "../types/ipc";
import type { LibraryFilters } from "../components/library/types";

const EMPTY: PersonalGameData = {
  favorite: false,
  playStatus: "unspecified",
  tags: [],
  collections: [],
  notes: "",
};

function unambiguousPersonalData(group: GroupedGameEntry): PersonalGameData | undefined {
  const values = (group.personal ?? []).flatMap((copy) => copy.data ? [copy.data] : []);
  return values.length && values.every((value) => JSON.stringify(value) === JSON.stringify(values[0]))
    ? values[0]
    : undefined;
}

export function personalGameTitle(group: GroupedGameEntry, game: UnifiedGameEntry): string {
  return unambiguousPersonalData(group)?.titleOverride?.trim() || game.title;
}

export function personalGameDescription(group: GroupedGameEntry, fallback?: string | null): string | null {
  return unambiguousPersonalData(group)?.descriptionOverride?.trim() || fallback || null;
}

export function personalGameCover(group: GroupedGameEntry, fallback?: string | null): string | null {
  return unambiguousPersonalData(group)?.coverOverride || fallback || null;
}

export function personalGameHero(group: GroupedGameEntry, fallback?: string | null): string | null {
  return unambiguousPersonalData(group)?.heroOverride || fallback || null;
}

export function matchesPersonalFilters(group: GroupedGameEntry, filters: LibraryFilters): boolean {
  const { personalFavorite, personalStatus = "all", personalTag = "", personalCollection = "" } = filters;
  if (!personalFavorite && personalStatus === "all" && !personalTag.trim() && !personalCollection.trim()) return true;
  const data = (group.personal ?? []).flatMap((copy) => copy.data ? [copy.data] : []);
  const tag = personalTag.trim().toLocaleLowerCase();
  const collection = personalCollection.trim().toLocaleLowerCase();
  return (data.length ? data : [EMPTY]).some((item) =>
    (!personalFavorite || item.favorite) &&
    (personalStatus === "all" || item.playStatus === personalStatus) &&
    (!tag || item.tags.some((value) => value.toLocaleLowerCase().includes(tag))) &&
    (!collection || item.collections.some((value) => value.toLocaleLowerCase().includes(collection))),
  );
}
