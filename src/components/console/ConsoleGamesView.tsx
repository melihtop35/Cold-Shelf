import {
  Cloud,
  Disc3,
  Film,
  HardDrive,
  HardDriveDownload,
  Keyboard,
  LayoutGrid,
  ListChecks,
  Play,
  SlidersHorizontal,
  Sparkles,
  X,
} from "lucide-react";
import { memo, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { useConsoleSlideshow, type ConsoleSlideItem } from "../../hooks/useConsoleSlideshow";
import { useGamepad } from "../../hooks/useGamepad";
import { useLocalActivity } from "../../hooks/useLocalActivity";
import {
  formatBytes,
  mergeGroupMetadata,
  openGameInStore,
  readLocalImageDataUrl,
  type ConsoleViewMode,
  type ControllerGlyphStyle,
  type GroupedGameEntry,
  type PersonalGameCopy,
  type StoreHandoff,
  type StoreKind,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { getCachedAmbientPalette } from "../../utils/ambientPalette";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import {
  activateFocusedElement,
  moveSpatialFocus,
  scrollActiveScope,
  setRightStickHorizontalTarget,
  stopSmoothScroll,
} from "../../utils/gamepadSpatialNav";
import { triggerFeedback } from "../../utils/haptics";
import { localizeMediaLabel } from "../../utils/i18nFormat";
import { matchesLibraryGameFilters, parseSearchQuery } from "../../utils/searchFilters";
import { matchesPersonalFilters, personalGameCover, personalGameDescription, personalGameHero, personalGameTitle } from "../../utils/personalFilters";
import { compareLibraryItems, nextLibrarySort } from "../../utils/localActivity";
import type { DisplayGroupItem, LibraryFilters, StatusFilter } from "../library/types";
import { BulkPersonalEditor } from "../library/BulkPersonalEditor";
import { GameArtworkFallback } from "../GameArtworkFallback";
import { StoreIcon } from "../StoreIcon";
import { ConsoleGameSheet } from "./ConsoleGameSheet";
import { ConsoleKeyboardModal } from "./ConsoleKeyboardModal";
import { ConsolePersonalFilters } from "./ConsolePersonalFilters";
import { GamepadGlyph } from "./GamepadGlyph";
import {
  CONSOLE_STORE_NOTICE_KEYS,
  getConsoleStoreActionLabelKey,
} from "./consoleStoreAction";

interface ConsoleGamesViewProps {
  groupedGames: GroupedGameEntry[];
  filters: LibraryFilters;
  setFilters: React.Dispatch<React.SetStateAction<LibraryFilters>>;
  viewMode: ConsoleViewMode;
  onChangeViewMode: (mode: ConsoleViewMode) => void;
  dynamicAmbientLighting: boolean;
  loading: boolean;
  gamepadEnabled: boolean;
  glyphStyle?: ControllerGlyphStyle;
  controllerFamily?: ControllerFamily;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRestoreArchivePath: (path: string) => void;
  onPersonalDataSaved: (copies: PersonalGameCopy[]) => void;
  onOverlayChange?: (open: boolean) => void;
}

const STATUS_TABS: StatusFilter[] = ["all", "installed", "shelf", "cloud"];
const CONSOLE_VIEW_ORDER: ConsoleViewMode[] = ["slider", "grid"];
const INITIAL_CONSOLE_VISIBLE = 60;
const CONSOLE_VISIBLE_STEP = 48;
const STORE_DISPLAY_ORDER: StoreKind[] = [
  "steam",
  "gog",
  "epic",
  "xbox",
  "playstation",
  "ea",
  "ubisoft",
  "amazon",
  "manual",
];

function itemKey(entry: UnifiedGameEntry): string {
  return `${entry.store}:${entry.storeAppId}:${entry.installPath ?? "cloud"}`;
}

const visibilityCallbacks = new WeakMap<Element, () => void>();
let visibilityObserver: IntersectionObserver | null = null;

function useNearViewport() {
  const ref = useRef<HTMLElement | null>(null);
  const [visible, setVisible] = useState(() => typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const node = ref.current;
    if (visible || !node || typeof IntersectionObserver === "undefined") return;
    visibilityObserver ??= new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) visibilityCallbacks.get(entry.target)?.();
      }
    }, { rootMargin: "240px" });
    const observer = visibilityObserver;
    visibilityCallbacks.set(node, () => {
      setVisible(true);
      observer.unobserve(node);
      visibilityCallbacks.delete(node);
    });
    observer.observe(node);
    return () => {
      observer.unobserve(node);
      visibilityCallbacks.delete(node);
    };
  }, [visible]);
  return { ref, visible };
}

function SlideImage({
  slide,
  alt,
  className,
}: {
  slide: ConsoleSlideItem;
  alt: string;
  className?: string;
}) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    setSrc(null);
    if (slide.localPath) {
      void readLocalImageDataUrl(slide.localPath).then((url) => {
        if (!cancelled) setSrc(url);
      }).catch((error: unknown) => console.error("Failed to read console screenshot", error));
    }
    return () => { cancelled = true; };
  }, [slide.localPath]);
  if (!src) return null;
  return <img key={src} src={src} alt={alt} decoding="async" className={className} />;
}

