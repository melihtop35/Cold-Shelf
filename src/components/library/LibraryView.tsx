import { LoaderCircle } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addManualGame,
  mergeGroupMetadata,
  type StoreKind,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { playConsoleSelectSound } from "../../utils/soundFx";
import {
  getLibraryHeroRotationMode,
  type LibraryHeroRotationMode,
} from "../../utils/libraryHero";
import { useTaskProgress } from "../../hooks/useTaskProgress";
import { matchesLibraryGameFilters, parseSearchQuery } from "../../utils/searchFilters";
import { FixMetadataModal } from "../FixMetadataModal";
import { GameDetailModal } from "../GameDetailModal";
import { formatTaskProgressText, MiniProgressBar } from "../MiniProgressBar";
import { StatsHeroStrip } from "../StatsHeroStrip";
import { CloudConnectBanner } from "./CloudConnectBanner";
import { GamePosterCard } from "./GamePosterCard";
import { LibraryFilterBar } from "./LibraryFilterBar";
import { LibraryHeroBanner } from "./LibraryHeroBanner";
import {
  gameKey,
  type DisplayGroupItem,
  type LibraryViewProps,
  type StatusFilter,
} from "./types";

const INITIAL_VISIBLE_CARDS = 60;
const VISIBLE_CARDS_STEP = 48;

