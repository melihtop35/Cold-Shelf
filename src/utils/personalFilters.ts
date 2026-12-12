import { mergeGroupMetadata, type GroupedGameEntry, type PersonalGameData, type UnifiedGameEntry } from "../types/ipc";
import type { LibraryFilters, MissingInfoFilter } from "../components/library/types";

const EMPTY: PersonalGameData = {
  favorite: false,
  playStatus: "unspecified",
  tags: [],
  collections: [],
  notes: "",
};

export function unambiguousPersonalData(group: GroupedGameEntry): PersonalGameData | undefined {
  const values = (group.personal ?? []).flatMap((copy) => (copy.data ? [copy.data] : []));
  return values.length && values.every((value) => JSON.stringify(value) === JSON.stringify(values[0]))
    ? values[0]
    : undefined;
}

export function hasPersonalDataConflict(group: GroupedGameEntry): boolean {
  const values = (group.personal ?? []).flatMap((copy) => (copy.data ? [copy.data] : []));
  return values.some((value) => JSON.stringify(value) !== JSON.stringify(values[0]));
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

export function defaultCopyPlatformLabel(game: UnifiedGameEntry): string {
  if (game.emulatorGame?.platformLabel?.trim()) {
    return game.emulatorGame.platformLabel.trim();
  }
  if (game.store === "playstation") return "PlayStation";
  return game.platform === "linux" ? "Linux" : "Windows";
}

export function personalGamePlatform(group: GroupedGameEntry, game: UnifiedGameEntry): string {
  return unambiguousPersonalData(group)?.platformLabel?.trim() || defaultCopyPlatformLabel(game);
}

export function personalGameEdition(group: GroupedGameEntry): string | null {
  return unambiguousPersonalData(group)?.edition?.trim() || null;
}

export function personalGameRating(group: GroupedGameEntry): number | null {
  const rating = unambiguousPersonalData(group)?.rating;
  return typeof rating === "number" && rating >= 1 && rating <= 5 ? rating : null;
}

export type MissingFieldKey = Exclude<MissingInfoFilter, "all" | "any">;

export function missingMetadataFields(
  group: GroupedGameEntry,
  copy: UnifiedGameEntry = group.primary,
): MissingFieldKey[] {
  const meta = mergeGroupMetadata(copy, group.copies);
  const personal = unambiguousPersonalData(group);
  const missing: MissingFieldKey[] = [];

  if (!(personal?.coverOverride || meta?.coverPath)) {
    missing.push("cover");
  }
  if (!(personal?.descriptionOverride?.trim() || meta?.description?.trim())) {
    missing.push("description");
  }
  if (!meta?.releaseYear?.trim()) {
    missing.push("release_year");
  }
  if (!meta?.developer?.trim()) {
    missing.push("developer");
  }
  if (!meta?.genres || meta.genres.length === 0) {
    missing.push("genres");
  }
  if (personal?.rating == null) {
    missing.push("rating");
  }
  return missing;
}

export function matchesMissingInfoFilter(
  group: GroupedGameEntry,
  filter: MissingInfoFilter,
): boolean {
  if (filter === "all") return true;
  const missing = missingMetadataFields(group, group.primary);
  if (filter === "any") return missing.length > 0;
  return missing.includes(filter);
}

export function matchesPersonalFilters(group: GroupedGameEntry, filters: LibraryFilters): boolean {
  const {
    personalFavorite,
    personalStatus = "all",
    personalTag = "",
    personalCollection = "",
    personalPlatform = "",
    personalEdition = "",
    personalMinRating = "all",
    missingInfo = "all",
  } = filters;
  if (
    !personalFavorite &&
    personalStatus === "all" &&
    !personalTag.trim() &&
    !personalCollection.trim() &&
    !personalPlatform.trim() &&
    !personalEdition.trim() &&
    personalMinRating === "all" &&
    missingInfo === "all"
  ) {
    return true;
  }

  if (!matchesMissingInfoFilter(group, missingInfo)) {
    return false;
  }

  const dataMap = new Map((group.personal ?? []).map((c) => [c.gameKey, c.data]));
  const sharedData = unambiguousPersonalData(group);
  const tag = personalTag.trim().toLocaleLowerCase();
  const collection = personalCollection.trim().toLocaleLowerCase();
  const platformQuery = personalPlatform.trim().toLocaleLowerCase();
  const editionQuery = personalEdition.trim().toLocaleLowerCase();

  const matchesRating = (item: PersonalGameData) => {
    if (personalMinRating === "all") return true;
    if (personalMinRating === "unrated") return item.rating == null;
    const min = Number.parseInt(personalMinRating, 10);
    return item.rating != null && item.rating >= min;
  };

  return group.copies.some((copy) => {
    const item = sharedData ?? dataMap.get(`${copy.store}:${copy.storeAppId}`) ?? EMPTY;
    const platform = item.platformLabel?.trim() || defaultCopyPlatformLabel(copy);
    return (
      (!platformQuery || platform.toLocaleLowerCase().includes(platformQuery)) &&
      (!personalFavorite || item.favorite) &&
      (personalStatus === "all" || item.playStatus === personalStatus) &&
      (!tag || item.tags.some((value) => value.toLocaleLowerCase().includes(tag))) &&
      (!collection || item.collections.some((value) => value.toLocaleLowerCase().includes(collection))) &&
      (!editionQuery || (item.edition ?? "").toLocaleLowerCase().includes(editionQuery)) &&
      matchesRating(item)
    );
  });
}
