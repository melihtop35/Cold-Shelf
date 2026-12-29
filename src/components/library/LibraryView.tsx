import { FolderPlus, Link2, ListChecks, LoaderCircle } from "lucide-react";
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addManualGame,
  mergeGroupMetadata,
  type LibraryViewMode,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { triggerFeedback } from "../../utils/haptics";
import {
  getLibraryHeroRotationMode,
  type LibraryHeroRotationMode,
} from "../../utils/libraryHero";
import { useTaskProgress } from "../../hooks/useTaskProgress";
import { useLocalActivity } from "../../hooks/useLocalActivity";
import { useGamepad } from "../../hooks/useGamepad";
import {
  activateFocusedElement,
  moveSpatialFocus,
  scrollActiveScope,
  stopSmoothScroll,
} from "../../utils/gamepadSpatialNav";
import { matchesLibraryGameFilters, parseSearchQuery } from "../../utils/searchFilters";
import { matchesPersonalFilters, personalGameCover, personalGameTitle } from "../../utils/personalFilters";
import { compareLibraryItems, nextLibrarySort } from "../../utils/localActivity";
import { FixMetadataModal } from "../FixMetadataModal";
import { GameDetailModal } from "../GameDetailModal";
import { formatTaskProgressText, MiniProgressBar } from "../MiniProgressBar";
import { StatsHeroStrip } from "../StatsHeroStrip";
import { ThemeComponentHost } from "../../theme/ThemeComponentHost";
import { CloudConnectBanner } from "./CloudConnectBanner";
import { GameListRow } from "./GameListRow";
import { GamePosterCard } from "./GamePosterCard";
import { GameShowcaseCard } from "./GameShowcaseCard";
import { LibraryFilterBar } from "./LibraryFilterBar";
import { PersonalLibraryFilters } from "./PersonalLibraryFilters";
import { BulkPersonalEditor } from "./BulkPersonalEditor";
import { LibraryHeroBanner } from "./LibraryHeroBanner";
import {
  gameKey,
  type DisplayGroupItem,
  type LibraryViewProps,
} from "./types";

const INITIAL_VISIBLE_CARDS = 60;
const VISIBLE_CARDS_STEP = 48;
const VIEW_MODE_ORDER: LibraryViewMode[] = ["grid", "card", "list"];

