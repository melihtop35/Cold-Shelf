import {
  Archive,
  Cloud,
  Disc3,
  FolderPlus,
  HardDrive,
  HardDriveDownload,
  Printer,
  RefreshCw,
  Search,
  Sparkles,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addManualGame,
  formatBytes,
  type CatalogStats,
  type GameEntry,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import { useCachedImageDataUrl } from "../utils/artworkCache";
import { playConsoleSelectSound } from "../utils/soundFx";
import { StatsHeroStrip } from "./StatsHeroStrip";

type StatusFilter = "all" | "installed" | "shelf" | "cloud";

interface LibraryViewProps {
  games: UnifiedGameEntry[];
  stats: CatalogStats;
  loading: boolean;
  soundEnabled: boolean;
  metadataSyncing: boolean;
  onRefresh: () => void;
  onSyncMetadata: () => void;
  onArchiveGame: (game: GameEntry) => void;
  onOpenArchiveDrawer: () => void;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
}

function gameKey(g: UnifiedGameEntry): string {
  return `${g.store}:${g.storeAppId}:${g.installPath ?? "cloud"}`;
}

function PosterCard({
  game,
  focused,
  onFocus,
  onArchive,
  onRestore,
}: {
  game: UnifiedGameEntry;
  focused: boolean;
  onFocus: () => void;
  onArchive: () => void;
  onRestore: () => void;
}) {
  const { t } = useTranslation();
  const coverUrl = useCachedImageDataUrl(game.metadata?.coverPath);
  const firstShelf = game.shelfArchives[0];

  return (
    <article
      onMouseEnter={onFocus}
      onFocus={onFocus}
      className={`group relative flex flex-col overflow-hidden rounded-md border bg-[#111318] transition-all duration-200 ${
        focused
          ? "scale-[1.02] border-[rgb(var(--ambient-primary))] ring-2 ring-[rgb(var(--ambient-primary)/0.65)] shadow-[0_14px_30px_-10px_rgba(0,0,0,0.85)]"
          : "border-white/[0.08] hover:border-white/25"
      }`}
    >
      <button
        type="button"
        onClick={onFocus}
        className="relative aspect-[2/3] w-full overflow-hidden bg-[#181B22] text-left focus:outline-none"
      >
        {coverUrl ? (
          <img
            src={coverUrl}
            alt={game.title}
            className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
          />
        ) : (
          <div className="flex h-full w-full flex-col justify-between bg-gradient-to-b from-[#181B22] to-[#0B0D11] p-3">
            <span className="font-mono text-[10px] uppercase tracking-widest text-amber-400/90">
              {t(`stores.${game.store}`)}
            </span>
            <p className="line-clamp-4 text-sm font-bold leading-snug text-white">
              {game.title}
            </p>
            <span className="font-mono text-[10px] text-zinc-500">
              {game.sizeBytes > 0 ? formatBytes(game.sizeBytes) : t("views.library.statusBadges.cloudOnly")}
            </span>
          </div>
        )}

        {/* Minimal corner hardware status pill */}
        <div className="absolute inset-x-0 bottom-0 flex items-center justify-between gap-1 bg-gradient-to-t from-black/95 via-black/65 to-transparent px-2.5 pb-2 pt-6">
          {game.status.archivedOnShelf && firstShelf ? (
            <span className="inline-flex items-center gap-1 rounded-sm border border-amber-500/45 bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-amber-300">
              <Disc3 className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.onShelf", { media: firstShelf.mediaLabel })}
            </span>
          ) : game.status.installed ? (
            <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-emerald-300">
              <HardDrive className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.installed")}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-black/70 px-1.5 py-0.5 font-mono text-[10px] uppercase text-zinc-300">
              <Cloud className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.cloudOnly")}
            </span>
          )}
        </div>
      </button>

      {/* Clean tactile action strip */}
      <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] bg-[#0D0F14] px-2.5 py-2">
        <div className="min-w-0">
          <h3 className="truncate text-xs font-semibold text-white">{game.title}</h3>
          <p className="truncate font-mono text-[10px] text-zinc-500">
            {t(`stores.${game.store}`)}
            {game.sizeBytes > 0 ? ` · ${formatBytes(game.sizeBytes)}` : ""}
          </p>
        </div>

        {game.installedGame ? (
          <button
            type="button"
            onClick={onArchive}
            aria-label={`${t("views.library.archiveAction")}: ${game.title}`}
            title={t("views.library.archiveAction")}
            className="shrink-0 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-1 font-mono text-[10px] font-bold uppercase text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
          >
            <Archive className="h-3 w-3" aria-hidden="true" />
          </button>
        ) : firstShelf ? (
          <button
            type="button"
            onClick={onRestore}
            aria-label={`${t("views.library.restoreAction")}: ${game.title}`}
            title={t("views.library.restoreAction")}
            className="shrink-0 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2 py-1 font-mono text-[10px] font-bold uppercase text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
          >
            <HardDriveDownload className="h-3 w-3" aria-hidden="true" />
          </button>
        ) : null}
      </div>
    </article>
  );
}

export function LibraryView({
  games,
  stats,
  loading,
  soundEnabled,
  metadataSyncing,
  onRefresh,
  onSyncMetadata,
  onArchiveGame,
  onOpenArchiveDrawer,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
}: LibraryViewProps) {
  const { t } = useTranslation();
  const [storeFilter, setStoreFilter] = useState<"all" | StoreKind>("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<"title" | "size">("title");
  const [showManualForm, setShowManualForm] = useState(false);
  const [focusedKey, setFocusedKey] = useState<string>("");
  const searchInputRef = useRef<HTMLInputElement | null>(null);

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

  const focusedGame = useMemo(
    () => filtered.find((g) => gameKey(g) === focusedKey) ?? filtered[0] ?? null,
    [filtered, focusedKey],
  );

  useEffect(() => {
    if (!focusedGame) return;
    onFocusGame(
      focusedGame.title,
      focusedGame.store,
      focusedGame.storeAppId,
      focusedGame.metadata?.coverPath ?? focusedGame.metadata?.heroPath ?? null,
    );
  }, [focusedGame, onFocusGame]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";
      if (e.key === "/" && !isTyping) {
        e.preventDefault();
        searchInputRef.current?.focus();
        return;
      }
      if (isTyping || filtered.length === 0) return;

      const idx = Math.max(
        0,
        filtered.findIndex((g) => gameKey(g) === (focusedGame ? gameKey(focusedGame) : "")),
      );
      if (e.key === "ArrowRight") {
        e.preventDefault();
        const next = filtered[(idx + 1) % filtered.length];
        setFocusedKey(gameKey(next));
        playConsoleSelectSound(soundEnabled);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        const prev = filtered[(idx - 1 + filtered.length) % filtered.length];
        setFocusedKey(gameKey(prev));
        playConsoleSelectSound(soundEnabled);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [filtered, focusedGame, soundEnabled]);

  const heroArtUrl = useCachedImageDataUrl(
    focusedGame?.metadata?.heroPath ?? focusedGame?.metadata?.coverPath,
  );
  const logoUrl = useCachedImageDataUrl(focusedGame?.metadata?.logoPath);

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
    <div className="space-y-5">
      {/* Artwork-First Hero Stage */}
      {focusedGame && (
        <section
          aria-label={focusedGame.title}
          className="relative overflow-hidden rounded-md border border-white/[0.1] bg-[#111318]"
        >
          {heroArtUrl ? (
            <img
              src={heroArtUrl}
              alt=""
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-35"
            />
          ) : (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 bg-[radial-gradient(640px_circle_at_80%_20%,rgb(var(--ambient-glow)/0.18),transparent_65%)]"
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-r from-[#090A0D] via-[#090A0D]/85 to-transparent"
          />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-gradient-to-t from-[#090A0D] to-transparent"
          />

          <div className="relative z-10 flex flex-col justify-between gap-4 p-6 md:min-h-[220px]">
            <div className="max-w-3xl space-y-2.5">
              <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider">
                <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
                  {t(`stores.${focusedGame.store}`)}
                </span>
                {focusedGame.metadata?.releaseYear && (
                  <span className="text-zinc-300">{focusedGame.metadata.releaseYear}</span>
                )}
                {focusedGame.metadata?.developer && (
                  <span className="text-zinc-400">· {focusedGame.metadata.developer}</span>
                )}
                {focusedGame.sizeBytes > 0 && (
                  <span className="text-emerald-400">
                    · {formatBytes(focusedGame.sizeBytes)}
                  </span>
                )}
                <span className="text-zinc-500">
                  · {t("views.library.buildLabel", { version: focusedGame.buildVersion })}
                </span>
              </div>

              {logoUrl ? (
                <img
                  src={logoUrl}
                  alt={focusedGame.title}
                  className="max-h-16 max-w-xs object-contain"
                />
              ) : (
                <h2 className="text-2xl font-extrabold tracking-tight text-white md:text-3xl">
                  {focusedGame.title}
                </h2>
              )}

              {focusedGame.metadata?.genres && focusedGame.metadata.genres.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {focusedGame.metadata.genres.slice(0, 3).map((genre) => (
                    <span
                      key={genre}
                      className="rounded-sm border border-white/10 bg-[#181B22]/90 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300"
                    >
                      {genre}
                    </span>
                  ))}
                </div>
              )}

              <p className="line-clamp-2 max-w-2xl text-xs leading-relaxed text-zinc-300">
                {focusedGame.metadata?.description || t("views.library.noHeroDescription")}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              {focusedGame.installedGame ? (
                <button
                  type="button"
                  onClick={() => onArchiveGame(focusedGame.installedGame!)}
                  className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 transition hover:bg-amber-400"
                >
                  <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.library.archiveAction")}
                </button>
              ) : focusedGame.shelfArchives[0] ? (
                <button
                  type="button"
                  onClick={() => onRestoreArchivePath(focusedGame.shelfArchives[0].archivePath)}
                  className="inline-flex items-center gap-2 rounded-sm bg-emerald-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 transition hover:bg-emerald-400"
                >
                  <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.library.restoreAction")}
                </button>
              ) : (
                <button
                  type="button"
                  disabled
                  className="rounded-sm border border-white/10 bg-[#181B22] px-4 py-2 text-xs text-zinc-500"
                >
                  {t("views.library.archiveDisabledHint")}
                </button>
              )}

              {focusedGame.shelfArchives[0] && focusedGame.installedGame && (
                <button
                  type="button"
                  onClick={() => onRestoreArchivePath(focusedGame.shelfArchives[0].archivePath)}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
                >
                  <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.library.restoreAction")}
                </button>
              )}

              <button
                type="button"
                onClick={() => onPrintBoxArt(focusedGame)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22]/90 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
              >
                <Printer className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                {t("views.shelf.printArtAction")}
              </button>
            </div>
          </div>
        </section>
      )}

      <StatsHeroStrip stats={stats} />

      {/* Filter & Console Controls Strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[#111318] p-3">
        <div className="flex flex-wrap items-center gap-1.5">
          {statusTabs.map((tab) => {
            const active = statusFilter === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setStatusFilter(tab)}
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
          {storeTabs.map((tab) => {
            const active = storeFilter === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setStoreFilter(tab)}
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
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("views.library.searchPlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] py-1.5 pl-8 pr-3 text-xs text-white placeholder:text-zinc-500"
            />
          </div>
          <button
            type="button"
            onClick={() => setSortBy((s) => (s === "title" ? "size" : "title"))}
            className="rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 font-mono text-[11px] text-zinc-300 hover:text-white"
          >
            {sortBy === "title" ? t("views.library.sortByTitle") : t("views.library.sortBySize")}
          </button>
          <button
            type="button"
            onClick={() => setShowManualForm((v) => !v)}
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
            onClick={onRefresh}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1.5 text-xs text-zinc-200 hover:text-white"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
            {t("common.refresh")}
          </button>
        </div>
      </div>

      {showManualForm && (
        <form
          onSubmit={handleAddManual}
          className="grid gap-3 rounded-md border border-amber-500/35 bg-[#111318] p-4 sm:grid-cols-2"
        >
          <h2 className="text-sm font-semibold text-white sm:col-span-2">
            {t("views.library.manualFormTitle")}
          </h2>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualTitleLabel")}</span>
            <input
              required
              value={manualTitle}
              onChange={(e) => setManualTitle(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualPathLabel")}</span>
            <input
              required
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualExeLabel")}</span>
            <input
              value={manualExe}
              onChange={(e) => setManualExe(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualVersionLabel")}</span>
            <input
              value={manualVersion}
              onChange={(e) => setManualVersion(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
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
              className="rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300"
            >
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              className="rounded-sm bg-amber-500 px-4 py-1.5 text-xs font-bold text-zinc-950"
            >
              {t("views.library.manualSubmit")}
            </button>
          </div>
        </form>
      )}

      {filtered.length === 0 ? (
        <div className="rounded-md border border-dashed border-white/15 bg-[#111318] p-10 text-center">
          <p className="text-sm font-semibold text-white">{t("views.library.emptyTitle")}</p>
          <p className="mt-1 text-xs text-zinc-400">{t("views.library.emptyDescription")}</p>
        </div>
      ) : (
        <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
          {filtered.map((game) => {
            const k = gameKey(game);
            const active = focusedGame ? gameKey(focusedGame) === k : false;
            return (
              <PosterCard
                key={k}
                game={game}
                focused={active}
                onFocus={() => setFocusedKey(k)}
                onArchive={() => game.installedGame && onArchiveGame(game.installedGame)}
                onRestore={() =>
                  game.shelfArchives[0] && onRestoreArchivePath(game.shelfArchives[0].archivePath)
                }
              />
            );
          })}
        </div>
      )}
    </div>
  );
}
