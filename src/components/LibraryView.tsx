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
import { memo, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  addManualGame,
  formatBytes,
  isGameArchivable,
  isStoreArchivable,
  mergeGroupMetadata,
  type CatalogStats,
  type GameEntry,
  type GameRichMetadata,
  type GroupedGameEntry,
  type StoreBadgeInfo,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import {
  extractAmbientPalette,
  extractPaletteFromImageElement,
  getCachedAmbientPalette,
  type AmbientPalette,
} from "../utils/ambientPalette";
import { resolveCachedImageDataUrl, useCachedImageDataUrl } from "../utils/artworkCache";
import { playConsoleSelectSound } from "../utils/soundFx";
import { FixMetadataModal } from "./FixMetadataModal";
import { GameDetailModal } from "./GameDetailModal";
import { StatsHeroStrip } from "./StatsHeroStrip";
import { StoreIcon } from "./StoreIcon";

type StatusFilter = "all" | "installed" | "shelf" | "cloud";

interface LibraryViewProps {
  groupedGames: GroupedGameEntry[];
  stats: CatalogStats;
  loading: boolean;
  soundEnabled: boolean;
  dynamicAmbientLighting: boolean;
  metadataSyncing: boolean;
  linkedAccountsCount: number;
  onOpenAccountsSettings: () => void;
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
  onMetadataMatched?: (metadata: GameRichMetadata) => void;
  onSplitDuplicateCopy?: (gameKey: string) => Promise<void> | void;
  gamepadTriggerSeq?: number;
  gamepadBackSeq?: number;
  onDetailOpenChange?: (open: boolean) => void;
}

interface DisplayGroupItem {
  group: GroupedGameEntry;
  displayCopy: UnifiedGameEntry;
}

function gameKey(g: UnifiedGameEntry): string {
  return `${g.store}:${g.storeAppId}:${g.installPath ?? "cloud"}`;
}

function badgeStatusLabel(
  badge: StoreBadgeInfo,
  t: (key: string) => string,
): string {
  if (badge.status === "installed") return t("views.library.copyStatusInstalled");
  if (badge.status === "archived_on_shelf") return t("views.library.copyStatusOnShelf");
  return t("views.library.copyStatusCloud");
}

function scheduleIdleWork(fn: () => void): () => void {
  if (typeof window !== "undefined" && "requestIdleCallback" in window) {
    const id = window.requestIdleCallback(fn, { timeout: 250 });
    return () => window.cancelIdleCallback(id);
  }
  const timer = setTimeout(fn, 0);
  return () => clearTimeout(timer);
}

interface PosterCardProps {
  cardKey: string;
  group: GroupedGameEntry;
  game: UnifiedGameEntry;
  focused: boolean;
  dynamicAmbientLighting: boolean;
  onHoverKey: (key: string) => void;
  onSelectKey: (key: string) => void;
  onOpenDetail: (item: DisplayGroupItem) => void;
  onArchiveGame: (game: GameEntry) => void;
  onRestoreArchivePath: (path: string) => void;
}

const PosterCard = memo(function PosterCard({
  cardKey,
  group,
  game,
  focused,
  dynamicAmbientLighting,
  onHoverKey,
  onSelectKey,
  onOpenDetail,
  onArchiveGame,
  onRestoreArchivePath,
}: PosterCardProps) {
  const { t } = useTranslation();
  const cardRef = useRef<HTMLElement | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const cancelIdleRef = useRef<(() => void) | null>(null);

  const [isNearViewport, setIsNearViewport] = useState(
    () => typeof IntersectionObserver === "undefined",
  );

  const coverSourceMeta = game.metadata?.coverPath
    ? game.metadata
    : group.copies.find((c) => c.metadata?.coverPath)?.metadata ?? game.metadata;
  const coverPath = coverSourceMeta?.coverPath ?? null;
  const artPath =
    coverPath ??
    game.metadata?.heroPath ??
    game.metadata?.iconPath ??
    group.copies.find((c) => c.metadata?.heroPath || c.metadata?.iconPath)?.metadata?.heroPath ??
    null;

  const [cardPalette, setCardPalette] = useState<AmbientPalette | null>(() =>
    getCachedAmbientPalette(artPath),
  );

  useEffect(() => {
    setCardPalette(getCachedAmbientPalette(artPath));
  }, [artPath]);

  useEffect(() => {
    if (isNearViewport || !cardRef.current || typeof IntersectionObserver === "undefined") {
      return;
    }
    const node = cardRef.current;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setIsNearViewport(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [isNearViewport]);

  useEffect(() => {
    return () => {
      cancelIdleRef.current?.();
    };
  }, []);

  const coverUrl = useCachedImageDataUrl(isNearViewport ? coverPath : null);
  const [imgFailed, setImgFailed] = useState(false);
  const [detectedLandscape, setDetectedLandscape] = useState(false);
  useEffect(() => {
    setImgFailed(false);
    setDetectedLandscape(false);
  }, [coverUrl]);
  const firstShelf = game.shelfArchives[0];
  const isLandscapeCover =
    coverSourceMeta?.coverAspect === "landscape" ||
    (coverSourceMeta?.coverAspect !== "portrait" && detectedLandscape);
  const badges =
    group.storeBadges.length > 0
      ? group.storeBadges
      : [
          {
            store: game.store,
            gameKey: `${game.store}:${game.storeAppId}`,
            status: game.status.installed
              ? ("installed" as const)
              : game.status.archivedOnShelf
                ? ("archived_on_shelf" as const)
                : ("owned_cloud_only" as const),
            isPrimary: true,
          },
        ];
  const storeTooltip = badges
    .map((b) => `${t(`stores.${b.store}`)} (${badgeStatusLabel(b, t)})`)
    .join(t("views.library.storeBadgeTooltipSep"));

  // Fallback extraction when coverPath is absent but hero/icon artwork exists
  useEffect(() => {
    if (!dynamicAmbientLighting || !isNearViewport || coverPath || !artPath || cardPalette) {
      return;
    }
    let cancelled = false;
    void resolveCachedImageDataUrl(artPath).then((dataUrl) => {
      if (cancelled || !dataUrl) return;
      void extractAmbientPalette(dataUrl, artPath).then((palette) => {
        if (!cancelled) setCardPalette(palette);
      });
    });
    return () => {
      cancelled = true;
    };
  }, [dynamicAmbientLighting, isNearViewport, coverPath, artPath, cardPalette]);

  const handleImgLoad = () => {
    const img = imgRef.current;
    if (img && img.naturalWidth > img.naturalHeight * 1.12) {
      setDetectedLandscape(true);
    }
    if (!dynamicAmbientLighting || !artPath || cardPalette) return;
    if (!img) return;
    cancelIdleRef.current?.();
    cancelIdleRef.current = scheduleIdleWork(() => {
      const extracted = extractPaletteFromImageElement(img, artPath);
      if (extracted) {
        setCardPalette(extracted);
      }
    });
  };

  const ensurePaletteOnInteract = () => {
    if (!dynamicAmbientLighting || !artPath || cardPalette) return;
    const cached = getCachedAmbientPalette(artPath);
    if (cached) {
      setCardPalette(cached);
      return;
    }
    const img = imgRef.current;
    if (img && img.complete && img.naturalWidth > 0) {
      const extracted = extractPaletteFromImageElement(img, artPath);
      if (extracted) {
        setCardPalette(extracted);
      }
    }
  };

  const cardStyle =
    dynamicAmbientLighting && cardPalette
      ? ({
          "--card-primary": cardPalette.primaryRgb,
          "--card-glow": cardPalette.glowRgb,
        } as CSSProperties)
      : undefined;

  return (
    <article
      ref={cardRef}
      style={cardStyle}
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => {
        ensurePaletteOnInteract();
        onHoverKey(cardKey);
      }}
      onFocus={() => {
        ensurePaletteOnInteract();
        onHoverKey(cardKey);
      }}
      className="game-poster-card group relative flex flex-col overflow-hidden rounded-md border bg-[#111318]"
    >
      <button
        type="button"
        onClick={() => {
          ensurePaletteOnInteract();
          onSelectKey(cardKey);
          onOpenDetail({ group, displayCopy: game });
        }}
        className="relative aspect-[2/3] w-full overflow-hidden bg-[#181B22] text-left focus:outline-none"
      >
        {/* Top-right vector store emblem badge pill (single & multi-store) */}
        <div
          data-testid="card-store-badges"
          title={storeTooltip}
          aria-label={storeTooltip}
          className="pointer-events-none absolute right-2 top-2 z-20 flex items-center gap-1 rounded-sm border border-white/10 bg-[#090A0D]/85 px-1.5 py-1 backdrop-blur-sm"
        >
          {badges.map((badge) => {
            const isActiveCopy = badge.store === game.store;
            const tone =
              badge.status === "installed"
                ? isActiveCopy
                  ? "bg-amber-500/15 text-amber-300 ring-1 ring-amber-400/70"
                  : "text-emerald-300"
                : badge.status === "archived_on_shelf"
                  ? isActiveCopy
                    ? "text-amber-300 ring-1 ring-amber-400/60"
                    : "text-amber-300/85"
                  : isActiveCopy
                    ? "text-zinc-100 ring-1 ring-white/30"
                    : "text-zinc-400/75 opacity-75";
            return (
              <span
                key={badge.gameKey}
                data-badge-store={badge.store}
                data-badge-status={badge.status}
                className={`inline-flex items-center justify-center rounded-[3px] p-0.5 ${tone}`}
              >
                <StoreIcon store={badge.store} size={13} />
              </span>
            );
          })}
        </div>
        {coverUrl && !imgFailed ? (
          isLandscapeCover ? (
            <>
              <img
                src={coverUrl}
                alt=""
                aria-hidden="true"
                decoding="async"
                loading="lazy"
                className="pointer-events-none absolute inset-0 h-full w-full scale-110 object-cover opacity-45 blur-md"
              />
              <img
                ref={imgRef}
                src={coverUrl}
                alt={game.title}
                decoding="async"
                loading="lazy"
                onLoad={handleImgLoad}
                onError={() => setImgFailed(true)}
                className="relative z-10 h-full w-full object-contain p-1.5 drop-shadow-[0_6px_16px_rgba(0,0,0,0.85)]"
              />
            </>
          ) : (
            <img
              ref={imgRef}
              src={coverUrl}
              alt={game.title}
              decoding="async"
              loading="lazy"
              onLoad={handleImgLoad}
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          )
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
            <span className="inline-flex items-center gap-1 rounded-sm border border-sky-400/35 bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-sky-200">
              <Cloud className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.notInstalled")}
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
            {group.copies.length > 1 ? ` (+${group.copies.length - 1})` : ""}
            {game.sizeBytes > 0 ? ` · ${formatBytes(game.sizeBytes)}` : ""}
          </p>
        </div>

        {game.installedGame && isGameArchivable(game) ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onArchiveGame(game.installedGame!);
            }}
            aria-label={`${t("views.library.archiveAction")}: ${game.title}`}
            title={t("views.library.archiveAction")}
            className="shrink-0 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-1 font-mono text-[10px] font-bold uppercase text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
          >
            <Archive className="h-3 w-3" aria-hidden="true" />
          </button>
        ) : firstShelf ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onRestoreArchivePath(firstShelf.archivePath);
            }}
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
});

export function LibraryView({
  groupedGames,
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
  const { t } = useTranslation();
  const [storeFilter, setStoreFilter] = useState<"all" | StoreKind>("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<"title" | "size">("title");
  const [showManualForm, setShowManualForm] = useState(false);
  const [focusedKey, setFocusedKey] = useState<string>("");
  const [detailState, setDetailState] = useState<DisplayGroupItem | null>(null);
  const [fixMatchGame, setFixMatchGame] = useState<UnifiedGameEntry | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const hoverTimerRef = useRef<number | null>(null);

  const [manualTitle, setManualTitle] = useState("");
  const [manualPath, setManualPath] = useState("");
  const [manualExe, setManualExe] = useState("");
  const [manualVersion, setManualVersion] = useState("");
  const [manualError, setManualError] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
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
          if (statusFilter === "cloud" && !displayCopy.status.ownedCloudOnly) continue;
        } else {
          if (statusFilter === "installed" && !group.hasInstalledCopy) continue;
          if (statusFilter === "shelf" && !group.hasArchivedCopy) continue;
          if (
            statusFilter === "cloud" &&
            (group.hasInstalledCopy ||
              group.hasArchivedCopy ||
              !group.copies.some((c) => c.status.ownedCloudOnly))
          ) {
            continue;
          }
        }
      }

      if (
        q &&
        !group.copies.some(
          (c) =>
            c.title.toLowerCase().includes(q) || c.storeAppId.toLowerCase().includes(q),
        )
      ) {
        continue;
      }

      items.push({ group, displayCopy });
    }

    return items.sort((a, b) =>
      sortBy === "size"
        ? b.displayCopy.sizeBytes - a.displayCopy.sizeBytes
        : a.displayCopy.title.localeCompare(b.displayCopy.title),
    );
  }, [groupedGames, storeFilter, statusFilter, search, sortBy]);

  const focusedItem = useMemo(
    () =>
      filtered.find((item) => gameKey(item.displayCopy) === focusedKey) ??
      filtered[0] ??
      null,
    [filtered, focusedKey],
  );
  const focusedGame = focusedItem?.displayCopy ?? null;
  const focusedGameKey = focusedGame ? gameKey(focusedGame) : "";

  useEffect(() => {
    if (!focusedItem) return;
    const g = focusedItem.displayCopy;
    const art =
      g.metadata?.coverPath ??
      g.metadata?.heroPath ??
      g.metadata?.iconPath ??
      focusedItem.group.copies.find((c) => c.metadata?.coverPath || c.metadata?.heroPath)
        ?.metadata?.coverPath ??
      null;
    onFocusGame(g.title, g.store, g.storeAppId, art);
  }, [focusedItem, onFocusGame]);

  useEffect(() => {
    return () => {
      if (hoverTimerRef.current !== null) {
        window.clearTimeout(hoverTimerRef.current);
      }
    };
  }, []);

  const handleHoverKey = useCallback((k: string) => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
    }
    hoverTimerRef.current = window.setTimeout(() => {
      setFocusedKey(k);
      hoverTimerRef.current = null;
    }, 140);
  }, []);

  const handleSelectKey = useCallback((k: string) => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
    setFocusedKey(k);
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
      } else if (e.key === "Enter" && focusedItem && target === document.body) {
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

  const focusedMergedMeta = useMemo(
    () =>
      focusedItem
        ? mergeGroupMetadata(focusedItem.displayCopy, focusedItem.group.copies)
        : null,
    [focusedItem],
  );
  const heroArtUrl = useCachedImageDataUrl(
    focusedMergedMeta?.heroPath ?? focusedMergedMeta?.coverPath,
  );
  const logoUrl = useCachedImageDataUrl(focusedMergedMeta?.logoPath);
  const [heroFailed, setHeroFailed] = useState(false);
  const [logoFailed, setLogoFailed] = useState(false);
  useEffect(() => {
    setHeroFailed(false);
  }, [heroArtUrl]);
  useEffect(() => {
    setLogoFailed(false);
  }, [logoUrl]);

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

  const storeTabs: Array<"all" | StoreKind> = [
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
  const statusTabs: StatusFilter[] = ["all", "installed", "shelf", "cloud"];

  return (
    <div className="space-y-5">
      {/* Artwork-First Hero Stage */}
      {focusedGame && (
        <section
          aria-label={focusedGame.title}
          className="relative overflow-hidden rounded-md border border-white/[0.1] bg-[#111318]"
        >
          {heroArtUrl && !heroFailed ? (
            <img
              src={heroArtUrl}
              alt=""
              aria-hidden="true"
              decoding="async"
              onError={() => setHeroFailed(true)}
              className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-35"
            />
          ) : (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 bg-[radial-gradient(640px_circle_at_80%_20%,rgb(var(--ambient-glow)/0.16),transparent_65%)]"
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-[linear-gradient(90deg,#090A0D_0%,rgba(9,10,13,0.85)_55%,transparent_100%),linear-gradient(0deg,#090A0D_0%,transparent_42%)]"
          />

          <div className="relative z-10 flex flex-col justify-between gap-4 p-6 md:min-h-[220px]">
            <div className="max-w-3xl space-y-2.5">
              <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider">
                <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
                  {t(`stores.${focusedGame.store}`)}
                </span>
                {focusedMergedMeta?.releaseYear && (
                  <span className="text-zinc-300">{focusedMergedMeta.releaseYear}</span>
                )}
                {focusedMergedMeta?.developer && (
                  <span className="text-zinc-400">· {focusedMergedMeta.developer}</span>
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

              {logoUrl && !logoFailed ? (
                <img
                  src={logoUrl}
                  alt={focusedGame.title}
                  decoding="async"
                  onError={() => setLogoFailed(true)}
                  className="max-h-16 max-w-xs object-contain"
                />
              ) : (
                <h2 className="text-2xl font-extrabold tracking-tight text-white md:text-3xl">
                  {focusedGame.title}
                </h2>
              )}

              {focusedMergedMeta?.genres && focusedMergedMeta.genres.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {focusedMergedMeta.genres.slice(0, 3).map((genre) => (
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
                {focusedMergedMeta?.description || t("views.library.noHeroDescription")}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              {!isStoreArchivable(focusedGame.store) ? (
                <button
                  type="button"
                  disabled
                  className="rounded-sm border border-sky-400/25 bg-sky-500/10 px-4 py-2 text-xs text-sky-200/80"
                >
                  {t("views.library.archiveNotSupportedStoreHint")}
                </button>
              ) : focusedGame.archivalBlockedReason === "protected_xbox_package" ? (
                <button
                  type="button"
                  disabled
                  className="rounded-sm border border-amber-400/30 bg-amber-500/10 px-4 py-2 text-xs text-amber-200/85"
                >
                  {t("views.library.protectedXboxPackageHint")}
                </button>
              ) : focusedGame.installedGame ? (
                <button
                  type="button"
                  onClick={() => onArchiveGame(focusedGame.installedGame!)}
                  className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 transition-colors hover:bg-amber-400"
                >
                  <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.library.archiveAction")}
                </button>
              ) : focusedGame.shelfArchives[0] ? (
                <button
                  type="button"
                  onClick={() => onRestoreArchivePath(focusedGame.shelfArchives[0].archivePath)}
                  className="inline-flex items-center gap-2 rounded-sm bg-emerald-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 transition-colors hover:bg-emerald-400"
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

              <button
                type="button"
                onClick={() => setFixMatchGame(focusedGame)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22]/90 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400"
              >
                <Sparkles className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                {t("views.library.fixMatchButton")}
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

      {linkedAccountsCount === 0 && (statusFilter === "all" || statusFilter === "cloud") && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[#111318] px-4 py-3">
          <div className="flex items-center gap-3">
            <Cloud className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
            <div>
              <p className="text-xs font-semibold text-white">
                {t("views.library.cloudSignInCtaTitle")}
              </p>
              <p className="text-[11px] text-zinc-400">
                {t("views.library.cloudSignInCtaBody")}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onOpenAccountsSettings}
            className="rounded-sm border border-amber-500/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
          >
            {t("views.library.cloudSignInCtaButton")}
          </button>
        </div>
      )}

      {filtered.length === 0 ? (
        <div className="rounded-md border border-dashed border-white/15 bg-[#111318] p-10 text-center">
          <p className="text-sm font-semibold text-white">{t("views.library.emptyTitle")}</p>
          <p className="mt-1 text-xs text-zinc-400">{t("views.library.emptyDescription")}</p>
        </div>
      ) : (
        <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
          {filtered.map((item) => {
            const k = gameKey(item.displayCopy);
            return (
              <PosterCard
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
      )}

      {detailState && (
        <GameDetailModal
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