export function LibraryView({
  filters,
  setFilters,
  groupedGames,
  viewMode: controlledViewMode,
  onChangeViewMode,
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
  onInspectMediaPath,
  onPrintBoxArt,
  onMetadataMatched,
  onSplitDuplicateCopy,
  onPersonalDataSaved,
  gamepadTriggerSeq,
  gamepadBackSeq,
  gamepadEnabled = true,
  onDetailOpenChange,
}: LibraryViewProps) {
  const { t, i18n } = useTranslation();
  const { snapshot: localActivity, error: localActivityError } = useLocalActivity();
  const { store: storeFilter, status: statusFilter, search, sortBy } = filters;
  const deferredSearch = useDeferredValue(search);
  const [localViewMode, setLocalViewMode] = useState<LibraryViewMode>("grid");
  const viewMode = controlledViewMode ?? localViewMode;
  const handleChangeViewMode = useCallback(
    (nextMode: LibraryViewMode) => {
      if (nextMode === viewMode) return;
      setLocalViewMode(nextMode);
      onChangeViewMode?.(nextMode);
      triggerFeedback("view_switch", { skipSound: !soundEnabled });
    },
    [viewMode, onChangeViewMode, soundEnabled],
  );
  const [showManualForm, setShowManualForm] = useState(false);
  const [focusedKey, setFocusedKey] = useState<string>("");
  const [heroRotationMode] = useState(getLibraryHeroRotationMode);
  const [detailState, setDetailState] = useState<DisplayGroupItem | null>(null);
  const [fixMatchGame, setFixMatchGame] = useState<UnifiedGameEntry | null>(null);
  const [bulkOpen, setBulkOpen] = useState(false);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const lastCardStepAtRef = useRef(-Infinity);

  const [manualTitle, setManualTitle] = useState("");
  const [manualPath, setManualPath] = useState("");
  const [manualExe, setManualExe] = useState("");
  const [manualVersion, setManualVersion] = useState("");
  const [manualError, setManualError] = useState<string | null>(null);
  const libraryScanProgress = useTaskProgress("scan_library", loading);

  const filtered = useMemo(() => {
    const parsedSearch = parseSearchQuery(deferredSearch);
    const items: DisplayGroupItem[] = [];
    for (const group of groupedGames) {
      if (!matchesPersonalFilters(group, filters)) continue;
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

      if (!matchesLibraryGameFilters(group.copies, parsedSearch, personalGameTitle(group, displayCopy), group)) {
        continue;
      }

      items.push({ group, displayCopy });
    }

    return items.sort((a, b) => compareLibraryItems(a, b, sortBy, storeFilter, localActivity, i18n.language));
  }, [groupedGames, filters, storeFilter, statusFilter, deferredSearch, sortBy, i18n.language, localActivity]);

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
  }, [
    statusFilter,
    storeFilter,
    deferredSearch,
    sortBy,
    filters.personalFavorite,
    filters.personalStatus,
    filters.personalTag,
    filters.personalCollection,
    filters.personalPlatform,
    filters.personalEdition,
    filters.personalMinRating,
    filters.missingInfo,
  ]);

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
    onFocusGame(personalGameTitle(focusedItem.group, g), g.store, g.storeAppId, personalGameCover(focusedItem.group, art));
  }, [focusedItem, onFocusGame]);

  const handleHoverKey = useCallback((k: string) => {
    setFocusedKey((prev) => (prev === k ? prev : k));
  }, []);

  const handleSelectKey = useCallback((k: string) => {
    setFocusedKey((prev) => (prev === k ? prev : k));
  }, []);

  useEffect(() => {
    onDetailOpenChange?.(Boolean(detailState || fixMatchGame || bulkOpen));
  }, [detailState, fixMatchGame, bulkOpen, onDetailOpenChange]);

  useEffect(() => {
    if (
      gamepadTriggerSeq &&
      gamepadTriggerSeq > 0 &&
      focusedItem &&
      !detailState &&
      !fixMatchGame && !bulkOpen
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

  const computeGridColumns = useCallback((): number => {
    if (viewMode === "list") return 1;
    if (gridRef.current && typeof window.getComputedStyle === "function") {
      const template = window.getComputedStyle(gridRef.current).gridTemplateColumns;
      if (template && template !== "none") {
        const tracks = template.trim().split(/\s+/).filter(Boolean);
        if (tracks.length > 0 && tracks.every((tok) => /^\d+(\.\d+)?px$/i.test(tok))) {
          return tracks.length;
        }
      }
    }
    const w = typeof window !== "undefined" ? window.innerWidth : 1280;
    if (viewMode === "card") {
      if (w >= 1280) return 3;
      if (w >= 768) return 2;
      return 1;
    }
    if (w >= 1280) return 6;
    if (w >= 1024) return 5;
    if (w >= 768) return 4;
    if (w >= 640) return 3;
    return 2;
  }, [viewMode]);

  const focusCardAtIndex = useCallback(
    (nextIdx: number) => {
      if (filtered.length === 0) return;
      stopSmoothScroll();
      const now = typeof performance !== "undefined" ? performance.now() : Date.now();
      const rapid = now - lastCardStepAtRef.current < 180;
      lastCardStepAtRef.current = now;
      const clamped = Math.max(0, Math.min(filtered.length - 1, nextIdx));
      if (clamped >= visibleCount) {
        setVisibleCount((prev) => Math.max(prev, clamped + VISIBLE_CARDS_STEP));
      }
      const nextItem = filtered[clamped];
      const nextKey = gameKey(nextItem.displayCopy);
      handleSelectKey(nextKey);
      triggerFeedback("focus_tick", { skipSound: !soundEnabled });

      window.requestAnimationFrame(() => {
        const cards = gridRef.current?.querySelectorAll<HTMLElement>("[data-card-key]");
        if (!cards) return;
        for (const card of cards) {
          if (card.dataset.cardKey === nextKey) {
            if (typeof card.scrollIntoView === "function") {
              try {
                card.scrollIntoView({
                  block: "nearest",
                  inline: "nearest",
                  behavior: rapid ? "auto" : "smooth",
                });
              } catch {
                // jsdom fallback
              }
            }
            const btn = card.querySelector<HTMLButtonElement>("button");
            btn?.focus({ preventScroll: true });
            break;
          }
        }
      });
    },
    [filtered, visibleCount, handleSelectKey, soundEnabled],
  );

  useGamepad(
    (action) => {
      if (action === "scroll_up") {
        scrollActiveScope(-110);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(110);
        return true;
      }

      if (action === "view") {
        const idx = VIEW_MODE_ORDER.indexOf(viewMode);
        const nextMode = VIEW_MODE_ORDER[(idx + 1) % VIEW_MODE_ORDER.length];
        handleChangeViewMode(nextMode);
        return true;
      }

      if (action === "search") {
        const input = searchInputRef.current;
        if (input) {
          input.focus({ preventScroll: true });
          if (typeof input.scrollIntoView === "function") {
            try {
              input.scrollIntoView({ block: "nearest", behavior: "smooth" });
            } catch {
              // ignore
            }
          }
          triggerFeedback("focus_tick", { skipSound: !soundEnabled });
          return true;
        }
        return false;
      }

      const activeEl =
        typeof document !== "undefined" && document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;

      if (action === "cancel") {
        if (showManualForm) {
          setShowManualForm(false);
          triggerFeedback("cancel", { skipSound: !soundEnabled });
          return true;
        }
        if (activeEl && activeEl === searchInputRef.current) {
          activeEl.blur();
          triggerFeedback("cancel", { skipSound: !soundEnabled });
          return true;
        }
        if (search.trim().length > 0) {
          setFilters((prev) => ({ ...prev, search: "" }));
          triggerFeedback("cancel", { skipSound: !soundEnabled });
          return true;
        }
        return false;
      }

      if (showManualForm) {
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          triggerFeedback("focus_tick", { skipSound: !soundEnabled });
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        return false;
      }

      const activeInsideGrid = Boolean(activeEl && gridRef.current?.contains(activeEl));
      const activeIsFilterControl = Boolean(
        activeEl &&
          !activeInsideGrid &&
          activeEl !== document.body &&
          document.querySelector("main")?.contains(activeEl),
      );

      if (activeIsFilterControl) {
        if (action === "left" || action === "right" || action === "up") {
          moveSpatialFocus(action);
          triggerFeedback("focus_tick", { skipSound: !soundEnabled });
          return true;
        }
        if (action === "down") {
          const prevActive = document.activeElement;
          const moved = moveSpatialFocus("down");
          if ((!moved || moved === prevActive) && filtered.length > 0) {
            const idx = Math.max(
              0,
              filtered.findIndex((item) => gameKey(item.displayCopy) === focusedGameKey),
            );
            focusCardAtIndex(idx);
          } else {
            triggerFeedback("focus_tick", { skipSound: !soundEnabled });
          }
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        return false;
      }

      if (filtered.length === 0) {
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          triggerFeedback("focus_tick", { skipSound: !soundEnabled });
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        return false;
      }

      const currentIdx = Math.max(
        0,
        filtered.findIndex((item) => gameKey(item.displayCopy) === focusedGameKey),
      );
      const cols = computeGridColumns();

      if (action === "right") {
        if (currentIdx < filtered.length - 1) {
          focusCardAtIndex(currentIdx + 1);
        } else {
          triggerFeedback("boundary_bump", { skipSound: !soundEnabled });
        }
        return true;
      }
      if (action === "left") {
        if (currentIdx > 0) {
          focusCardAtIndex(currentIdx - 1);
        } else {
          triggerFeedback("boundary_bump", { skipSound: !soundEnabled });
        }
        return true;
      }
      if (action === "down") {
        if (currentIdx + cols < filtered.length) {
          focusCardAtIndex(currentIdx + cols);
        } else if (currentIdx < filtered.length - 1) {
          focusCardAtIndex(filtered.length - 1);
        } else {
          triggerFeedback("boundary_bump", { skipSound: !soundEnabled });
        }
        return true;
      }
      if (action === "up") {
        if (currentIdx - cols >= 0) {
          focusCardAtIndex(currentIdx - cols);
        } else {
          const moved = moveSpatialFocus("up");
          if (!moved) {
            searchInputRef.current?.focus({ preventScroll: true });
          }
          triggerFeedback("focus_tick", { skipSound: !soundEnabled });
        }
        return true;
      }
      if (action === "confirm" && focusedItem) {
        setDetailState(focusedItem);
        triggerFeedback("confirm", { skipSound: !soundEnabled });
        return true;
      }

      return false;
    },
    {
      priority: 50,
      enabled: gamepadEnabled && !detailState && !fixMatchGame && !bulkOpen,
    },
  );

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
      if (isTyping || filtered.length === 0 || detailState || fixMatchGame || bulkOpen) return;

      const idx = Math.max(
        0,
        filtered.findIndex((item) => gameKey(item.displayCopy) === focusedGameKey),
      );
      if (e.key === "ArrowRight") {
        e.preventDefault();
        const next = filtered[(idx + 1) % filtered.length];
        handleSelectKey(gameKey(next.displayCopy));
        triggerFeedback("focus_tick", { skipSound: !soundEnabled, skipRumble: true });
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        const prev = filtered[(idx - 1 + filtered.length) % filtered.length];
        handleSelectKey(gameKey(prev.displayCopy));
        triggerFeedback("focus_tick", { skipSound: !soundEnabled, skipRumble: true });
      } else if (
        e.key === "Enter" &&
        focusedItem &&
        !target?.closest("button, a, input, textarea, select")
      ) {
        e.preventDefault();
        setDetailState(focusedItem);
        triggerFeedback("confirm", { skipSound: !soundEnabled, skipRumble: true });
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
    bulkOpen,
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
    <div data-cs-part="library-root" className="space-y-5">
      <ThemeComponentHost slot="library_header" />
      {/* Artwork-First Hero Stage */}
      {heroItem && (
        <LibraryHeroBanner
          group={heroItem.group}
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
        onChangeStatusFilter={(status) => setFilters((prev) => ({ ...prev, status }))}
        storeFilter={storeFilter}
        onChangeStoreFilter={(store) => setFilters((prev) => ({ ...prev, store }))}
        search={search}
        onChangeSearch={(search) => setFilters((prev) => ({ ...prev, search }))}
        searchInputRef={searchInputRef}
        sortBy={sortBy}
        onToggleSort={() =>
          setFilters((prev) => ({ ...prev, sortBy: nextLibrarySort(prev.sortBy) }))
        }
        viewMode={viewMode}
        onChangeViewMode={handleChangeViewMode}
        onToggleManualForm={() => setShowManualForm((v) => !v)}
        onOpenArchiveDrawer={onOpenArchiveDrawer}
        metadataSyncing={metadataSyncing}
        onSyncMetadata={onSyncMetadata}
        loading={loading}
        onRefresh={onRefresh}
        secondaryRow={
          <PersonalLibraryFilters
            filters={filters}
            setFilters={setFilters}
            bulkAction={
              <button
                type="button"
                data-cs-part="library-bulk-btn"
                disabled={filtered.length === 0}
                onClick={() => setBulkOpen(true)}
                className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 text-xs font-semibold text-zinc-200 transition-colors hover:border-amber-400 hover:text-white disabled:opacity-50"
              >
                <ListChecks className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                <span>{t("personalGame.bulk.title")}</span>
              </button>
            }
          />
        }
      />
      {localActivityError && <p role="alert" className="text-xs text-amber-300">{t("localActivity.error")}: {localActivityError}</p>}
      {bulkOpen && <BulkPersonalEditor groups={filtered.map((item) => item.group)} onSaved={onPersonalDataSaved} onClose={() => setBulkOpen(false)} />}

      {showManualForm && (
        <form
          onSubmit={handleAddManual}
          className="grid gap-3 rounded-md border border-amber-500/35 bg-[color:var(--surface-panel)] p-4 sm:grid-cols-2"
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
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualPathLabel")}</span>
            <input
              required
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualExeLabel")}</span>
            <input
              value={manualExe}
              onChange={(e) => setManualExe(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white"
            />
          </label>
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.library.manualVersionLabel")}</span>
            <input
              value={manualVersion}
              onChange={(e) => setManualVersion(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white"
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
          className="mx-auto flex max-w-xl flex-col items-center justify-center gap-3 rounded-md border border-dashed border-white/15 bg-[color:var(--surface-panel)] p-10 text-center text-sm text-zinc-300"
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
        <div className="rounded-md border border-dashed border-white/15 bg-[color:var(--surface-panel)] p-10 text-center">
          <p className="text-sm font-semibold text-white">
            {t("views.library.emptyTitle")}
          </p>
          <p className="mt-1 text-xs text-zinc-400">
            {t("views.library.emptyDescription")}
          </p>
        </div>
      ) : (
        <>
          <div
            ref={gridRef}
            data-cs-part="library-grid"
            data-library-view-mode={viewMode}
            className={
              viewMode === "list"
                ? "flex flex-col gap-1.5"
                : viewMode === "card"
                  ? "grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3"
                  : visibleItems.length <= 3
                    ? "grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-[repeat(auto-fill,minmax(210px,240px))]"
                    : "grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6"
            }
          >
            {visibleItems.map((item) => {
              const k = gameKey(item.displayCopy);
              const itemKey = `${item.group.groupId}:${k}`;
              if (viewMode === "list") {
                return (
                  <GameListRow
                    key={itemKey}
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
              }
              if (viewMode === "card") {
                return (
                  <GameShowcaseCard
                    key={itemKey}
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
                    onPrintBoxArt={onPrintBoxArt}
                  />
                );
              }
              return (
                <GamePosterCard
                  key={itemKey}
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
            {viewMode === "grid" &&
              visibleItems.length > 0 &&
              visibleItems.length <= 3 &&
              !search.trim() &&
              statusFilter === "all" &&
              storeFilter === "all" && (
                <div
                  data-testid="library-sparse-helper"
                  className="col-span-full flex flex-col justify-between gap-4 rounded-md border border-dashed border-white/15 bg-[color:var(--surface-panel)]/70 p-5 sm:flex-row sm:items-center lg:col-span-2 lg:flex-col lg:items-start lg:justify-center"
                >
                  <div className="space-y-1.5">
                    <p className="font-mono text-[11px] font-bold uppercase tracking-wider text-amber-300">
                      {t("views.library.sparseHelper.kicker")}
                    </p>
                    <p className="text-sm font-semibold text-white">
                      {t("views.library.sparseHelper.title")}
                    </p>
                    <p className="max-w-md text-xs leading-relaxed text-zinc-300">
                      {t("views.library.sparseHelper.body")}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      onClick={onOpenAccountsSettings}
                      className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950"
                    >
                      <Link2 className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("views.library.sparseHelper.linkAccounts")}
                    </button>
                    <button
                      type="button"
                      onClick={() => setShowManualForm(true)}
                      className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
                    >
                      <FolderPlus className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                      {t("views.library.addManualButton")}
                    </button>
                  </div>
                </div>
              )}
          </div>
          {remainingCount > 0 && (
            <div ref={loadMoreSentinelRef} className="mt-4 flex justify-center">
              <button
                type="button"
                onClick={() => setVisibleCount((prev) => prev + VISIBLE_CARDS_STEP)}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-4 py-2 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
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
          onInspectArchivePath={onInspectMediaPath}
          onPrintBoxArt={onPrintBoxArt}
          onFixMatch={(g) => setFixMatchGame(g)}
          onSplitCopy={onSplitDuplicateCopy}
          onPersonalDataSaved={onPersonalDataSaved}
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
      <ThemeComponentHost slot="library_footer" />
    </div>
  );
}
