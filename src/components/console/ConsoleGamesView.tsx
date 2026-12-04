import {
  Cloud,
  Disc3,
  HardDrive,
  HardDriveDownload,
  LayoutGrid,
  LayoutPanelTop,
  List,
  Play,
  Search,
  SlidersHorizontal,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../../hooks/useGamepad";
import {
  formatBytes,
  mergeGroupMetadata,
  openGameInStore,
  type ControllerGlyphStyle,
  type GroupedGameEntry,
  type LibraryViewMode,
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
  stopSmoothScroll,
} from "../../utils/gamepadSpatialNav";
import { triggerFeedback } from "../../utils/haptics";
import { localizeMediaLabel } from "../../utils/i18nFormat";
import { matchesLibraryGameFilters, parseSearchQuery } from "../../utils/searchFilters";
import type { DisplayGroupItem, LibraryFilters, StatusFilter } from "../library/types";
import { StoreIcon } from "../StoreIcon";
import { ConsoleGameSheet } from "./ConsoleGameSheet";
import { GamepadGlyph } from "./GamepadGlyph";
import {
  CONSOLE_STORE_NOTICE_KEYS,
  getConsoleStoreActionLabelKey,
} from "./consoleStoreAction";

interface ConsoleGamesViewProps {
  groupedGames: GroupedGameEntry[];
  filters: LibraryFilters;
  setFilters: React.Dispatch<React.SetStateAction<LibraryFilters>>;
  viewMode: LibraryViewMode;
  onChangeViewMode: (mode: LibraryViewMode) => void;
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
  onOverlayChange?: (open: boolean) => void;
}

const STATUS_TABS: StatusFilter[] = ["all", "installed", "shelf", "cloud"];
const VIEW_ORDER: LibraryViewMode[] = ["grid", "card", "list"];
const INITIAL_VISIBLE = 72;
const VISIBLE_STEP = 48;

function itemKey(entry: UnifiedGameEntry): string {
  return `${entry.store}:${entry.storeAppId}:${entry.installPath ?? "cloud"}`;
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
  onOverlayChange,
}: ConsoleGamesViewProps) {
  const { t, i18n } = useTranslation();
  const { status: statusFilter, search, sortBy } = filters;
  const [focusedKey, setFocusedKey] = useState("");
  const [detailItem, setDetailItem] = useState<DisplayGroupItem | null>(null);
  const [visibleCount, setVisibleCount] = useState(INITIAL_VISIBLE);
  const [launching, setLaunching] = useState(false);
  const [handoffNotice, setHandoffNotice] = useState<string | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const browserRef = useRef<HTMLDivElement | null>(null);
  const previewDetailBtnRef = useRef<HTMLButtonElement | null>(null);
  const lastFocusStepAtRef = useRef(-Infinity);

  useEffect(() => {
    onOverlayChange?.(Boolean(detailItem));
  }, [detailItem, onOverlayChange]);

  const filtered = useMemo<DisplayGroupItem[]>(() => {
    const parsed = parseSearchQuery(search);
    const list: DisplayGroupItem[] = [];
    for (const group of groupedGames) {
      const displayCopy = group.primary;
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
      if (!matchesLibraryGameFilters(group.copies, parsed)) continue;
      list.push({ group, displayCopy });
    }
    return list.sort((a, b) =>
      sortBy === "size"
        ? b.displayCopy.sizeBytes - a.displayCopy.sizeBytes
        : a.displayCopy.title.localeCompare(b.displayCopy.title, i18n.language),
    );
  }, [groupedGames, statusFilter, search, sortBy, i18n.language]);

  useEffect(() => {
    setVisibleCount(INITIAL_VISIBLE);
  }, [statusFilter, search, sortBy]);

  const visibleItems = useMemo(
    () => filtered.slice(0, visibleCount),
    [filtered, visibleCount],
  );

  const focusedItem = useMemo(
    () =>
      filtered.find((item) => itemKey(item.displayCopy) === focusedKey) ??
      filtered[0] ??
      null,
    [filtered, focusedKey],
  );
  const focusedGame = focusedItem?.displayCopy ?? null;
  const focusedKeyActive = focusedGame ? itemKey(focusedGame) : "";
  const focusedMeta = focusedItem
    ? mergeGroupMetadata(focusedItem.displayCopy, focusedItem.group.copies)
    : null;

  useEffect(() => {
    if (!focusedItem) return;
    const g = focusedItem.displayCopy;
    const art = focusedMeta?.coverPath ?? focusedMeta?.heroPath ?? focusedMeta?.iconPath ?? null;
    onFocusGame(g.title, g.store, g.storeAppId, art);
  }, [focusedItem, focusedMeta, onFocusGame]);

  const backdropUrl = useCachedImageDataUrl(focusedMeta?.heroPath ?? focusedMeta?.coverPath);
  const focusedLogoUrl = useCachedImageDataUrl(focusedMeta?.logoPath);
  const focusedCoverUrl = useCachedImageDataUrl(focusedMeta?.coverPath);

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

  const computeCols = useCallback(() => {
    if (viewMode === "list") return 1;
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
    if (viewMode === "card") return w >= 1280 ? 3 : w >= 768 ? 2 : 1;
    return w >= 1280 ? 5 : w >= 1024 ? 4 : w >= 640 ? 3 : 2;
  }, [viewMode]);

  const focusItemAtIndex = useCallback(
    (idx: number) => {
      if (filtered.length === 0) return;
      stopSmoothScroll();
      const now = typeof performance !== "undefined" ? performance.now() : Date.now();
      const rapid = now - lastFocusStepAtRef.current < 180;
      lastFocusStepAtRef.current = now;
      const clamped = Math.max(0, Math.min(filtered.length - 1, idx));
      if (clamped >= visibleCount) {
        setVisibleCount((prev) => Math.max(prev, clamped + VISIBLE_STEP));
      }
      const next = filtered[clamped];
      const nextK = itemKey(next.displayCopy);
      setFocusedKey(nextK);
      setHandoffNotice(null);
      triggerFeedback("focus_tick");

      window.requestAnimationFrame(() => {
        const cards = browserRef.current?.querySelectorAll<HTMLElement>("[data-console-card-key]");
        if (!cards) return;
        for (const el of cards) {
          if (el.dataset.consoleCardKey === nextK) {
            if (typeof el.scrollIntoView === "function") {
              try {
                el.scrollIntoView({
                  block: "nearest",
                  inline: "nearest",
                  behavior: rapid ? "auto" : "smooth",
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
    [filtered, visibleCount],
  );

  useGamepad(
    (action) => {
      if (action === "scroll_up") {
        scrollActiveScope(-38);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(38);
        return true;
      }
      if (action === "view") {
        const idx = VIEW_ORDER.indexOf(viewMode);
        const next = VIEW_ORDER[(idx + 1) % VIEW_ORDER.length];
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
        searchInputRef.current?.focus({ preventScroll: true });
        triggerFeedback("focus_tick");
        return true;
      }

      const activeEl =
        typeof document !== "undefined" && document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;

      if (action === "cancel") {
        if (activeEl && activeEl === searchInputRef.current) {
          activeEl.blur();
          triggerFeedback("cancel");
          return true;
        }
        if (search.trim().length > 0) {
          setFilters((prev) => ({ ...prev, search: "" }));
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
        filtered.findIndex((item) => itemKey(item.displayCopy) === focusedKeyActive),
      );

      if (activeEl && activeEl === previewDetailBtnRef.current) {
        if (action === "left") {
          focusItemAtIndex(curIdx);
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        if (action === "up" || action === "down") {
          moveSpatialFocus(action);
          triggerFeedback("focus_tick");
          return true;
        }
        return true;
      }

      const insideBrowser = Boolean(activeEl && browserRef.current?.contains(activeEl));
      const inHeaderControls = Boolean(
        activeEl && !insideBrowser && activeEl !== document.body && document.querySelector("main")?.contains(activeEl),
      );

      if (inHeaderControls) {
        if (action === "left" || action === "right" || action === "up") {
          moveSpatialFocus(action);
          triggerFeedback("focus_tick");
          return true;
        }
        if (action === "down") {
          const moved = moveSpatialFocus("down");
          if ((!moved || (activeEl !== null && moved === activeEl)) && filtered.length > 0) {
            focusItemAtIndex(curIdx);
          } else {
            triggerFeedback("focus_tick");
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
          triggerFeedback("focus_tick");
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
        return false;
      }

      const cols = computeCols();

      if (action === "right") {
        if (viewMode === "list") {
          if (previewDetailBtnRef.current) {
            previewDetailBtnRef.current.focus({ preventScroll: true });
            triggerFeedback("focus_tick");
          } else if (focusedItem) {
            setDetailItem(focusedItem);
            triggerFeedback("confirm");
          }
        } else if (curIdx < filtered.length - 1) {
          focusItemAtIndex(curIdx + 1);
        } else {
          triggerFeedback("boundary_bump");
        }
        return true;
      }
      if (action === "left") {
        if (viewMode === "list") {
          triggerFeedback("boundary_bump");
        } else if (curIdx > 0) {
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
          const moved = moveSpatialFocus("up");
          if (!moved) {
            searchInputRef.current?.focus({ preventScroll: true });
          }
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
    { priority: 60, enabled: gamepadEnabled && !detailItem },
  );

  const focusedFirstShelf = focusedGame?.shelfArchives[0] ?? null;

  return (
    <div className="relative space-y-6">
      {/* Live Crossfading Backdrop Layer */}
      {backdropUrl && (
        <div
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-0 overflow-hidden"
        >
          <img
            key={backdropUrl}
            src={backdropUrl}
            alt=""
            className="console-backdrop-img h-full w-full scale-105 object-cover opacity-20 blur-[2px]"
          />
          <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_75%_20%,transparent_0%,#07080B_75%),linear-gradient(180deg,rgba(7,8,11,0.55)_0%,#07080B_82%)]" />
        </div>
      )}

      {/* Play-First Focused Stage */}
      {focusedItem && focusedGame && (
        <section
          aria-label={focusedGame.title}
          className="console-chamfer relative z-10 overflow-hidden border border-white/[0.1] bg-[#0E1017]/90 p-6 backdrop-blur-sm md:p-7"
        >
          <div className="flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
            <div className="max-w-3xl space-y-3">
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

              {focusedLogoUrl ? (
                <img
                  src={focusedLogoUrl}
                  alt={focusedGame.title}
                  className="max-h-20 max-w-sm object-contain"
                />
              ) : (
                <h2 className="text-3xl font-black tracking-tight text-white md:text-4xl">
                  {focusedGame.title}
                </h2>
              )}

              <p className="line-clamp-2 max-w-2xl text-sm leading-relaxed text-zinc-300">
                {focusedMeta?.description || t("views.library.noHeroDescription")}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              {focusedGame.status.installed ? (
                <button
                  type="button"
                  disabled={launching}
                  onClick={() => void runPrimaryPlayAction(focusedItem)}
                  className="console-chamfer-sm inline-flex items-center gap-2.5 bg-emerald-500 px-6 py-3 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-emerald-400 disabled:opacity-60"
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
                  className="console-chamfer-sm inline-flex items-center gap-2.5 bg-amber-500 px-6 py-3 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-amber-400"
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
                  className="console-chamfer-sm inline-flex items-center gap-2.5 bg-sky-400 px-6 py-3 text-sm font-black uppercase tracking-wider text-zinc-950 transition-colors hover:bg-sky-300 disabled:opacity-60"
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
                className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[#151822] px-4 py-3 text-xs font-bold uppercase tracking-wider text-zinc-200 hover:border-amber-400 hover:text-white"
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
          </div>

          {handoffNotice && (
            <p className="mt-4 rounded-sm border border-emerald-500/35 bg-emerald-500/12 px-3 py-2 text-xs text-emerald-200">
              {handoffNotice}
            </p>
          )}
        </section>
      )}

      {/* Console Filter & 3-View Switcher Strip */}
      <div className="relative z-10 flex flex-wrap items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[#0D0F16]/90 px-4 py-3">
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
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <div className="relative min-w-52">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              ref={searchInputRef}
              type="text"
              value={search}
              onChange={(e) => setFilters((prev) => ({ ...prev, search: e.target.value }))}
              placeholder={t("console.searchPlaceholder")}
              className="w-full rounded-sm border border-white/12 bg-[#07080B] py-1.5 pl-8 pr-9 text-xs text-white placeholder:text-zinc-500"
            />
            <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2">
              <GamepadGlyph
                button="search"
                glyphStyle={glyphStyle}
                detectedFamily={controllerFamily}
                size={16}
              />
            </span>
          </div>

          <div
            role="group"
            aria-label={t("views.library.viewModes.label")}
            className="inline-flex items-center rounded-sm border border-white/12 bg-[#07080B] p-0.5"
          >
            <GamepadGlyph
              button="view"
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              className="mx-1.5"
            />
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

      {/* 3 Console Game Views: Grid / Card / List */}
      {filtered.length === 0 ? (
        <div className="relative z-10 rounded-md border border-dashed border-white/15 bg-[#0E1017]/90 p-12 text-center">
          <p className="text-base font-bold text-white">
            {loading ? t("views.library.loadingLibrary") : t("console.emptyGamesTitle")}
          </p>
          <p className="mt-1.5 text-xs text-zinc-400">{t("console.emptyGamesBody")}</p>
        </div>
      ) : viewMode === "list" ? (
        <div className="relative z-10 flex flex-col gap-5 lg:flex-row">
          <div
            ref={browserRef}
            data-console-browser-mode="list"
            className="flex flex-1 flex-col gap-2"
          >
            {visibleItems.map((item) => {
              const g = item.displayCopy;
              const k = itemKey(g);
              const isFocused = focusedKeyActive === k;
              const firstShelf = g.shelfArchives[0];
              return (
                <div
                  key={`${item.group.groupId}:${k}`}
                  data-console-card-key={k}
                  data-focused={isFocused ? "true" : undefined}
                  className="console-card-tile rounded-md border bg-[#0E1017]/92"
                >
                  <button
                    type="button"
                    onMouseEnter={() => setFocusedKey(k)}
                    onFocus={() => setFocusedKey(k)}
                    onClick={() => {
                      setFocusedKey(k);
                      void runPrimaryPlayAction(item);
                    }}
                    className="flex w-full items-center justify-between gap-4 px-4 py-3 text-left focus:outline-none"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-bold text-white">{g.title}</p>
                      <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-400">
                        {t(`stores.${g.store}`)}
                        {g.sizeBytes > 0 ? ` · ${formatBytes(g.sizeBytes)}` : ""}
                      </p>
                    </div>
                    {g.status.installed ? (
                      <span className="shrink-0 rounded-xs border border-emerald-500/45 bg-emerald-500/15 px-2.5 py-1 font-mono text-[10px] font-bold uppercase text-emerald-300">
                        {t("views.library.statusBadges.installed")}
                      </span>
                    ) : firstShelf ? (
                      <span className="shrink-0 rounded-xs border border-amber-500/45 bg-amber-500/15 px-2.5 py-1 font-mono text-[10px] font-bold uppercase text-amber-300">
                        {localizeMediaLabel(t, firstShelf.mediaLabel)}
                      </span>
                    ) : (
                      <span className="shrink-0 rounded-xs border border-sky-400/35 bg-sky-500/15 px-2.5 py-1 font-mono text-[10px] font-semibold uppercase text-sky-200">
                        {t("views.library.statusBadges.notInstalled")}
                      </span>
                    )}
                  </button>
                </div>
              );
            })}
          </div>

          {/* Right Pinned Live Preview Pane */}
          {focusedItem && focusedGame && (
            <aside className="console-chamfer hidden w-80 shrink-0 flex-col overflow-hidden border border-white/12 bg-[#0E1017]/95 lg:flex xl:w-96">
              <div className="aspect-[16/10] w-full overflow-hidden bg-[#151822]">
                {focusedCoverUrl || backdropUrl ? (
                  <img
                    src={focusedCoverUrl ?? backdropUrl ?? undefined}
                    alt={focusedGame.title}
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <div className="flex h-full w-full items-center justify-center font-mono text-xs uppercase text-zinc-500">
                    {t(`stores.${focusedGame.store}`)}
                  </div>
                )}
              </div>
              <div className="space-y-2.5 p-5">
                <h3 className="text-lg font-extrabold text-white">{focusedGame.title}</h3>
                <p className="line-clamp-4 text-xs leading-relaxed text-zinc-300">
                  {focusedMeta?.description || t("views.library.noHeroDescription")}
                </p>
                <button
                  ref={previewDetailBtnRef}
                  type="button"
                  onClick={() => setDetailItem(focusedItem)}
                  className="mt-2 w-full rounded-sm border border-amber-500/45 bg-amber-500/15 px-3 py-2 text-xs font-bold uppercase tracking-wider text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                >
                  {t("console.actions.detailsAndCopies")}
                </button>
              </div>
            </aside>
          )}
        </div>
      ) : (
        <div
          ref={browserRef}
          data-console-browser-mode={viewMode}
          className={`relative z-10 grid gap-4 ${
            viewMode === "card"
              ? "grid-cols-1 md:grid-cols-2 xl:grid-cols-3"
              : "grid-cols-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5"
          }`}
        >
          {visibleItems.map((item) => (
            <ConsoleBrowserTile
              key={`${item.group.groupId}:${itemKey(item.displayCopy)}`}
              item={item}
              variant={viewMode}
              focused={focusedKeyActive === itemKey(item.displayCopy)}
              dynamicAmbientLighting={dynamicAmbientLighting}
              onFocus={() => setFocusedKey(itemKey(item.displayCopy))}
              onActivate={() => void runPrimaryPlayAction(item)}
            />
          ))}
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
        />
      )}
    </div>
  );
}

interface ConsoleBrowserTileProps {
  item: DisplayGroupItem;
  variant: "grid" | "card";
  focused: boolean;
  dynamicAmbientLighting: boolean;
  onFocus: () => void;
  onActivate: () => void;
}

function ConsoleBrowserTile({
  item,
  variant,
  focused,
  dynamicAmbientLighting,
  onFocus,
  onActivate,
}: ConsoleBrowserTileProps) {
  const { t } = useTranslation();
  const game = item.displayCopy;
  const k = itemKey(game);
  const meta = mergeGroupMetadata(game, item.group.copies);
  const artPath =
    variant === "card"
      ? meta?.heroPath ?? meta?.coverPath ?? null
      : meta?.coverPath ?? meta?.heroPath ?? null;
  const artUrl = useCachedImageDataUrl(artPath);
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
      style={tileStyle}
      data-console-card-key={k}
      data-focused={focused ? "true" : undefined}
      onMouseEnter={onFocus}
      onFocus={onFocus}
      className="console-card-tile console-chamfer-sm overflow-hidden border bg-[#0E1017]/92"
    >
      <button
        type="button"
        onClick={() => {
          onFocus();
          onActivate();
        }}
        className="flex h-full w-full flex-col text-left focus:outline-none"
      >
        <div
          className={`relative w-full overflow-hidden bg-[#151822] ${
            variant === "card" ? "aspect-[16/9]" : "aspect-[2/3]"
          }`}
        >
          {artUrl ? (
            <img
              src={artUrl}
              alt={game.title}
              decoding="async"
              loading="lazy"
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#161923] to-[#0B0D13] p-4 text-center">
              <span className="text-sm font-bold text-zinc-200">{game.title}</span>
            </div>
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#0E1017] via-transparent to-transparent"
          />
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
          <h3 className="line-clamp-1 text-sm font-bold text-white">{game.title}</h3>
          {variant === "card" && (
            <p className="line-clamp-2 text-xs text-zinc-400">
              {meta?.description || t("views.library.noHeroDescription")}
            </p>
          )}
          <p className="font-mono text-[10px] text-zinc-400">
            {t(`stores.${game.store}`)}
            {game.sizeBytes > 0 ? ` · ${formatBytes(game.sizeBytes)}` : ""}
          </p>
        </div>
      </button>
    </article>
  );
}
