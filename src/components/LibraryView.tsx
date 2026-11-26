import { Archive, Cloud, Disc3, FolderPlus, HardDrive, LayoutGrid, Library, RefreshCw, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addManualGame,
  formatBytes,
  type CatalogStats,
  type GameEntry,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import { ShelfView } from "./ShelfView";
import { StatsHeroStrip } from "./StatsHeroStrip";

type StatusFilter = "all" | "installed" | "shelf" | "cloud";

interface LibraryViewProps {
  games: UnifiedGameEntry[];
  stats: CatalogStats;
  loading: boolean;
  soundEnabled: boolean;
  onRefresh: () => void;
  onArchiveGame: (game: GameEntry) => void;
  onFocusGame: (title: string, store: StoreKind, appId: string) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onInspectMediaPath: (path: string) => void;
}

export function LibraryView({
  games,
  stats,
  loading,
  soundEnabled,
  onRefresh,
  onArchiveGame,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onInspectMediaPath,
}: LibraryViewProps) {
  const { t } = useTranslation();
  const [viewMode, setViewMode] = useState<"grid" | "shelf">("grid");
  const [storeFilter, setStoreFilter] = useState<"all" | StoreKind>("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<"title" | "size">("title");
  const [showManualForm, setShowManualForm] = useState(false);

  const [manualTitle, setManualTitle] = useState("");
  const [manualPath, setManualPath] = useState("");
  const [manualExe, setManualExe] = useState("");
  const [manualVersion, setManualVersion] = useState("");
  const [manualError, setManualError] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return games
      .filter((g) => (storeFilter === "all" ? true : g.store === storeFilter))
      .filter((g) => {
        if (statusFilter === "installed") return g.status.installed;
        if (statusFilter === "shelf") return g.status.archivedOnShelf;
        if (statusFilter === "cloud") return g.status.ownedCloudOnly;
        return true;
      })
      .filter((g) =>
        q
          ? g.title.toLowerCase().includes(q) || g.storeAppId.toLowerCase().includes(q)
          : true,
      )
      .sort((a, b) =>
        sortBy === "size" ? b.sizeBytes - a.sizeBytes : a.title.localeCompare(b.title),
      );
  }, [games, storeFilter, statusFilter, search, sortBy]);

  async function handleAddManual(e: React.FormEvent) {
    e.preventDefault();
    setManualError(null);
    try {
      await addManualGame({
        title: manualTitle.trim(),
        installPath: manualPath.trim(),
        executableRelPath: manualExe.trim() || undefined,
        versionTag: manualVersion.trim() || undefined,
      });
      setManualTitle("");
      setManualPath("");
      setManualExe("");
      setManualVersion("");
      setShowManualForm(false);
      onRefresh();
    } catch (err) {
      setManualError(err instanceof Error ? err.message : String(err));
    }
  }

  const storeTabs: Array<"all" | StoreKind> = ["all", "steam", "gog", "epic", "amazon", "manual"];
  const statusTabs: StatusFilter[] = ["all", "installed", "shelf", "cloud"];

  return (
    <div className="space-y-4">
      <StatsHeroStrip stats={stats} />

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex rounded-xl border border-slate-800 bg-slate-950 p-0.5">
            <button
              type="button"
              onClick={() => setViewMode("grid")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-xs font-semibold transition-colors ${
                viewMode === "grid"
                  ? "bg-sky-500 text-slate-950"
                  : "text-slate-300 hover:text-white"
              }`}
            >
              <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.library.modeGrid")}
            </button>
            <button
              type="button"
              onClick={() => setViewMode("shelf")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-xs font-semibold transition-colors ${
                viewMode === "shelf"
                  ? "bg-sky-500 text-slate-950"
                  : "text-slate-300 hover:text-white"
              }`}
            >
              <Library className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.library.modeShelf")}
            </button>
          </div>

          {viewMode === "grid" && (
            <div className="flex flex-wrap gap-1.5">
              {statusTabs.map((tab) => {
                const active = statusFilter === tab;
                return (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => setStatusFilter(tab)}
                    className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                      active
                        ? "bg-emerald-500 text-slate-950"
                        : "border border-slate-800 bg-slate-900 text-slate-300 hover:bg-slate-800"
                    }`}
                  >
                    {t(`views.library.statusTabs.${tab}`)}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setShowManualForm((v) => !v)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800"
          >
            <FolderPlus className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
            {t("views.library.addManualButton")}
          </button>
          <button
            type="button"
            onClick={onRefresh}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
            {t("common.refresh")}
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap gap-1.5">
          {storeTabs.map((tab) => {
            const active = storeFilter === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setStoreFilter(tab)}
                className={`rounded-lg px-2.5 py-1 text-xs font-medium transition-colors ${
                  active
                    ? "bg-sky-500 text-slate-950"
                    : "border border-slate-800 bg-slate-900 text-slate-300 hover:bg-slate-800"
                }`}
              >
                {t(`stores.${tab}`)}
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-60">
            <Search
              className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-500"
              aria-hidden="true"
            />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("views.library.searchPlaceholder")}
              className="w-full rounded-xl border border-slate-800 bg-slate-900 py-1.5 pl-9 pr-3 text-xs text-slate-100 placeholder:text-slate-500"
            />
          </div>
          <button
            type="button"
            onClick={() => setSortBy((s) => (s === "title" ? "size" : "title"))}
            className="rounded-xl border border-slate-800 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-300 hover:bg-slate-800"
          >
            {sortBy === "title" ? t("views.library.sortByTitle") : t("views.library.sortBySize")}
          </button>
        </div>
      </div>

      {showManualForm && (
        <form
          onSubmit={handleAddManual}
          className="grid gap-3 rounded-2xl border border-sky-500/30 bg-slate-900/80 p-4 sm:grid-cols-2"
        >
          <h2 className="text-sm font-semibold text-white sm:col-span-2">
            {t("views.library.manualFormTitle")}
          </h2>
          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.library.manualTitleLabel")}</span>
            <input
              required
              value={manualTitle}
              onChange={(e) => setManualTitle(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.library.manualPathLabel")}</span>
            <input
              required
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.library.manualExeLabel")}</span>
            <input
              value={manualExe}
              onChange={(e) => setManualExe(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.library.manualVersionLabel")}</span>
            <input
              value={manualVersion}
              onChange={(e) => setManualVersion(e.target.value)}
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
          {manualError && (
            <p className="text-xs text-rose-400 sm:col-span-2">
              {t("common.errorPrefix")}: {manualError}
            </p>
          )}
          <div className="flex justify-end gap-2 sm:col-span-2">
            <button
              type="button"
              onClick={() => setShowManualForm(false)}
              className="rounded-lg border border-slate-700 px-3 py-1.5 text-xs text-slate-300"
            >
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              className="rounded-lg bg-sky-500 px-4 py-1.5 text-xs font-semibold text-slate-950"
            >
              {t("views.library.manualSubmit")}
            </button>
          </div>
        </form>
      )}

      {viewMode === "shelf" ? (
        <ShelfView
          games={games}
          soundEnabled={soundEnabled}
          onFocusGame={onFocusGame}
          onRestoreArchivePath={onRestoreArchivePath}
          onPrintBoxArt={onPrintBoxArt}
          onInspectMediaPath={onInspectMediaPath}
        />
      ) : filtered.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-800 bg-slate-900/40 p-8 text-center">
          <p className="text-sm font-semibold text-white">{t("views.library.emptyTitle")}</p>
          <p className="mt-1 text-xs text-slate-400">{t("views.library.emptyDescription")}</p>
        </div>
      ) : (
        <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {filtered.map((game) => {
            const firstShelf = game.shelfArchives[0];
            return (
              <article
                key={`${game.store}-${game.storeAppId}-${game.installPath ?? "cloud"}`}
                onMouseEnter={() => onFocusGame(game.title, game.store, game.storeAppId)}
                className="flex flex-col justify-between rounded-2xl border border-slate-800 bg-slate-900/70 p-4 transition hover:border-[rgb(var(--ambient-primary)/0.45)]"
              >
                <div className="space-y-2">
                  <div className="flex items-start justify-between gap-2">
                    <h3 className="font-semibold text-white">{game.title}</h3>
                    <span className="shrink-0 rounded-md border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] font-medium text-sky-300">
                      {t(`stores.${game.store}`)}
                    </span>
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {game.status.installed && (
                      <span className="inline-flex items-center gap-1 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-2 py-0.5 text-[11px] text-emerald-300">
                        <HardDrive className="h-3 w-3" aria-hidden="true" />
                        {t("views.library.statusBadges.installed")}
                      </span>
                    )}
                    {game.status.archivedOnShelf && firstShelf && (
                      <span className="inline-flex items-center gap-1 rounded-md border border-sky-500/40 bg-sky-500/10 px-2 py-0.5 text-[11px] text-sky-300">
                        <Disc3 className="h-3 w-3" aria-hidden="true" />
                        {t("views.library.statusBadges.onShelf", {
                          media: firstShelf.mediaLabel,
                        })}
                      </span>
                    )}
                    {game.status.ownedCloudOnly && (
                      <span className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800/80 px-2 py-0.5 text-[11px] text-slate-300">
                        <Cloud className="h-3 w-3" aria-hidden="true" />
                        {t("views.library.statusBadges.cloudOnly")}
                      </span>
                    )}
                  </div>

                  {game.installPath && (
                    <p className="truncate text-xs text-slate-400" title={game.installPath}>
                      {game.installPath}
                    </p>
                  )}

                  {game.sizeBytes > 0 && (
                    <div className="flex items-center gap-3 text-xs text-slate-300">
                      <span className="font-medium text-emerald-300">
                        {formatBytes(game.sizeBytes)}
                      </span>
                      <span className="text-slate-500">·</span>
                      <span>{t("views.library.buildLabel", { version: game.buildVersion })}</span>
                    </div>
                  )}
                </div>

                {game.installedGame ? (
                  <button
                    type="button"
                    onClick={() => onArchiveGame(game.installedGame!)}
                    className="mt-4 inline-flex items-center justify-center gap-2 rounded-xl bg-sky-500/15 px-3 py-2 text-xs font-semibold text-sky-300 ring-1 ring-sky-500/30 transition hover:bg-sky-500 hover:text-slate-950"
                  >
                    <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.library.archiveAction")}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled
                    className="mt-4 inline-flex cursor-not-allowed items-center justify-center gap-2 rounded-xl border border-slate-800 bg-slate-950/60 px-3 py-2 text-xs text-slate-500"
                  >
                    {t("views.library.archiveDisabledHint")}
                  </button>
                )}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
