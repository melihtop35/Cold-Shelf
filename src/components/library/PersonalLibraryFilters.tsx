import type { Dispatch, SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import type { PersonalPlayStatus } from "../../types/ipc";
import type { LibraryFilters } from "./types";

const STATUSES: PersonalPlayStatus[] = ["unspecified", "playing", "completed", "planned", "abandoned"];

export function PersonalLibraryFilters({ filters, setFilters }: {
  filters: LibraryFilters;
  setFilters: Dispatch<SetStateAction<LibraryFilters>>;
}) {
  const { t } = useTranslation();
  const inputClass = "rounded-sm border border-white/15 bg-[#090A0D] px-2 py-1.5 text-xs text-zinc-200";
  return (
    <div className="flex flex-wrap items-center gap-2">
      <label className="flex items-center gap-1.5 text-xs text-zinc-200">
        <input type="checkbox" checked={filters.personalFavorite ?? false}
          onChange={(event) => setFilters((prev) => ({ ...prev, personalFavorite: event.target.checked }))} />
        {t("personalGame.favorite")}
      </label>
      <select aria-label={t("personalGame.status")} className={inputClass} value={filters.personalStatus ?? "all"}
        onChange={(event) => {
          const value = event.target.value === "all" ? "all" : STATUSES.find((status) => status === event.target.value);
          if (value) setFilters((prev) => ({ ...prev, personalStatus: value }));
        }}>
        <option value="all">{t("personalGame.allStatuses")}</option>
        {STATUSES.map((status) => <option key={status} value={status}>{t(`personalGame.statuses.${status}`)}</option>)}
      </select>
      <input aria-label={t("personalGame.filterTags")} placeholder={t("personalGame.filterTags")} className={inputClass}
        value={filters.personalTag ?? ""} onChange={(event) => setFilters((prev) => ({ ...prev, personalTag: event.target.value }))} />
      <input aria-label={t("personalGame.filterCollections")} placeholder={t("personalGame.filterCollections")} className={inputClass}
        value={filters.personalCollection ?? ""} onChange={(event) => setFilters((prev) => ({ ...prev, personalCollection: event.target.value }))} />
    </div>
  );
}
