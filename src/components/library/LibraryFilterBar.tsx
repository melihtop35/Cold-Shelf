import {
  Archive,
  FolderPlus,
  HelpCircle,
  LayoutGrid,
  LayoutPanelTop,
  List,
  RefreshCw,
  Search,
  Sparkles,
  X,
} from "lucide-react";
import { memo, useMemo, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../../hooks/useGamepad";
import type { LibraryViewMode, StoreKind } from "../../types/ipc";
import {
  clearFilterTokens,
  insertFilterToken,
  parseSearchQuery,
  removeFilterToken,
} from "../../utils/searchFilters";
import { GamepadGlyph } from "../console/GamepadGlyph";
import type { LibraryFilters, StatusFilter } from "./types";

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

const LIBRARY_FILTER_CHIPS = [
  { prefix: "#year:", hintKey: "searchFilters.items.year" },
  { prefix: "#tag:", hintKey: "searchFilters.items.tag" },
  { prefix: "#store:", hintKey: "searchFilters.items.store" },
  { prefix: "#dev:", hintKey: "searchFilters.items.dev" },
  { prefix: "#pub:", hintKey: "searchFilters.items.pub" },
  { prefix: "#platform:", hintKey: "searchFilters.items.platform" },
  { prefix: "#edition:", hintKey: "searchFilters.items.edition" },
  { prefix: "#rating:", hintKey: "searchFilters.items.rating" },
  { prefix: "#missing:", hintKey: "searchFilters.items.missing" },
  { prefix: "#id:", hintKey: "searchFilters.items.id" },
] as const;

interface LibraryFilterBarProps {
  statusFilter: StatusFilter;
  onChangeStatusFilter: (status: StatusFilter) => void;
  storeFilter: "all" | StoreKind;
  onChangeStoreFilter: (store: "all" | StoreKind) => void;
  search: string;
  onChangeSearch: (q: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  sortBy: LibraryFilters["sortBy"];
  onToggleSort: () => void;
  viewMode?: LibraryViewMode;
  onChangeViewMode?: (mode: LibraryViewMode) => void;
  onToggleManualForm: () => void;
  onOpenArchiveDrawer: () => void;
  metadataSyncing: boolean;
  onSyncMetadata: () => void;
  loading: boolean;
  onRefresh: () => void;
  secondaryRow?: ReactNode;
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
  viewMode = "grid",
  onChangeViewMode,
  onToggleManualForm,
  onOpenArchiveDrawer,
  metadataSyncing,
  onSyncMetadata,
  loading,
  onRefresh,
  secondaryRow,
}: LibraryFilterBarProps) {
  const { t } = useTranslation();
  const gamepadState = useGamepad();
  const [showFilterHelp, setShowFilterHelp] = useState(false);
  const parsedSearch = useMemo(() => parseSearchQuery(search), [search]);

  function handleInsertChip(prefix: string) {
    onChangeSearch(insertFilterToken(search, prefix));
    requestAnimationFrame(() => {
      const el = searchInputRef.current;
      if (!el) return;
      el.focus();
      const len = el.value.length;
      el.setSelectionRange(len, len);
    });
  }

  return (
    <div data-cs-part="library-filters" className="space-y-2.5 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          <div role="group" aria-label={t("a11y.statusFiltersGroup")} className="flex flex-wrap items-center gap-1.5">
            {STATUS_TABS.map((tab) => {
              const active = statusFilter === tab;
              return (
                <button
                  key={tab}
                  type="button"
                  aria-pressed={active}
                  onClick={() => onChangeStatusFilter(tab)}
                  className={`rounded-sm px-2.5 py-1.5 text-xs font-semibold transition-colors ${
                    active
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                  }`}
                >
                  {t(`views.library.statusTabs.${tab}`)}
                </button>
              );
            })}
          </div>
          <span className="mx-1 hidden h-4 w-px bg-white/10 sm:inline-block" aria-hidden="true" />
          <div role="group" aria-label={t("a11y.storeFiltersGroup")} className="flex flex-wrap items-center gap-1.5">
            {STORE_TABS.map((tab) => {
              const active = storeFilter === tab;
              return (
                <button
                  key={tab}
                  type="button"
                  aria-pressed={active}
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
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative w-full sm:w-auto sm:min-w-56">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              ref={searchInputRef}
              type="text"
              value={search}
              aria-label={t("views.library.searchPlaceholder")}
              onChange={(e) => onChangeSearch(e.target.value)}
              placeholder={t("views.library.searchPlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] py-1.5 pl-8 pr-7 text-xs text-white placeholder:text-zinc-500"
            />
            <button
              type="button"
              aria-label={t("searchFilters.helpToggle")}
              aria-expanded={showFilterHelp}
              title={t("searchFilters.helpToggle")}
              onClick={() => setShowFilterHelp((prev) => !prev)}
              className={`absolute right-1.5 top-1/2 -translate-y-1/2 rounded p-0.5 transition-colors ${
                showFilterHelp || parsedSearch.filters.length > 0
                  ? "text-amber-300 hover:text-amber-200"
                  : "text-zinc-500 hover:text-zinc-200"
              }`}
            >
              <HelpCircle className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
          <button
            type="button"
            onClick={onToggleSort}
            className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2.5 py-1.5 font-mono text-[11px] text-zinc-300 hover:text-white"
          >
            {sortBy === "title" ? t("views.library.sortByTitle")
              : sortBy === "size" ? t("views.library.sortBySize")
              : sortBy === "rating" ? t("personalGame.sortByRating")
              : t(`localActivity.sort.${sortBy}`)}
          </button>
          {onChangeViewMode && (
            <div
              role="group"
              aria-label={t("views.library.viewModes.label")}
              className="inline-flex items-center rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5"
            >
              {gamepadState.hasGamepad && (
                <GamepadGlyph
                  button="view"
                  detectedFamily={gamepadState.controllerFamily}
                  className="mx-1"
                />
              )}
              {(
                [
                  { id: "grid" as const, Icon: LayoutGrid, labelKey: "views.library.viewModes.grid" },
                  { id: "card" as const, Icon: LayoutPanelTop, labelKey: "views.library.viewModes.card" },
                  { id: "list" as const, Icon: List, labelKey: "views.library.viewModes.list" },
                ] as const
              ).map(({ id, Icon, labelKey }) => {
                const active = viewMode === id;
                return (
                  <button
                    key={id}
                    type="button"
                    data-view-mode={id}
                    aria-pressed={active}
                    title={t(labelKey)}
                    aria-label={t(labelKey)}
                    onClick={() => onChangeViewMode(id)}
                    className={`inline-flex items-center gap-1 rounded-[3px] px-2 py-1 text-[11px] font-semibold transition-colors ${
                      active
                        ? "bg-amber-500 text-zinc-950"
                        : "text-zinc-400 hover:bg-[color:var(--surface-plate)] hover:text-white"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                    <span className="hidden xl:inline">{t(labelKey)}</span>
                  </button>
                );
              })}
            </div>
          )}
          <button
            type="button"
            onClick={onToggleManualForm}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs text-zinc-200 hover:border-amber-500/40"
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
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs text-zinc-200 hover:border-emerald-500/40 disabled:opacity-50"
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
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs text-zinc-200 hover:text-white disabled:cursor-wait disabled:opacity-60"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              aria-hidden="true"
            />
            {t("common.refresh")}
          </button>
        </div>
      </div>

      {parsedSearch.filters.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 border-t border-white/[0.06] pt-2">
          <span className="font-mono text-[10px] uppercase tracking-wider text-zinc-500">
            {t("searchFilters.label")}
          </span>
          {parsedSearch.filters.map((token, idx) => (
            <button
              key={`${token.rawToken}-${idx}`}
              type="button"
              aria-label={t("searchFilters.removeFilter", { token: token.rawToken })}
              onClick={() => onChangeSearch(removeFilterToken(search, token))}
              className="inline-flex items-center gap-1 rounded-sm border border-amber-500/45 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-200 hover:border-amber-400 hover:bg-amber-500/25"
            >
              <span>{token.rawToken}</span>
              <X className="h-2.5 w-2.5" aria-hidden="true" />
            </button>
          ))}
          {parsedSearch.filters.length > 1 && (
            <button
              type="button"
              onClick={() => onChangeSearch(clearFilterTokens(search))}
              className="font-mono text-[10px] text-zinc-400 underline-offset-2 hover:text-white hover:underline"
            >
              {t("searchFilters.clearAll")}
            </button>
          )}
        </div>
      )}

      {showFilterHelp && (
        <div
          data-testid="library-filter-help"
          className="space-y-2 rounded-sm border border-amber-500/25 bg-[color:var(--surface-base)] p-2.5 text-[11px] text-zinc-300"
        >
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-zinc-500">
              {t("searchFilters.label")}
            </span>
            {LIBRARY_FILTER_CHIPS.map((chip) => (
              <button
                key={chip.prefix}
                type="button"
                title={t(chip.hintKey)}
                onClick={() => handleInsertChip(chip.prefix)}
                className="rounded-sm border border-white/10 bg-[#141720] px-1.5 py-0.5 font-mono text-[10px] text-amber-300/90 transition-colors hover:border-amber-400/60 hover:bg-amber-500/15 hover:text-amber-200"
              >
                {chip.prefix}
              </button>
            ))}
          </div>
          <div className="grid grid-cols-1 gap-1 sm:grid-cols-2 lg:grid-cols-3">
            {LIBRARY_FILTER_CHIPS.map((chip) => (
              <div key={chip.prefix} className="flex items-baseline gap-1.5">
                <code className="shrink-0 rounded bg-amber-500/10 px-1 py-0.5 font-mono text-[10px] text-amber-300">
                  {chip.prefix}
                </code>
                <span className="text-[10px] text-zinc-400">{t(chip.hintKey)}</span>
              </div>
            ))}
          </div>
          <p className="border-t border-white/[0.06] pt-1.5 font-mono text-[10px] text-zinc-400">
            <span className="text-zinc-500">{t("searchFilters.exampleLabel")} </span>
            <span className="text-amber-200">{t("searchFilters.exampleLibrary")}</span>
          </p>
        </div>
      )}

      {secondaryRow && (
        <div className="border-t border-white/[0.06] pt-2.5">{secondaryRow}</div>
      )}
    </div>
  );
});
