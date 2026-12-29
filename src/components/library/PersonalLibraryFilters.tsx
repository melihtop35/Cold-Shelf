import { Star } from "lucide-react";
import type { Dispatch, ReactNode, SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import type { PersonalPlayStatus } from "../../types/ipc";
import type { LibraryFilters, MissingInfoFilter, RatingFilter } from "./types";

const STATUSES: PersonalPlayStatus[] = ["unspecified", "playing", "completed", "planned", "abandoned"];
const RATING_FILTERS: RatingFilter[] = ["all", "unrated", "5", "4", "3", "2", "1"];
const MISSING_FILTERS: MissingInfoFilter[] = [
  "all",
  "any",
  "cover",
  "description",
  "release_year",
  "developer",
  "genres",
  "rating",
];

export function PersonalLibraryFilters({
  filters,
  setFilters,
  bulkAction,
}: {
  filters: LibraryFilters;
  setFilters: Dispatch<SetStateAction<LibraryFilters>>;
  bulkAction?: ReactNode;
}) {
  const { t } = useTranslation();
  const isFav = filters.personalFavorite ?? false;
  const controlClass =
    "h-8 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2 text-xs text-zinc-200 placeholder:text-zinc-400 transition-colors hover:border-white/30 focus:border-amber-400 focus:outline-none";
  const selectClass = `${controlClass} min-w-[100px] max-w-[136px]`;
  const inputClass = `${controlClass} w-full sm:w-28 xl:w-[116px]`;

  return (
    <div
      data-cs-part="library-personal-filters"
      className="flex flex-wrap items-center gap-1.5"
    >
      <label
        className={`inline-flex h-8 shrink-0 cursor-pointer select-none items-center gap-1.5 rounded-sm border px-2.5 text-xs font-medium transition-colors focus-within:ring-2 focus-within:ring-amber-400/70 ${
          isFav
            ? "border-amber-500/60 bg-amber-500/15 text-amber-200"
            : "border-white/15 bg-[color:var(--surface-base)] text-zinc-200 hover:border-white/30"
        }`}
      >
        <input
          type="checkbox"
          className="sr-only"
          checked={isFav}
          onChange={(event) =>
            setFilters((prev) => ({ ...prev, personalFavorite: event.target.checked }))
          }
        />
        <Star
          className={`h-3.5 w-3.5 shrink-0 ${isFav ? "fill-amber-400 text-amber-400" : "text-zinc-400"}`}
          aria-hidden="true"
        />
        <span>{t("personalGame.favorite")}</span>
      </label>
      <select
        aria-label={t("personalGame.status")}
        className={selectClass}
        value={filters.personalStatus ?? "all"}
        onChange={(event) => {
          const value =
            event.target.value === "all"
              ? "all"
              : STATUSES.find((status) => status === event.target.value);
          if (value) setFilters((prev) => ({ ...prev, personalStatus: value }));
        }}
      >
        <option value="all">{t("personalGame.allStatuses")}</option>
        {STATUSES.map((status) => (
          <option key={status} value={status}>
            {t(`personalGame.statuses.${status}`)}
          </option>
        ))}
      </select>
      <select
        aria-label={t("personalGame.filterRating")}
        className={selectClass}
        value={filters.personalMinRating ?? "all"}
        onChange={(event) => {
          const value = RATING_FILTERS.find((item) => item === event.target.value);
          if (value) setFilters((prev) => ({ ...prev, personalMinRating: value }));
        }}
      >
        {RATING_FILTERS.map((opt) => (
          <option key={opt} value={opt}>
            {t(`personalGame.ratingFilters.${opt}`)}
          </option>
        ))}
      </select>
      <select
        aria-label={t("personalGame.filterMissing")}
        className={selectClass}
        value={filters.missingInfo ?? "all"}
        onChange={(event) => {
          const value = MISSING_FILTERS.find((item) => item === event.target.value);
          if (value) setFilters((prev) => ({ ...prev, missingInfo: value }));
        }}
      >
        {MISSING_FILTERS.map((opt) => (
          <option key={opt} value={opt}>
            {t(`personalGame.missingFilters.${opt}`)}
          </option>
        ))}
      </select>
      <input
        aria-label={t("personalGame.filterPlatform")}
        placeholder={t("personalGame.filterPlatform")}
        className={inputClass}
        value={filters.personalPlatform ?? ""}
        onChange={(event) =>
          setFilters((prev) => ({ ...prev, personalPlatform: event.target.value }))
        }
      />
      <input
        aria-label={t("personalGame.filterEdition")}
        placeholder={t("personalGame.filterEdition")}
        className={inputClass}
        value={filters.personalEdition ?? ""}
        onChange={(event) =>
          setFilters((prev) => ({ ...prev, personalEdition: event.target.value }))
        }
      />
      <input
        aria-label={t("personalGame.filterTags")}
        placeholder={t("personalGame.filterTags")}
        className={inputClass}
        value={filters.personalTag ?? ""}
        onChange={(event) =>
          setFilters((prev) => ({ ...prev, personalTag: event.target.value }))
        }
      />
      <input
        aria-label={t("personalGame.filterCollections")}
        placeholder={t("personalGame.filterCollections")}
        className={inputClass}
        value={filters.personalCollection ?? ""}
        onChange={(event) =>
          setFilters((prev) => ({ ...prev, personalCollection: event.target.value }))
        }
      />
      {bulkAction && <div className="sm:ml-auto">{bulkAction}</div>}
    </div>
  );
}
