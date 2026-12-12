import { useMemo, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import type { GroupedGameEntry, PersonalPlayStatus } from "../../types/ipc";
import type { LibraryFilters } from "../library/types";

const STATUSES: Array<"all" | PersonalPlayStatus> = [
  "all", "unspecified", "playing", "completed", "planned", "abandoned",
];

function nextValue<T extends string>(current: T, values: T[]): T {
  const index = values.indexOf(current);
  return values[(index + 1) % values.length];
}

export function ConsolePersonalFilters({ groups, filters, setFilters }: {
  groups: GroupedGameEntry[];
  filters: LibraryFilters;
  setFilters: Dispatch<SetStateAction<LibraryFilters>>;
}) {
  const { t, i18n } = useTranslation();
  const choices = useMemo(() => {
    const tags = new Set<string>();
    const collections = new Set<string>();
    for (const group of groups) {
      for (const copy of group.personal ?? []) {
        copy.data?.tags.forEach((value) => tags.add(value));
        copy.data?.collections.forEach((value) => collections.add(value));
      }
    }
    const sorted = (values: Set<string>) => [...values].sort((a, b) => a.localeCompare(b, i18n.language));
    return { tags: sorted(tags), collections: sorted(collections) };
  }, [groups, i18n.language]);
  const status = filters.personalStatus ?? "all";
  const tag = filters.personalTag ?? "";
  const collection = filters.personalCollection ?? "";
  const className = "rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-2 text-xs text-zinc-200 focus-visible:outline focus-visible:outline-2 focus-visible:outline-amber-400";
  return (
    <div className="flex flex-wrap items-center gap-2">
      <button type="button" className={`${className} ${filters.personalFavorite ? "border-amber-400 bg-amber-400/15 text-amber-200" : ""}`} aria-pressed={filters.personalFavorite ?? false}
        onClick={() => setFilters((prev) => ({ ...prev, personalFavorite: !prev.personalFavorite }))}>
        {t("personalGame.favorite")}
      </button>
      <button type="button" className={className}
        onClick={() => setFilters((prev) => ({ ...prev, personalStatus: nextValue(prev.personalStatus ?? "all", STATUSES) }))}>
        {t("personalGame.status")}: {status === "all" ? t("personalGame.allStatuses") : t(`personalGame.statuses.${status}`)}
      </button>
      <button type="button" className={className}
        onClick={() => setFilters((prev) => ({
          ...prev,
          personalTag: nextValue(prev.personalTag ?? "", ["", ...choices.tags]),
        }))}>
        {t("personalGame.filterTags")}: {tag || t("console.filters.all")}
      </button>
      <button type="button" className={className}
        onClick={() => setFilters((prev) => ({
          ...prev,
          personalCollection: nextValue(prev.personalCollection ?? "", ["", ...choices.collections]),
        }))}>
        {t("personalGame.filterCollections")}: {collection || t("console.filters.all")}
      </button>
    </div>
  );
}
