import { FolderKanban, SlidersHorizontal, Star, Tag } from "lucide-react";
import { useMemo, type Dispatch, type ReactNode, type SetStateAction } from "react";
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

export function ConsolePersonalFilters({
  groups,
  filters,
  setFilters,
  bulkAction,
}: {
  groups: GroupedGameEntry[];
  filters: LibraryFilters;
  setFilters: Dispatch<SetStateAction<LibraryFilters>>;
  bulkAction?: ReactNode;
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
  const isFav = filters.personalFavorite ?? false;
  const pillBase =
    "console-chamfer-sm inline-flex h-7 max-w-[260px] shrink-0 items-center gap-1.5 whitespace-nowrap px-2 font-mono text-[10px] font-bold uppercase tracking-wide transition-colors focus-visible:outline focus-visible:outline-2 focus-visible:outline-amber-400 xl:px-2.5 xl:text-[11px] xl:tracking-wider";
  const pillInactive =
    "border border-white/12 bg-[#151822] text-zinc-200 hover:border-amber-400/60 hover:text-white";
  const pillActive = "bg-amber-500 text-zinc-950";

  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        className={`${pillBase} ${isFav ? pillActive : pillInactive}`}
        aria-pressed={isFav}
        onClick={() => setFilters((prev) => ({ ...prev, personalFavorite: !prev.personalFavorite }))}
      >
        <Star className={`h-3 w-3 shrink-0 ${isFav ? "fill-zinc-950" : "text-amber-400"}`} aria-hidden="true" />
        <span className="truncate">{t("personalGame.favorite")}</span>
      </button>
      <button
        type="button"
        className={`${pillBase} ${status !== "all" ? pillActive : pillInactive}`}
        onClick={() => setFilters((prev) => ({ ...prev, personalStatus: nextValue(prev.personalStatus ?? "all", STATUSES) }))}
      >
        <SlidersHorizontal className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span className="truncate">
          {t("personalGame.status")}: {status === "all" ? t("personalGame.allStatuses") : t(`personalGame.statuses.${status}`)}
        </span>
      </button>
      <button
        type="button"
        className={`${pillBase} ${tag ? pillActive : pillInactive}`}
        onClick={() => setFilters((prev) => ({
          ...prev,
          personalTag: nextValue(prev.personalTag ?? "", ["", ...choices.tags]),
        }))}
      >
        <Tag className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{t("personalGame.filterTags")}: {tag || t("console.filters.all")}</span>
      </button>
      <button
        type="button"
        className={`${pillBase} ${collection ? pillActive : pillInactive}`}
        onClick={() => setFilters((prev) => ({
          ...prev,
          personalCollection: nextValue(prev.personalCollection ?? "", ["", ...choices.collections]),
        }))}
      >
        <FolderKanban className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{t("personalGame.filterCollections")}: {collection || t("console.filters.all")}</span>
      </button>
      {bulkAction && <div className="sm:ml-auto">{bulkAction}</div>}
    </div>
  );
}