export function ConsoleGamesView({
  groupedGames,
  filters,
  setFilters,
  viewMode,
  onChangeViewMode,
  dynamicAmbientLighting,
  loading,
  gamepadEnabled,
  glyphStyle = "auto",
  controllerFamily = "xbox",
  onFocusGame,
  onRestoreArchivePath,
  onPersonalDataSaved,
  onOverlayChange,
}: ConsoleGamesViewProps) {
  const { t, i18n } = useTranslation();
  const { snapshot: localActivity, error: localActivityError } = useLocalActivity();
  const { status: statusFilter, store: storeFilter, search, sortBy } = filters;
  const deferredSearch = useDeferredValue(search);
  const [focusedKey, setFocusedKey] = useState("");
  const [detailItem, setDetailItem] = useState<DisplayGroupItem | null>(null);
  const [bulkOpen, setBulkOpen] = useState(false);
  const [keyboardOpen, setKeyboardOpen] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [handoffNotice, setHandoffNotice] = useState<string | null>(null);

  const searchTriggerRef = useRef<HTMLButtonElement | null>(null);
  const browserRef = useRef<HTMLDivElement | null>(null);
  const stageActionsRef = useRef<HTMLDivElement | null>(null);
  const personalFiltersRef = useRef<HTMLDivElement | null>(null);
  const lastFocusStepAtRef = useRef(-Infinity);
  const pendingFocusFrameRef = useRef(0);
  const focusedKeyRef = useRef("");

  useEffect(() => {
    onOverlayChange?.(Boolean(detailItem || keyboardOpen || bulkOpen));
  }, [detailItem, keyboardOpen, bulkOpen, onOverlayChange]);

  const availableStores = useMemo(() => {
    const counts = new Map<StoreKind, number>();
    for (const group of groupedGames) {
      const groupStores = new Set(group.copies.map((c) => c.store));
      for (const store of groupStores) {
        counts.set(store, (counts.get(store) ?? 0) + 1);
      }
    }
    return STORE_DISPLAY_ORDER.filter((store) => (counts.get(store) ?? 0) > 0).map((store) => ({
      store,
      count: counts.get(store) ?? 0,
    }));
  }, [groupedGames]);

  const filtered = useMemo<DisplayGroupItem[]>(() => {
    const parsed = parseSearchQuery(deferredSearch);
    const list: DisplayGroupItem[] = [];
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
          if (
            statusFilter === "cloud" &&
            (displayCopy.status.installed ||
              displayCopy.status.archivedOnShelf ||
              (!displayCopy.status.ownedCloudOnly && !displayCopy.gamePassCatalog))
          ) {
            continue;
          }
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

      if (!matchesLibraryGameFilters(group.copies, parsed, personalGameTitle(group, displayCopy), group)) continue;
      list.push({ group, displayCopy });
    }
    return list.sort((a, b) => compareLibraryItems(a, b, sortBy, storeFilter, localActivity, i18n.language));
  }, [groupedGames, filters, statusFilter, storeFilter, deferredSearch, sortBy, i18n.language, localActivity]);

  const [visibleCount, setVisibleCount] = useState(INITIAL_CONSOLE_VISIBLE);
  const loadMoreSentinelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setVisibleCount(INITIAL_CONSOLE_VISIBLE);
  }, [
    viewMode,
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
          setVisibleCount((prev) => prev + CONSOLE_VISIBLE_STEP);
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [remainingCount, visibleItems.length]);

  useEffect(() => {
    if (gamepadEnabled && viewMode === "slider" && !detailItem && !keyboardOpen && !bulkOpen) {
      setRightStickHorizontalTarget(browserRef.current);
      return () => setRightStickHorizontalTarget(null);
    }
  }, [gamepadEnabled, viewMode, detailItem, keyboardOpen, bulkOpen, filtered.length]);

  const focusedItem = useMemo(
    () =>
      filtered.find((item) => itemKey(item.displayCopy) === focusedKey) ??
      filtered[0] ??
      null,
    [filtered, focusedKey],
  );
  const focusedGame = focusedItem?.displayCopy ?? null;
  const focusedTitle = focusedItem ? personalGameTitle(focusedItem.group, focusedItem.displayCopy) : "";
  const focusedKeyActive = focusedGame ? itemKey(focusedGame) : "";
  const focusedMeta = useMemo(
    () => focusedItem ? mergeGroupMetadata(focusedItem.displayCopy, focusedItem.group.copies) : null,
    [focusedItem],
  );
  const focusedDescription = focusedItem ? personalGameDescription(focusedItem.group, focusedMeta?.description) : null;
  focusedKeyRef.current = focusedKeyActive;

  useEffect(() => () => {
    if (pendingFocusFrameRef.current) window.cancelAnimationFrame(pendingFocusFrameRef.current);
  }, []);

  useEffect(() => {
    if (!focusedItem) return;
    const g = focusedItem.displayCopy;
    const art = personalGameCover(focusedItem.group, focusedMeta?.coverPath ?? focusedMeta?.heroPath ?? focusedMeta?.iconPath);
    onFocusGame(personalGameTitle(focusedItem.group, g), g.store, g.storeAppId, art);
  }, [focusedItem, focusedMeta, onFocusGame]);

  const slideshow = useConsoleSlideshow(
    focusedGame,
    focusedMeta,
    viewMode === "slider" && !detailItem && !keyboardOpen && !bulkOpen,
  );
  const activeSlide = slideshow.slides[slideshow.activeIndex] ?? null;

  const gridBackdropUrl = useCachedImageDataUrl(focusedItem
    ? personalGameHero(focusedItem.group, focusedMeta?.heroPath ?? personalGameCover(focusedItem.group, focusedMeta?.coverPath))
    : null);
  const focusedLogoUrl = useCachedImageDataUrl(focusedMeta?.logoPath);

  const runPrimaryPlayAction = useCallback(
    async (item: DisplayGroupItem) => {
      const game = item.displayCopy;
      const firstShelf = game.shelfArchives[0];
      if (!game.status.installed && firstShelf) {
        triggerFeedback("confirm");
        onRestoreArchivePath(firstShelf.archivePath);
        return;
      }
      setLaunching(true);
      setHandoffNotice(null);
      try {
        const res: StoreHandoff = await openGameInStore(
          game.store,
          game.storeAppId,
          game.status.installed,
          game.installPath,
          game.executableRelPath ?? null,
        );
        triggerFeedback("confirm");
        setHandoffNotice(
          t(
            res === "requested"
              ? "gameDetail.storeHandoffNotice"
              : CONSOLE_STORE_NOTICE_KEYS[res],
          ),
        );
      } catch (err) {
        triggerFeedback("warning");
        setHandoffNotice(err instanceof Error ? err.message : String(err));
      } finally {
        setLaunching(false);
      }
    },
    [onRestoreArchivePath, t],
  );

  const handleTileFocus = useCallback((key: string) => {
    focusedKeyRef.current = key;
    setFocusedKey(key);
  }, []);
  const handleTileHover = useCallback((key: string) => {
    if (performance.now() - lastFocusStepAtRef.current >= 250) handleTileFocus(key);
  }, [handleTileFocus]);
  const handleTileActivate = useCallback((item: DisplayGroupItem) => {
    void runPrimaryPlayAction(item);
  }, [runPrimaryPlayAction]);

  const computeCols = useCallback(() => {
    if (viewMode === "slider") return filtered.length || 1;
    if (browserRef.current && typeof window.getComputedStyle === "function") {
      const tpl = window.getComputedStyle(browserRef.current).gridTemplateColumns;
      if (tpl && tpl !== "none") {
        const tracks = tpl.trim().split(/\s+/).filter(Boolean);
        if (tracks.length > 0 && tracks.every((tok) => /^\d+(\.\d+)?px$/i.test(tok))) {
          return tracks.length;
        }
      }
    }
    const w = typeof window !== "undefined" ? window.innerWidth : 1280;
    return w >= 1280 ? 5 : w >= 1024 ? 4 : w >= 640 ? 3 : 2;
  }, [filtered.length, viewMode]);

  const focusItemAtIndex = useCallback(
    (idx: number, instant = false) => {
      if (filtered.length === 0) return;
      stopSmoothScroll();
      const now = typeof performance !== "undefined" ? performance.now() : Date.now();
      const rapid = now - lastFocusStepAtRef.current < 180;
      lastFocusStepAtRef.current = now;
      const clamped = Math.max(0, Math.min(filtered.length - 1, idx));
      if (clamped >= visibleCount) {
        setVisibleCount((prev) => Math.max(prev, clamped + CONSOLE_VISIBLE_STEP));
      }
      const next = filtered[clamped];
      const nextK = itemKey(next.displayCopy);
      focusedKeyRef.current = nextK;
      setFocusedKey(nextK);
      setHandoffNotice(null);
      triggerFeedback("focus_tick");

      if (pendingFocusFrameRef.current) window.cancelAnimationFrame(pendingFocusFrameRef.current);
      pendingFocusFrameRef.current = window.requestAnimationFrame(() => {
        pendingFocusFrameRef.current = 0;
        if (focusedKeyRef.current !== nextK) return;
        const cards = browserRef.current?.querySelectorAll<HTMLElement>("[data-console-card-key]");
        if (!cards) return;
        for (const el of cards) {
          if (el.dataset.consoleCardKey === nextK) {
            if (typeof el.scrollIntoView === "function") {
              try {
                el.scrollIntoView({
                  block: "nearest",
                  inline: viewMode === "slider" ? "center" : "nearest",
                  behavior: rapid || instant ? "auto" : "smooth",
                });
              } catch {
                // jsdom fallback
              }
            }
            const btn = el.querySelector<HTMLButtonElement>("button");
            btn?.focus({ preventScroll: true });
            break;
          }
        }
      });
    },
    [filtered, viewMode, visibleCount],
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
        const idx = CONSOLE_VIEW_ORDER.indexOf(viewMode);
        const next = CONSOLE_VIEW_ORDER[(idx + 1) % CONSOLE_VIEW_ORDER.length];
        onChangeViewMode(next);
        triggerFeedback("view_switch");
        return true;
      }
      if (action === "lt" || action === "rt") {
        const idx = STATUS_TABS.indexOf(statusFilter);
        const delta = action === "lt" ? -1 : 1;
        const next = STATUS_TABS[(idx + delta + STATUS_TABS.length) % STATUS_TABS.length];
        setFilters((prev) => ({ ...prev, status: next }));
        triggerFeedback("tab_switch");
        return true;
      }
      if (action === "search") {
        setKeyboardOpen(true);
        triggerFeedback("confirm");
        return true;
      }

      // D-Pad drives dedicated console shortcuts (Left Stick is reserved for browsing games).
      if (action === "dpad_left" || action === "dpad_right") {
        const order: Array<"all" | StoreKind> = ["all", ...availableStores.map((s) => s.store)];
        const idx = Math.max(0, order.indexOf(storeFilter));
        const delta = action === "dpad_left" ? -1 : 1;
        const next = order[(idx + delta + order.length) % order.length];
        setFilters((prev) => ({ ...prev, store: next }));
        triggerFeedback("tab_switch");
        return true;
      }
      if (action === "dpad_up") {
        setFilters((prev) => ({ ...prev, sortBy: nextLibrarySort(prev.sortBy) }));
        triggerFeedback("view_switch");
        return true;
      }
      if (action === "dpad_down_repeat") return true;
      if (action === "dpad_down") {
        if (filtered.length > 0) {
          const firstCard = browserRef.current?.querySelector<HTMLElement>("[data-console-card-key]");
          const rect = firstCard?.getBoundingClientRect();
          const firstVisible = !rect || (rect.width === 0 && rect.height === 0) ||
            (rect.bottom > 0 && rect.top < window.innerHeight);
          const atStart = focusedKeyRef.current === itemKey(filtered[0].displayCopy) &&
            firstVisible && (viewMode !== "slider" || (browserRef.current?.scrollLeft ?? 0) <= 1);
          focusItemAtIndex(atStart ? filtered.length - 1 : 0, true);
        } else {
          triggerFeedback("boundary_bump");
        }
        return true;
      }

      const activeEl =
        typeof document !== "undefined" && document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
      if (activeEl && personalFiltersRef.current?.contains(activeEl)) {
        if (action === "left" || action === "right") {
          const moved = moveSpatialFocus(action, personalFiltersRef.current);
          triggerFeedback(moved ? "focus_tick" : "boundary_bump");
          return true;
        }
        if (action === "confirm") return activateFocusedElement(personalFiltersRef.current);
        if (action === "down" || action === "cancel") {
          if (filtered.length > 0) focusItemAtIndex(0);
          else triggerFeedback("boundary_bump");
          return true;
        }
        if (action === "up") {
          triggerFeedback("boundary_bump");
          return true;
        }
      }

      if (action === "cancel") {
        if (search.trim().length > 0) {
          setFilters((prev) => ({ ...prev, search: "" }));
          triggerFeedback("cancel");
          return true;
        }
        if (storeFilter !== "all") {
          setFilters((prev) => ({ ...prev, store: "all" }));
          triggerFeedback("cancel");
          return true;
        }
        return false;
      }

      if (action === "secondary" && focusedItem) {
        setDetailItem(focusedItem);
        triggerFeedback("confirm");
        return true;
      }

      const curIdx = Math.max(
        0,
        filtered.findIndex((item) => itemKey(item.displayCopy) === focusedKeyRef.current),
      );

      if (
        activeEl && browserRef.current?.contains(activeEl) &&
        (action === "left" || action === "right" || action === "up" || action === "down")
      ) {
        const card = activeEl.closest<HTMLElement>("[data-console-card-key]");
        const rect = card?.getBoundingClientRect();
        if (rect && (rect.width > 0 || rect.height > 0) &&
          (rect.bottom <= 0 || rect.top >= window.innerHeight ||
            rect.right <= 0 || rect.left >= window.innerWidth)) {
          let closestKey: string | undefined;
          let closestDistance = Infinity;
          for (const candidate of browserRef.current.querySelectorAll<HTMLElement>("[data-console-card-key]")) {
            const r = candidate.getBoundingClientRect();
            if (r.bottom <= 0 || r.top >= window.innerHeight || r.right <= 0 || r.left >= window.innerWidth) continue;
            const distance = Math.abs(r.top + r.height / 2 - window.innerHeight / 2)
              + Math.abs(r.left + r.width / 2 - window.innerWidth / 2);
            if (distance < closestDistance) {
              closestDistance = distance;
              closestKey = candidate.dataset.consoleCardKey;
            }
          }
          const visibleIndex = filtered.findIndex((item) => itemKey(item.displayCopy) === closestKey);
          if (visibleIndex >= 0) {
            focusItemAtIndex(visibleIndex);
            return true;
          }
        }
      }

      if (activeEl && stageActionsRef.current?.contains(activeEl)) {
        if (viewMode === "slider" && action === "up") {
          focusItemAtIndex(curIdx);
          return true;
        }
        if (action === "left" || action === "right" || action === "up" || action === "down") {
          const moved = moveSpatialFocus(action);
          triggerFeedback(moved ? "focus_tick" : "boundary_bump");
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        return false;
      }

      if (filtered.length === 0) {
        if (action === "up") {
          personalFiltersRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
          return true;
        }
        if (action === "down" || action === "left" || action === "right") {
          triggerFeedback("boundary_bump");
          return true;
        }
        return false;
      }

      // Left Stick never lands on filter/status chrome: any stray focus returns to games.
      if (
        (action === "left" || action === "right" || action === "up" || action === "down") &&
        activeEl &&
        activeEl !== document.body &&
        !browserRef.current?.contains(activeEl) &&
        !stageActionsRef.current?.contains(activeEl)
      ) {
        focusItemAtIndex(curIdx);
        return true;
      }

      if (viewMode === "slider") {
        if (action === "right") {
          if (curIdx < filtered.length - 1) {
            focusItemAtIndex(curIdx + 1);
          } else {
            triggerFeedback("boundary_bump");
          }
          return true;
        }
        if (action === "left") {
          if (curIdx > 0) {
            focusItemAtIndex(curIdx - 1);
          } else {
            triggerFeedback("boundary_bump");
          }
          return true;
        }
        if (action === "down") {
          const firstCta = stageActionsRef.current?.querySelector<HTMLButtonElement>("button:not(:disabled)");
          if (firstCta) {
            firstCta.focus({ preventScroll: true });
            triggerFeedback("focus_tick");
          } else {
            moveSpatialFocus("down");
            triggerFeedback("focus_tick");
          }
          return true;
        }
        if (action === "up") {
          personalFiltersRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
          triggerFeedback("focus_tick");
          return true;
        }
        if (action === "confirm" && focusedItem) {
          void runPrimaryPlayAction(focusedItem);
          return true;
        }
        return false;
      }

      const cols = computeCols();

      if (action === "right") {
        if (curIdx < filtered.length - 1) {
          focusItemAtIndex(curIdx + 1);
        } else {
          triggerFeedback("boundary_bump");
        }
        return true;
      }
      if (action === "left") {
        if (curIdx > 0) {
          focusItemAtIndex(curIdx - 1);
        } else {
          triggerFeedback("boundary_bump");
        }
        return true;
      }
      if (action === "down") {
        if (curIdx + cols < filtered.length) {
          focusItemAtIndex(curIdx + cols);
        } else if (curIdx < filtered.length - 1) {
          focusItemAtIndex(filtered.length - 1);
        } else {
          triggerFeedback("boundary_bump");
        }
        return true;
      }
      if (action === "up") {
        if (curIdx - cols >= 0) {
          focusItemAtIndex(curIdx - cols);
        } else {
          personalFiltersRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
          triggerFeedback("focus_tick");
        }
        return true;
      }
      if (action === "confirm" && focusedItem) {
        void runPrimaryPlayAction(focusedItem);
        return true;
      }

      return false;
    },
    { priority: 60, enabled: gamepadEnabled && !detailItem && !keyboardOpen && !bulkOpen },
  );

  const focusedFirstShelf = focusedGame?.shelfArchives[0] ?? null;

  const renderPrimaryActions = () =>
    focusedItem &&
    focusedGame && (
      <div ref={stageActionsRef} className="flex flex-wrap items-center gap-3">
        {focusedGame.status.installed ? (
          <button
            type="button"
            disabled={launching}
            onClick={() => void runPrimaryPlayAction(focusedItem)}
            className="console-chamfer-sm inline-flex items-center gap-2.5 bg-emerald-500 px-5 py-2.5 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-emerald-400 disabled:opacity-60"
          >
            <GamepadGlyph
              button="confirm"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              size={16}
            />
            <Play className="h-4 w-4 fill-current" aria-hidden="true" />
            <span>
              {launching
                ? t("gameDetail.openingStore")
                : t(getConsoleStoreActionLabelKey(focusedGame.store, true))}
            </span>
          </button>
        ) : focusedFirstShelf ? (
          <button
            type="button"
            onClick={() => {
              triggerFeedback("confirm");
              onRestoreArchivePath(focusedFirstShelf.archivePath);
            }}
            className="console-chamfer-sm inline-flex items-center gap-2.5 bg-amber-500 px-5 py-2.5 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-amber-400"
          >
            <GamepadGlyph
              button="confirm"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              size={16}
            />
            <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
            <span>{t("console.actions.installFromArchive")}</span>
          </button>
        ) : (
          <button
            type="button"
            disabled={launching}
            onClick={() => void runPrimaryPlayAction(focusedItem)}
            className="console-chamfer-sm inline-flex items-center gap-2.5 bg-sky-400 px-5 py-2.5 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-sky-300 disabled:opacity-60"
          >
            <GamepadGlyph
              button="confirm"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              size={16}
            />
            <StoreIcon store={focusedGame.store} size={16} />
            <span>
              {launching
                ? t("gameDetail.openingStore")
                : t(getConsoleStoreActionLabelKey(focusedGame.store, false))}
            </span>
          </button>
        )}

        <button
          type="button"
          onClick={() => {
            triggerFeedback("confirm");
            setDetailItem(focusedItem);
          }}
          className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[#151822] px-4 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-200 hover:border-amber-400 hover:text-white"
        >
          <GamepadGlyph
            button="secondary"
            glyphStyle={glyphStyle}
            detectedFamily={controllerFamily}
            size={16}
          />
          <SlidersHorizontal className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
          <span>{t("console.actions.detailsAndCopies")}</span>
        </button>
      </div>
    );

  const renderFocusBadges = () =>
    focusedGame && (
      <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider">
        <span className="inline-flex items-center gap-1.5 rounded-xs border border-amber-500/45 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
          <StoreIcon store={focusedGame.store} size={13} />
          {t(`stores.${focusedGame.store}`)}
        </span>
        {focusedGame.status.installed ? (
          <span className="inline-flex items-center gap-1 rounded-xs border border-emerald-500/45 bg-emerald-500/15 px-2 py-0.5 font-bold text-emerald-300">
            <HardDrive className="h-3 w-3" aria-hidden="true" />
            {t("console.status.readyToPlay")}
          </span>
        ) : focusedFirstShelf ? (
          <span className="inline-flex items-center gap-1 rounded-xs border border-amber-500/45 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
            <Disc3 className="h-3 w-3" aria-hidden="true" />
            {t("console.status.plugAndInstall", {
              media: localizeMediaLabel(t, focusedFirstShelf.mediaLabel),
            })}
          </span>
        ) : (
          <span className="inline-flex items-center gap-1 rounded-xs border border-sky-400/35 bg-sky-500/15 px-2 py-0.5 font-semibold text-sky-200">
            <Cloud className="h-3 w-3" aria-hidden="true" />
            {t("views.library.statusBadges.notInstalled")}
          </span>
        )}
        {focusedMeta?.releaseYear && (
          <span className="text-zinc-300">{focusedMeta.releaseYear}</span>
        )}
        {focusedMeta?.developer && (
          <span className="text-zinc-400">· {focusedMeta.developer}</span>
        )}
        {focusedGame.sizeBytes > 0 && (
          <span className="text-emerald-400">· {formatBytes(focusedGame.sizeBytes)}</span>
        )}
      </div>
    );

  return (
    <div className="relative flex flex-1 flex-col space-y-3">
      {localActivityError && <p role="alert" className="relative z-10 text-xs text-amber-300">{t("localActivity.error")}: {localActivityError}</p>}
      {/* Live Crossfading Backdrop Layer (Slideshow-powered in Slider Mode) */}
      {viewMode === "slider" && activeSlide ? (
        <div
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-0 overflow-hidden"
        >
          <SlideImage
            slide={activeSlide}
            alt=""
            className="console-backdrop-img console-slide-kenburns h-full w-full object-cover opacity-35 blur-[1px]"
          />
          <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_72%_24%,transparent_0%,color-mix(in_srgb,var(--console-bg)_78%,transparent)_68%,var(--console-bg)_100%),linear-gradient(180deg,color-mix(in_srgb,var(--console-bg)_70%,transparent)_0%,color-mix(in_srgb,var(--console-bg)_42%,transparent)_36%,var(--console-bg)_88%)]" />
        </div>
      ) : (
        gridBackdropUrl && (
          <div
            aria-hidden="true"
            className="pointer-events-none fixed inset-0 z-0 overflow-hidden"
          >
            <img
              key={gridBackdropUrl}
              src={gridBackdropUrl}
              alt=""
              className="console-backdrop-img h-full w-full scale-105 object-cover opacity-20 blur-[2px]"
            />
            <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_75%_20%,transparent_0%,var(--console-bg)_75%),linear-gradient(180deg,color-mix(in_srgb,var(--console-bg)_55%,transparent)_0%,var(--console-bg)_82%)]" />
          </div>
        )
      )}

      {/* Grid Mode Top Stage Banner */}
      {viewMode === "grid" && focusedItem && focusedGame && (
        <section
          aria-label={focusedTitle}
          className="console-chamfer relative z-10 overflow-hidden border border-white/[0.1] bg-[#0E1017]/90 p-5 backdrop-blur-sm md:p-6"
        >
          <div className="flex flex-col justify-between gap-5 lg:flex-row lg:items-end">
            <div className="max-w-3xl space-y-2.5">
              {renderFocusBadges()}
              {focusedLogoUrl && focusedTitle === focusedGame.title ? (
                <img
                  src={focusedLogoUrl}
                  alt={focusedTitle}
                  className="max-h-16 max-w-sm object-contain"
                />
              ) : (
                <h2 className="text-2xl font-black tracking-tight text-white md:text-3xl">
                  {focusedTitle}
                </h2>
              )}
              <p className="line-clamp-2 max-w-2xl text-sm leading-relaxed text-zinc-300">
                {focusedDescription || t("views.library.noHeroDescription")}
              </p>
            </div>
            {renderPrimaryActions()}
          </div>
          {handoffNotice && (
            <p className="mt-4 rounded-sm border border-emerald-500/35 bg-emerald-500/12 px-3 py-2 text-xs text-emerald-200">
              {handoffNotice}
            </p>
          )}
        </section>
      )}

      {/* Console Filter Bar (LT/RT Status Tabs + Mini Store Filter + On-Screen Keyboard Search + 2-View Switcher) */}
      <div
        data-gamepad-skip="true"
        className="relative z-10 flex flex-col gap-2 rounded-md border border-white/[0.08] bg-[#0D0F16]/88 px-3.5 py-2 backdrop-blur-md"
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-1.5">
            <GamepadGlyph
              button="lt"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              className="mr-1"
            />
            {STATUS_TABS.map((tab) => {
              const active = statusFilter === tab;
              return (
                <button
                  key={tab}
                  type="button"
                  onClick={() => {
                    setFilters((prev) => ({ ...prev, status: tab }));
                    triggerFeedback("tab_switch");
                  }}
                  className={`console-chamfer-sm px-3.5 py-1.5 text-xs font-bold uppercase tracking-wider transition-colors ${
                    active
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[#151822] text-zinc-300 hover:text-white"
                  }`}
                >
                  {t(`console.filters.${tab}`)}
                </button>
              );
            })}
            <GamepadGlyph
              button="rt"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              className="ml-1"
            />

            {availableStores.length > 1 && (
              <div
                role="group"
                aria-label={t("console.storeFilterLabel")}
                className="ml-2 flex flex-wrap items-center gap-1 border-l border-white/10 pl-3"
              >
                <GamepadGlyph
                  button="dpad_lr"
                  glyphStyle={glyphStyle}
                  detectedFamily={controllerFamily}
                  size={18}
                  className="mr-1"
                />
                <button
                  type="button"
                  data-console-store-filter="all"
                  aria-pressed={storeFilter === "all"}
                  onClick={() => {
                    setFilters((prev) => ({ ...prev, store: "all" }));
                    triggerFeedback("tab_switch");
                  }}
                  className={`rounded-sm px-2.5 py-1 font-mono text-[11px] font-bold uppercase transition-colors ${
                    storeFilter === "all"
                      ? "bg-amber-500/90 text-zinc-950"
                      : "border border-white/10 bg-[#151822] text-zinc-300 hover:text-white"
                  }`}
                >
                  {t("console.storeFilterAll")}
                </button>
                {availableStores.map(({ store, count }) => {
                  const active = storeFilter === store;
                  return (
                    <button
                      key={store}
                      type="button"
                      data-console-store-filter={store}
                      aria-pressed={active}
                      aria-label={t(`stores.${store}`)}
                      title={`${t(`stores.${store}`)} (${count})`}
                      onClick={() => {
                        setFilters((prev) => ({
                          ...prev,
                          store: prev.store === store ? "all" : store,
                        }));
                        triggerFeedback("tab_switch");
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-sm px-2 py-1 font-mono text-[11px] font-semibold transition-colors ${
                        active
                          ? "border border-amber-400 bg-amber-500/20 text-amber-200"
                          : "border border-white/10 bg-[#151822] text-zinc-300 hover:border-white/25 hover:text-white"
                      }`}
                    >
                      <StoreIcon store={store} size={13} />
                      <span>{count}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              data-testid="console-sort-toggle"
              aria-label={t("console.sort.label")}
              onClick={() => {
                setFilters((prev) => ({
                  ...prev,
                  sortBy: nextLibrarySort(prev.sortBy),
                }));
                triggerFeedback("view_switch");
              }}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--console-bg)] px-2.5 py-1.5 font-mono text-xs font-bold uppercase text-zinc-200 hover:border-amber-400/70"
            >
              <GamepadGlyph
                button="dpad_up"
                glyphStyle={glyphStyle}
                detectedFamily={controllerFamily}
                size={16}
              />
              <span>{sortBy === "size" ? t("console.sort.size") : sortBy === "title" ? t("console.sort.title") : t(`localActivity.sort.${sortBy}`)}</span>
            </button>
            <div className="flex items-center gap-1">
              <button
                ref={searchTriggerRef}
                type="button"
                data-testid="console-search-trigger"
                aria-label={t("console.keyboard.title")}
                onClick={() => {
                  setKeyboardOpen(true);
                  triggerFeedback("confirm");
                }}
                className="inline-flex min-w-52 items-center justify-between gap-2 rounded-sm border border-white/15 bg-[color:var(--console-bg)] px-3 py-1.5 text-left text-xs text-zinc-200 hover:border-amber-400/70"
              >
                <span className="inline-flex items-center gap-2 truncate">
                  <Keyboard className="h-3.5 w-3.5 shrink-0 text-amber-400" aria-hidden="true" />
                  <span className={search ? "font-mono font-bold text-amber-200" : "text-zinc-400"}>
                    {search || t("console.searchPlaceholder")}
                  </span>
                </span>
                <GamepadGlyph
                  button="search"
                  glyphStyle={glyphStyle}
                  detectedFamily={controllerFamily}
                  size={16}
                />
              </button>
              {search && (
                <button
                  type="button"
                  aria-label={t("console.keyboard.clear")}
                  onClick={() => {
                    setFilters((prev) => ({ ...prev, search: "" }));
                    triggerFeedback("cancel");
                  }}
                  className="rounded-sm border border-white/15 bg-[#151822] p-1.5 text-zinc-300 hover:border-amber-400 hover:text-white"
                >
                  <X className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              )}
            </div>

            <div
              role="group"
              aria-label={t("console.viewModes.label")}
              className="inline-flex items-center rounded-sm border border-white/12 bg-[color:var(--console-bg)] p-0.5"
            >
              <GamepadGlyph
                button="view"
                glyphStyle={glyphStyle}
                detectedFamily={controllerFamily}
                className="mx-1.5"
              />
              {(
                [
                  { id: "slider" as const, Icon: Film, labelKey: "console.viewModes.slider" },
                  { id: "grid" as const, Icon: LayoutGrid, labelKey: "console.viewModes.grid" },
                ] as const
              ).map(({ id, Icon, labelKey }) => {
                const active = viewMode === id;
                return (
                  <button
                    key={id}
                    type="button"
                    data-console-view-mode={id}
                    aria-pressed={active}
                    aria-label={t(labelKey)}
                    onClick={() => {
                      onChangeViewMode(id);
                      triggerFeedback("view_switch");
                    }}
                    className={`inline-flex items-center gap-1.5 rounded-[3px] px-2.5 py-1 text-xs font-semibold transition-colors ${
                      active
                        ? "bg-amber-500 text-zinc-950"
                        : "text-zinc-400 hover:bg-[#151822] hover:text-white"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{t(labelKey)}</span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </div>

      <div
        ref={personalFiltersRef}
        title={gamepadEnabled ? t("personalGame.consoleHint") : undefined}
        className="relative z-10 rounded-md border border-white/[0.08] bg-[#0D0F16]/85 px-3 py-1.5 backdrop-blur-md"
      >
        <ConsolePersonalFilters
          groups={groupedGames}
          filters={filters}
          setFilters={setFilters}
          bulkAction={
            <button
              type="button"
              disabled={filtered.length === 0}
              onClick={() => setBulkOpen(true)}
              className="console-chamfer-sm inline-flex h-7 shrink-0 items-center gap-1.5 whitespace-nowrap border border-amber-500/40 bg-amber-500/12 px-2.5 font-mono text-[11px] font-bold uppercase tracking-wider text-amber-200 transition-colors hover:bg-amber-500 hover:text-zinc-950 disabled:opacity-50"
            >
              <ListChecks className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span>{t("personalGame.bulk.title")}</span>
            </button>
          }
        />
      </div>
      {bulkOpen && <BulkPersonalEditor groups={filtered.map((item) => item.group)} onSaved={onPersonalDataSaved}
        onClose={() => setBulkOpen(false)} consoleKeyboard={{ glyphStyle, controllerFamily }} />}

      {/* Empty State or 2 Console Views (Vault Slider / Full Unchunked Grid) */}
      {filtered.length === 0 ? (
        <div className="relative z-10 rounded-md border border-dashed border-white/15 bg-[#0E1017]/90 p-12 text-center">
          <p className="text-base font-bold text-white">
            {loading ? t("views.library.loadingLibrary") : t("console.emptyGamesTitle")}
          </p>
          <p className="mt-1.5 text-xs text-zinc-400">{t("console.emptyGamesBody")}</p>
        </div>
      ) : viewMode === "slider" ? (
        <div className="relative z-10 flex flex-1 flex-col justify-between gap-3">
          {/* Bespoke Horizontal ColdShelf Vault Cartridge Rail */}
          <div
            ref={browserRef}
            data-console-browser-mode="slider"
            data-console-focus-group="true"
            className="flex items-stretch gap-3.5 overflow-x-auto px-2 pb-3 pt-2"
          >
            {visibleItems.map((item) => (
              <ConsoleSliderCartridge
                key={`${item.group.groupId}:${itemKey(item.displayCopy)}`}
                item={item}
                focused={focusedKeyActive === itemKey(item.displayCopy)}
                dynamicAmbientLighting={dynamicAmbientLighting}
                glyphStyle={glyphStyle}
                controllerFamily={controllerFamily}
                onFocus={handleTileFocus}
                onHover={handleTileHover}
                onActivate={handleTileActivate}
              />
            ))}
            {remainingCount > 0 && (
              <div ref={loadMoreSentinelRef} className="flex shrink-0 items-center px-2">
                <button
                  type="button"
                  onClick={() => setVisibleCount((prev) => prev + CONSOLE_VISIBLE_STEP)}
                  className="rounded-sm border border-white/15 bg-[#151822] px-4 py-2 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
                >
                  {t("views.library.loadMoreGames", { remaining: remainingCount })}
                </button>
              </div>
            )}
          </div>

          {/* ColdShelf Vault Dossier Stage + Live Per-Game Metadata Slideshow Reel */}
          {focusedItem && focusedGame && (
            <section
              aria-label={focusedTitle}
              className="console-chamfer grid items-center gap-4 border border-white/[0.12] bg-[#0B0D13]/90 p-4 backdrop-blur-md md:p-5 lg:grid-cols-[1.15fr_0.85fr]"
            >
              <div className="flex flex-col justify-between gap-3.5">
                <div className="space-y-2">
                  {renderFocusBadges()}

                  {focusedLogoUrl && focusedTitle === focusedGame.title ? (
                    <img
                      src={focusedLogoUrl}
                      alt={focusedTitle}
                      className="max-h-16 max-w-sm object-contain"
                    />
                  ) : (
                    <h2 className="text-2xl font-black tracking-tight text-white md:text-3xl">
                      {focusedTitle}
                    </h2>
                  )}

                  {focusedMeta?.genres && focusedMeta.genres.length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {focusedMeta.genres.slice(0, 4).map((genre) => (
                        <span
                          key={genre}
                          className="rounded-xs border border-white/10 bg-white/[0.04] px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300"
                        >
                          {genre}
                        </span>
                      ))}
                    </div>
                  )}

                  <p className="line-clamp-2 max-w-2xl text-sm leading-relaxed text-zinc-300">
                    {focusedDescription || t("views.library.noHeroDescription")}
                  </p>
                </div>

                <div className="space-y-2">
                  {renderPrimaryActions()}
                  {handoffNotice && (
                    <p className="rounded-sm border border-emerald-500/35 bg-emerald-500/12 px-3 py-2 text-xs text-emerald-200">
                      {handoffNotice}
                    </p>
                  )}
                </div>
              </div>

              {/* Right Column: Bespoke Gameplay / Artwork Media Reel */}
              <div className="flex flex-col gap-2">
                <div className="console-chamfer-sm relative aspect-[16/9] max-h-[240px] w-full overflow-hidden border border-white/12 bg-[#12151E]">
                  {activeSlide ? (
                    <SlideImage
                      slide={activeSlide}
                      alt={`${focusedTitle} - ${t(`console.slideshow.kinds.${activeSlide.kind}`)}`}
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <div className="flex h-full w-full flex-col items-center justify-center gap-2 text-zinc-400">
                      <Sparkles className="h-7 w-7 text-amber-400/60" aria-hidden="true" />
                      <span className="font-mono text-xs uppercase tracking-wider">
                        {slideshow.loadingGallery
                          ? t("console.slideshow.loading")
                          : focusedTitle}
                      </span>
                    </div>
                  )}

                  <div
                    aria-hidden="true"
                    className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/75 via-transparent to-black/25"
                  />

                  <div className="absolute bottom-2.5 left-3 right-3 flex items-center justify-between gap-2 font-mono text-[10px] uppercase tracking-wider">
                    <span className="rounded-xs border border-white/15 bg-black/65 px-2 py-0.5 text-zinc-200">
                      {t("console.slideshow.galleryBadge")}
                      {slideshow.loadingGallery ? " · ..." : ""}
                    </span>
                    {slideshow.slides.length > 0 && (
                      <span className="inline-flex items-center gap-1.5 rounded-xs bg-black/70 px-2 py-0.5 font-bold text-amber-300">
                        {slideshow.activeIndex + 1} / {slideshow.slides.length}
                      </span>
                    )}
                  </div>
                </div>

                {slideshow.slides.length > 1 && (
                  <div className="flex items-center gap-2 overflow-x-auto pb-1">
                    {slideshow.slides.slice(0, 6).map((slide, idx) => {
                      const active = idx === slideshow.activeIndex;
                      return (
                        <button
                          key={slide.id}
                          type="button"
                          aria-label={`${t("console.slideshow.galleryBadge")} ${idx + 1}`}
                          onClick={() => {
                            slideshow.setActiveIndex(idx);
                            triggerFeedback("focus_tick");
                          }}
                          className={`relative aspect-[16/9] w-20 shrink-0 overflow-hidden rounded-xs border transition-all ${
                            active
                              ? "scale-105 border-amber-400 ring-2 ring-amber-400/50"
                              : "border-white/12 opacity-60 hover:opacity-100"
                          }`}
                        >
                          <SlideImage slide={slide} alt="" className="h-full w-full object-cover" />
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </section>
          )}
        </div>
      ) : (
        <div className="relative z-10 space-y-4">
          <div
            ref={browserRef}
            data-console-browser-mode="grid"
            data-console-focus-group="true"
            className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5"
          >
            {visibleItems.map((item) => (
              <ConsoleGridTile
                key={`${item.group.groupId}:${itemKey(item.displayCopy)}`}
                item={item}
                focused={focusedKeyActive === itemKey(item.displayCopy)}
                dynamicAmbientLighting={dynamicAmbientLighting}
                glyphStyle={glyphStyle}
                controllerFamily={controllerFamily}
                onFocus={handleTileFocus}
                onHover={handleTileHover}
                onActivate={handleTileActivate}
              />
            ))}
          </div>
          {remainingCount > 0 && (
            <div ref={loadMoreSentinelRef} className="flex justify-center">
              <button
                type="button"
                onClick={() => setVisibleCount((prev) => prev + CONSOLE_VISIBLE_STEP)}
                className="rounded-sm border border-white/15 bg-[#151822] px-4 py-2 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
              >
                {t("views.library.loadMoreGames", { remaining: remainingCount })}
              </button>
            </div>
          )}
        </div>
      )}

      {detailItem && (
        <ConsoleGameSheet
          group={
            groupedGames.find((g) => g.groupId === detailItem.group.groupId) ?? detailItem.group
          }
          initialCopyKey={`${detailItem.displayCopy.store}:${detailItem.displayCopy.storeAppId}`}
          onClose={() => setDetailItem(null)}
          onRestoreArchivePath={onRestoreArchivePath}
          onPersonalDataSaved={onPersonalDataSaved}
          glyphStyle={glyphStyle}
          controllerFamily={controllerFamily}
        />
      )}

      <ConsoleKeyboardModal
        open={keyboardOpen}
        value={search}
        matchCount={filtered.length}
        glyphStyle={glyphStyle}
        controllerFamily={controllerFamily}
        onChange={(nextSearch) => setFilters((prev) => ({ ...prev, search: nextSearch }))}
        onClose={() => setKeyboardOpen(false)}
      />
    </div>
  );
}

interface ConsoleTileProps {
  item: DisplayGroupItem;
  focused: boolean;
  dynamicAmbientLighting: boolean;
  glyphStyle: ControllerGlyphStyle;
  controllerFamily: ControllerFamily;
  onFocus: (key: string) => void;
  onHover: (key: string) => void;
  onActivate: (item: DisplayGroupItem) => void;
}

const ConsoleSliderCartridge = memo(function ConsoleSliderCartridge({
  item,
  focused,
  dynamicAmbientLighting,
  glyphStyle,
  controllerFamily,
  onFocus,
  onHover,
  onActivate,
}: ConsoleTileProps) {
  const { ref, visible } = useNearViewport();
  const game = item.displayCopy;
  const displayTitle = personalGameTitle(item.group, game);
  const k = itemKey(game);
  const meta = mergeGroupMetadata(game, item.group.copies);
  const artPath = personalGameHero(item.group, meta?.heroPath ?? personalGameCover(item.group, meta?.coverPath));
  const artUrl = useCachedImageDataUrl(visible ? artPath : null);
  const palette = getCachedAmbientPalette(artPath);
  const firstShelf = game.shelfArchives[0];

  const tileStyle =
    dynamicAmbientLighting && palette
      ? ({
          "--card-primary": palette.primaryRgb,
          "--card-glow": palette.glowRgb,
        } as CSSProperties)
      : undefined;

  const statusBarClass = game.status.installed
    ? "bg-emerald-400"
    : firstShelf
      ? "bg-amber-400"
      : "bg-sky-400/75";

  return (
    <article
      ref={ref}
      style={tileStyle}
      data-console-card-key={k}
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => onHover(k)}
      onFocus={() => onFocus(k)}
      className="console-card-tile console-slider-tile console-chamfer-sm relative flex w-48 shrink-0 flex-col overflow-hidden border bg-[#0E1017]/95"
    >
      <button
        type="button"
        onClick={() => {
          onFocus(k);
          onActivate(item);
        }}
        className="flex h-full w-full flex-col text-left focus:outline-none"
      >
        <div className="relative aspect-[16/10] w-full overflow-hidden bg-[#151822]">
          {artUrl ? (
            <img
              src={artUrl}
              alt={displayTitle}
              decoding="async"
              loading="lazy"
              className="h-full w-full object-cover"
            />
          ) : (
            <GameArtworkFallback
              title={displayTitle}
              store={game.store}
              variant="console-slider"
              showTitle={false}
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#0E1017] via-transparent to-transparent"
          />

          {focused && (
            <span
              aria-hidden="true"
              className="absolute right-2 top-2 rounded-full bg-black/75 p-0.5 shadow-md"
            >
              <GamepadGlyph
                button="confirm"
                glyphStyle={glyphStyle}
                detectedFamily={controllerFamily}
                size={18}
              />
            </span>
          )}

          <span className="absolute bottom-2 left-2 rounded-xs bg-black/75 px-1.5 py-0.5 text-zinc-200">
            <StoreIcon store={game.store} size={12} />
          </span>
        </div>

        <div className="px-3 py-2">
          <h3 className={`line-clamp-1 text-xs font-bold ${focused ? "text-amber-300" : "text-white"}`}>
            {displayTitle}
          </h3>
        </div>

        <div className={`h-1 w-full ${focused ? statusBarClass : "bg-white/10"}`} />
      </button>
    </article>
  );
});

const ConsoleGridTile = memo(function ConsoleGridTile({
  item,
  focused,
  dynamicAmbientLighting,
  glyphStyle,
  controllerFamily,
  onFocus,
  onHover,
  onActivate,
}: ConsoleTileProps) {
  const { ref, visible } = useNearViewport();
  const { t } = useTranslation();
  const game = item.displayCopy;
  const displayTitle = personalGameTitle(item.group, game);
  const k = itemKey(game);
  const meta = mergeGroupMetadata(game, item.group.copies);
  const artPath = personalGameCover(item.group, meta?.coverPath ?? personalGameHero(item.group, meta?.heroPath));
  const artUrl = useCachedImageDataUrl(visible ? artPath : null);
  const palette = getCachedAmbientPalette(artPath);
  const firstShelf = game.shelfArchives[0];

  const tileStyle =
    dynamicAmbientLighting && palette
      ? ({
          "--card-primary": palette.primaryRgb,
          "--card-glow": palette.glowRgb,
        } as CSSProperties)
      : undefined;

  return (
    <article
      ref={ref}
      style={tileStyle}
      data-console-card-key={k}
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => onHover(k)}
      onFocus={() => onFocus(k)}
      className="console-card-tile console-grid-tile console-chamfer-sm relative overflow-hidden border bg-[#0E1017]/92"
    >
      <button
        type="button"
        onClick={() => {
          onFocus(k);
          onActivate(item);
        }}
        className="flex h-full w-full flex-col text-left focus:outline-none"
      >
        <div className="relative aspect-[2/3] w-full overflow-hidden bg-[#151822]">
          {artUrl ? (
            <img
              src={artUrl}
              alt={displayTitle}
              decoding="async"
              loading="lazy"
              className="h-full w-full object-cover"
            />
          ) : (
            <GameArtworkFallback
              title={displayTitle}
              store={game.store}
              variant="console-grid"
              showTitle={false}
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#0E1017] via-transparent to-transparent"
          />

          {focused && (
            <div
              aria-hidden="true"
              className="absolute right-2.5 top-2.5 inline-flex items-center gap-1 rounded-full border border-amber-300/70 bg-black/85 px-2 py-0.5 text-[10px] font-black uppercase text-amber-300 shadow-lg"
            >
              <GamepadGlyph
                button="confirm"
                glyphStyle={glyphStyle}
                detectedFamily={controllerFamily}
                size={15}
              />
              <span>
                {game.status.installed
                  ? t("console.badgePlay")
                  : firstShelf
                    ? t("console.badgeInstall")
                    : t("console.badgeOpen")}
              </span>
            </div>
          )}

          <div className="absolute bottom-2.5 left-2.5 right-2.5 flex items-center justify-between gap-2">
            {game.status.installed ? (
              <span className="rounded-xs border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-emerald-300">
                {t("views.library.statusBadges.installed")}
              </span>
            ) : firstShelf ? (
              <span className="rounded-xs border border-amber-500/45 bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-amber-300">
                {localizeMediaLabel(t, firstShelf.mediaLabel)}
              </span>
            ) : (
              <span className="rounded-xs border border-sky-400/35 bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-sky-200">
                {t("views.library.statusBadges.notInstalled")}
              </span>
            )}
            <span className="rounded-xs bg-black/75 px-1.5 py-0.5 text-zinc-200">
              <StoreIcon store={game.store} size={12} />
            </span>
          </div>
        </div>

        <div className="flex flex-1 flex-col justify-between gap-1.5 p-3">
          <h3 className={`line-clamp-1 text-sm font-bold ${focused ? "text-amber-300" : "text-white"}`}>
            {displayTitle}
          </h3>
          <p className="font-mono text-[10px] text-zinc-400">
            {t(`stores.${game.store}`)}
            {game.sizeBytes > 0 ? ` · ${formatBytes(game.sizeBytes)}` : ""}
          </p>
        </div>

        <div className={`h-1 w-full ${focused ? "bg-amber-400" : "bg-transparent"}`} />
      </button>
    </article>
  );
});