export function LibraryView({
  groupedGames,
  platform,
  stats,
  loading,
  soundEnabled,
  dynamicAmbientLighting,
  metadataSyncing,
  linkedAccountsCount,
  onOpenAccountsSettings,
  onRefresh,
  onSyncMetadata,
  onArchiveGame,
  onOpenArchiveDrawer,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onMetadataMatched,
  onSplitDuplicateCopy,
  gamepadTriggerSeq,
  gamepadBackSeq,
  onDetailOpenChange,
}: LibraryViewProps) {
  const { t, i18n } = useTranslation();
  const [storeFilter, setStoreFilter] = useState<"all" | StoreKind>("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<"title" | "size">("title");
  const [showManualForm, setShowManualForm] = useState(false);
  const [focusedKey, setFocusedKey] = useState<string>("");
  const [heroRotationMode] = useState(getLibraryHeroRotationMode);
  const [detailState, setDetailState] = useState<DisplayGroupItem | null>(null);
  const [fixMatchGame, setFixMatchGame] = useState<UnifiedGameEntry | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const [manualTitle, setManualTitle] = useState("");
  const [manualPath, setManualPath] = useState("");
  const [manualExe, setManualExe] = useState("");
  const [manualVersion, setManualVersion] = useState("");
  const [manualError, setManualError] = useState<string | null>(null);
  const libraryScanProgress = useTaskProgress("scan_library", loading);

  const filtered = useMemo(() => {
    const parsedSearch = parseSearchQuery(search);
    const items: DisplayGroupItem[] = [];
    for (const group of groupedGames) {
      const displayCopy =
        storeFilter === "all"
          ? group.primary
          : group.copies.find((c) => c.store === storeFilter);
      if (!displayCopy) continue;

      if (statusFilter !== "all") {
        if (storeFilter !== "all") {
          if (statusFilter === "installed" && !displayCopy.status.installed) continue;
          if (statusFilter === "shelf" && !displayCopy.status.archivedOnShelf) continue;
          if (statusFilter === "cloud" &&
            (displayCopy.status.installed || displayCopy.status.archivedOnShelf ||
              (!displayCopy.status.ownedCloudOnly && !displayCopy.gamePassCatalog))) continue;
        } else {
          if (statusFilter === "installed" && !group.hasInstalledCopy) continue;
          if (statusFilter === "shelf" && !group.hasArchivedCopy) continue;
          if (
            statusFilter === "cloud" &&
            (group.hasInstalledCopy ||
              group.hasArchivedCopy ||
              !group.copies.some((c) => c.status.ownedCloudOnly || c.gamePassCatalog))
          ) {
            continue;
          }
        }
      }

      if (!matchesLibraryGameFilters(group.copies, parsedSearch)) {
        continue;
      }

      items.push({ group, displayCopy });
    }

    return items.sort((a, b) =>
      sortBy === "size"
        ? b.displayCopy.sizeBytes - a.displayCopy.sizeBytes
        : a.displayCopy.title.localeCompare(b.displayCopy.title, i18n.language),
    );
  }, [groupedGames, storeFilter, statusFilter, search, sortBy, i18n.language]);

  const [heroKey, setHeroKey] = useState(() => {
    const candidates = filtered.filter(
      (item) => gameKey(item.displayCopy) !== focusedKey,
    );
    if (candidates.length === 0) return "";
    const index =
      heroRotationMode === "random"
        ? Math.floor(Math.random() * candidates.length)
        : 0;
    return gameKey(candidates[index].displayCopy);
  });

  const focusedItem = useMemo(
    () =>
      filtered.find((item) => gameKey(item.displayCopy) === focusedKey) ??
      filtered[0] ??
      null,
    [filtered, focusedKey],
  );
  const focusedGame = focusedItem?.displayCopy ?? null;
  const focusedGameKey = focusedGame ? gameKey(focusedGame) : "";
  const heroItem = useMemo(
    () =>
      filtered.find(
        (item) =>
          gameKey(item.displayCopy) === heroKey &&
          gameKey(item.displayCopy) !== focusedKey,
      ) ??
      filtered.find((item) => gameKey(item.displayCopy) !== focusedKey) ??
      null,
    [filtered, focusedKey, heroKey],
  );

  const chooseNextHeroKey = useCallback(
    (currentKey: string, mode: LibraryHeroRotationMode) => {
      const candidates = filtered.filter(
        (item) =>
          gameKey(item.displayCopy) !== focusedKey &&
          gameKey(item.displayCopy) !== currentKey,
      );
      if (candidates.length === 0) return currentKey;
      if (mode === "random") {
        return gameKey(candidates[Math.floor(Math.random() * candidates.length)].displayCopy);
      }

      const currentIndex = filtered.findIndex(
        (item) => gameKey(item.displayCopy) === currentKey,
      );
      for (let offset = 1; offset <= filtered.length; offset += 1) {
        const item = filtered[(currentIndex + offset + filtered.length) % filtered.length];
        const key = gameKey(item.displayCopy);
        if (key !== focusedKey && key !== currentKey) return key;
      }
      return gameKey(candidates[0].displayCopy);
    },
    [filtered, focusedKey],
  );

  useEffect(() => {
    if (heroItem && gameKey(heroItem.displayCopy) !== heroKey) {
      setHeroKey(gameKey(heroItem.displayCopy));
    }
  }, [heroItem, heroKey]);

  useEffect(() => {
    if (filtered.length < 2) return;
    let intervalId: number | null = null;

    const startRotation = () => {
      if (intervalId !== null) return;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      intervalId = window.setInterval(() => {
        setHeroKey((currentKey) => chooseNextHeroKey(currentKey, heroRotationMode));
      }, 10_000);
    };

    const stopRotation = () => {
      if (intervalId !== null) {
        window.clearInterval(intervalId);
        intervalId = null;
      }
    };

    const onVisibilityChange = () => {
      if (typeof document === "undefined") return;
      if (document.visibilityState === "hidden") {
        stopRotation();
      } else {
        startRotation();
      }
    };

    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", onVisibilityChange);
    }
    startRotation();

    return () => {
      stopRotation();
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", onVisibilityChange);
      }
    };
  }, [chooseNextHeroKey, filtered.length, heroRotationMode]);

  const [visibleCount, setVisibleCount] = useState(INITIAL_VISIBLE_CARDS);
  const loadMoreSentinelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setVisibleCount(INITIAL_VISIBLE_CARDS);
  }, [statusFilter, storeFilter, search, sortBy]);

  const visibleItems = useMemo(
    () => filtered.slice(0, visibleCount),
    [filtered, visibleCount],
  );
  const remainingCount = Math.max(0, filtered.length - visibleItems.length);

  useEffect(() => {
    if (remainingCount <= 0) return;
    const node = loadMoreSentinelRef.current;
    if (!node || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisibleCount((prev) => prev + VISIBLE_CARDS_STEP);
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [remainingCount, visibleItems.length]);

  useEffect(() => {
    if (!focusedItem) return;
    const g = focusedItem.displayCopy;
    const art =
      g.metadata?.coverPath ??
      g.metadata?.heroPath ??
      g.metadata?.iconPath ??
      focusedItem.group.copies.find(
        (c) => c.metadata?.coverPath || c.metadata?.heroPath,
      )?.metadata?.coverPath ??
      null;
    onFocusGame(g.title, g.store, g.storeAppId, art);
  }, [focusedItem, onFocusGame]);

  const handleHoverKey = useCallback((k: string) => {
    setFocusedKey((prev) => (prev === k ? prev : k));
  }, []);

  const handleSelectKey = useCallback((k: string) => {
    setFocusedKey((prev) => (prev === k ? prev : k));
  }, []);

  useEffect(() => {
    onDetailOpenChange?.(Boolean(detailState || fixMatchGame));
  }, [detailState, fixMatchGame, onDetailOpenChange]);

  useEffect(() => {
    if (
      gamepadTriggerSeq &&
      gamepadTriggerSeq > 0 &&
      focusedItem &&
      !detailState &&
      !fixMatchGame
    ) {
      setDetailState(focusedItem);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gamepadTriggerSeq]);

  useEffect(() => {
    if (gamepadBackSeq && gamepadBackSeq > 0) {
      if (fixMatchGame) setFixMatchGame(null);
      else if (detailState) setDetailState(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gamepadBackSeq]);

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
      if (isTyping || filtered.length === 0 || detailState || fixMatchGame) return;

      const idx = Math.max(
        0,
        filtered.findIndex((item) => gameKey(item.displayCopy) === focusedGameKey),
      );
      if (e.key === "ArrowRight") {
        e.preventDefault();
        const next = filtered[(idx + 1) % filtered.length];
        handleSelectKey(gameKey(next.displayCopy));
        playConsoleSelectSound(soundEnabled);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        const prev = filtered[(idx - 1 + filtered.length) % filtered.length];
        handleSelectKey(gameKey(prev.displayCopy));
        playConsoleSelectSound(soundEnabled);
      } else if (
        e.key === "Enter" &&
        focusedItem &&
        !target?.closest("button, a, input, textarea, select")
      ) {
        e.preventDefault();
        setDetailState(focusedItem);
        playConsoleSelectSound(soundEnabled);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    filtered,
    focusedItem,
    focusedGameKey,
    detailState,
    fixMatchGame,
    handleSelectKey,
    soundEnabled,
  ]);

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

  return (
    <div className="space-y-5">
      {/* Artwork-First Hero Stage */}
      {heroItem && (
        <LibraryHeroBanner
          focusedGame={heroItem.displayCopy}
          focusedMergedMeta={mergeGroupMetadata(
            heroItem.displayCopy,
            heroItem.group.copies,
          )}
          onArchiveGame={onArchiveGame}
          onRestoreArchivePath={onRestoreArchivePath}
          onPrintBoxArt={onPrintBoxArt}
          onOpenFixMatch={setFixMatchGame}
        />
      )}

      <StatsHeroStrip stats={stats} />

      {/* Filter & Console Controls Strip */}
      <LibraryFilterBar
        statusFilter={statusFilter}
        onChangeStatusFilter={setStatusFilter}
        storeFilter={storeFilter}
        onChangeStoreFilter={setStoreFilter}
        search={search}
        onChangeSearch={setSearch}
        searchInputRef={searchInputRef}
        sortBy={sortBy}
        onToggleSort={() => setSortBy((s) => (s === "title" ? "size" : "title"))}
        onToggleManualForm={() => setShowManualForm((v) => !v)}
        onOpenArchiveDrawer={onOpenArchiveDrawer}
        metadataSyncing={metadataSyncing}
        onSyncMetadata={onSyncMetadata}
        loading={loading}
        onRefresh={onRefresh}
      />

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

      {linkedAccountsCount === 0 && (statusFilter === "all" || statusFilter === "cloud") && (
        <CloudConnectBanner onOpenAccountsSettings={onOpenAccountsSettings} />
      )}

      {filtered.length === 0 && loading && groupedGames.length === 0 ? (
        <div
          role="status"
          className="mx-auto flex max-w-xl flex-col items-center justify-center gap-3 rounded-md border border-dashed border-white/15 bg-[#111318] p-10 text-center text-sm text-zinc-300"
        >
          <div className="flex items-center gap-2">
            <LoaderCircle className="h-4 w-4 animate-spin text-amber-400" aria-hidden="true" />
            <span>{t("views.library.loadingLibrary")}</span>
          </div>
          <MiniProgressBar
            {...formatTaskProgressText(
              t,
              libraryScanProgress,
              t("progress.stages.scanning_stores"),
            )}
            className="w-full max-w-md text-left"
          />
        </div>
      ) : filtered.length === 0 ? (
        <div className="rounded-md border border-dashed border-white/15 bg-[#111318] p-10 text-center">
          <p className="text-sm font-semibold text-white">
            {t("views.library.emptyTitle")}
          </p>
          <p className="mt-1 text-xs text-zinc-400">
            {t("views.library.emptyDescription")}
          </p>
        </div>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
            {visibleItems.map((item) => {
              const k = gameKey(item.displayCopy);
              return (
                <GamePosterCard
                  key={`${item.group.groupId}:${k}`}
                  cardKey={k}
                  group={item.group}
                  game={item.displayCopy}
                  focused={focusedGameKey === k}
                  dynamicAmbientLighting={dynamicAmbientLighting}
                  onHoverKey={handleHoverKey}
                  onSelectKey={handleSelectKey}
                  onOpenDetail={setDetailState}
                  onArchiveGame={onArchiveGame}
                  onRestoreArchivePath={onRestoreArchivePath}
                />
              );
            })}
          </div>
          {remainingCount > 0 && (
            <div ref={loadMoreSentinelRef} className="mt-4 flex justify-center">
              <button
                type="button"
                onClick={() => setVisibleCount((prev) => prev + VISIBLE_CARDS_STEP)}
                className="rounded-sm border border-white/15 bg-[#181B22] px-4 py-2 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
              >
                {t("views.library.loadMoreGames", { remaining: remainingCount })}
              </button>
            </div>
          )}
        </>
      )}

      {detailState && (
        <GameDetailModal
          platform={platform}
          group={
            groupedGames.find((g) => g.groupId === detailState.group.groupId) ??
            detailState.group
          }
          initialCopyKey={`${detailState.displayCopy.store}:${detailState.displayCopy.storeAppId}`}
          onClose={() => setDetailState(null)}
          onArchiveGame={onArchiveGame}
          onRestoreArchivePath={onRestoreArchivePath}
          onPrintBoxArt={onPrintBoxArt}
          onFixMatch={(g) => setFixMatchGame(g)}
          onSplitCopy={onSplitDuplicateCopy}
        />
      )}

      {fixMatchGame && (
        <FixMetadataModal
          game={fixMatchGame}
          onClose={() => setFixMatchGame(null)}
          onApplied={(meta) => {
            onMetadataMatched?.(meta);
          }}
        />
      )}
    </div>
  );
}
