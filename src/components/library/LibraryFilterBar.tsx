import { Archive, FolderPlus, RefreshCw, Search, Sparkles } from "lucide-react";
import { memo, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { StoreKind } from "../../types/ipc";
import type { StatusFilter } from "./types";

const STORE_TABS: Array<"all" | StoreKind> = [
  "all",
  "steam",
  "gog",
  "epic",
  "amazon",
  "ea",
  "ubisoft",
  "xbox",
  "playstation",
  "manual",
];

const STATUS_TABS: StatusFilter[] = ["all", "installed", "shelf", "cloud"];

interface LibraryFilterBarProps {
  statusFilter: StatusFilter;
  onChangeStatusFilter: (status: StatusFilter) => void;
  storeFilter: "all" | StoreKind;
  onChangeStoreFilter: (store: "all" | StoreKind) => void;
  search: string;
  onChangeSearch: (q: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  sortBy: "title" | "size";
  onToggleSort: () => void;
  onToggleManualForm: () => void;
  onOpenArchiveDrawer: () => void;
  metadataSyncing: boolean;
  onSyncMetadata: () => void;
  loading: boolean;
  onRefresh: () => void;
}

export const LibraryFilterBar = memo(function LibraryFilterBar({
  statusFilter,
  onChangeStatusFilter,
  storeFilter,
  onChangeStoreFilter,
  search,
  onChangeSearch,
  searchInputRef,
  sortBy,
  onToggleSort,
  onToggleManualForm,
  onOpenArchiveDrawer,
  metadataSyncing,
  onSyncMetadata,
  loading,
  onRefresh,
}: LibraryFilterBarProps) {
  const { t } = useTranslation();

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[#111318] p-3">
      <div className="flex flex-wrap items-center gap-1.5">
        {STATUS_TABS.map((tab) => {
          const active = statusFilter === tab;
          return (
            <button
              key={tab}
              type="button"
              onClick={() => onChangeStatusFilter(tab)}
              className={`rounded-sm px-2.5 py-1.5 text-xs font-semibold transition-colors ${
                active
                  ? "bg-amber-500 text-zinc-950"
                  : "border border-white/10 bg-[#181B22] text-zinc-300 hover:text-white"
              }`}
            >
              {t(`views.library.statusTabs.${tab}`)}
            </button>
          );
        })}
        <span className="mx-1 hidden h-4 w-px bg-white/10 sm:inline-block" />
        {STORE_TABS.map((tab) => {
          const active = storeFilter === tab;
          return (
            <button
              key={tab}
              type="button"
              onClick={() => onChangeStoreFilter(tab)}
              className={`rounded-sm px-2 py-1 font-mono text-[11px] font-medium transition-colors ${
                active
                  ? "border border-amber-500/60 bg-amber-500/15 text-amber-300"
                  : "border border-white/[0.06] bg-[#0D0F14] text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {t(`stores.${tab}`)}
            </button>
          );
        })}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative min-w-52">
          <Search
            className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            ref={searchInputRef}
            type="text"
            value={search}
            onChange={(e) => onChangeSearch(e.target.value)}
            placeholder={t("views.library.searchPlaceholder")}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] py-1.5 pl-8 pr-3 text-xs text-white placeholder:text-zinc-500"
          />
        </div>
        <button
          type="button"
          onClick={onToggleSort}
          className="rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 font-mono text-[11px] text-zinc-300 hover:text-white"
        >
          {sortBy === "title"
            ? t("views.library.sortByTitle")
            : t("views.library.sortBySize")}
        </button>
        <button
          type="button"
          onClick={onToggleManualForm}
          className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 text-xs text-zinc-200 hover:border-amber-500/40"
        >
          <FolderPlus className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
          {t("views.library.addManualButton")}
        </button>
        <button
          type="button"
          onClick={onOpenArchiveDrawer}
          className="inline-flex items-center gap-1 rounded-sm border border-amber-500/35 bg-amber-500/10 px-2.5 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
        >
          <Archive className="h-3.5 w-3.5" aria-hidden="true" />
          {t("views.library.openArchiveWizard")}
        </button>
        <button
          type="button"
          disabled={metadataSyncing}
          onClick={onSyncMetadata}
          className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 text-xs text-zinc-200 hover:border-emerald-500/40 disabled:opacity-50"
        >
          <Sparkles className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
          {t("views.library.syncMetadataButton")}
        </button>
        <button
          type="button"
          disabled={loading}
          aria-busy={loading}
          title={loading ? t("views.library.loadingLibrary") : t("common.refresh")}
          onClick={onRefresh}
          className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 text-xs text-zinc-200 hover:text-white disabled:cursor-wait disabled:opacity-60"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
            aria-hidden="true"
          />
          {t("common.refresh")}
        </button>
      </div>
    </div>
  );
});
