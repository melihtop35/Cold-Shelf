import { Archive, Cloud, Disc3, HardDrive, HardDriveDownload } from "lucide-react";
import { memo, useEffect, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  isGameArchivable,
  type GameEntry,
  type GroupedGameEntry,
  type StoreBadgeInfo,
  type UnifiedGameEntry,
} from "../../types/ipc";
import {
  extractAmbientPalette,
  extractPaletteFromImageElement,
  getCachedAmbientPalette,
  type AmbientPalette,
} from "../../utils/ambientPalette";
import { resolveCachedImageDataUrl, useCachedImageDataUrl } from "../../utils/artworkCache";
import { localizeMediaLabel } from "../../utils/i18nFormat";
import { personalGameCover, personalGameHero, personalGameTitle } from "../../utils/personalFilters";
import { GameArtworkFallback } from "../GameArtworkFallback";
import { StoreIcon } from "../StoreIcon";
import type { DisplayGroupItem } from "./types";

function badgeStatusLabel(
  badge: StoreBadgeInfo,
  t: (key: string) => string,
): string {
  if (badge.status === "installed") return t("views.library.copyStatusInstalled");
  if (badge.status === "archived_on_shelf") return t("views.library.copyStatusOnShelf");
  if (badge.status === "game_pass_catalog") return t("views.library.copyStatusGamePass");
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

export const GamePosterCard = memo(function GamePosterCard({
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
  const displayTitle = personalGameTitle(group, game);
  const cardRef = useRef<HTMLElement | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const cancelIdleRef = useRef<(() => void) | null>(null);

  const [isNearViewport, setIsNearViewport] = useState(
    () => typeof IntersectionObserver === "undefined",
  );

  const coverSourceMeta = game.metadata?.coverPath
    ? game.metadata
    : group.copies.find((c) => c.metadata?.coverPath)?.metadata ?? game.metadata;
  const personalCover = personalGameCover(group);
  const coverPath = personalCover ?? coverSourceMeta?.coverPath ?? null;
  const artPath =
    coverPath ??
    personalGameHero(group, game.metadata?.heroPath) ??
    game.metadata?.iconPath ??
    group.copies.find((c) => c.metadata?.heroPath || c.metadata?.iconPath)?.metadata
      ?.heroPath ??
    null;

  const [cardPalette, setCardPalette] = useState<AmbientPalette | null>(() =>
    getCachedAmbientPalette(artPath),
  );

  useEffect(() => {
    setCardPalette(getCachedAmbientPalette(artPath));
  }, [artPath]);

  useEffect(() => {
    if (
      isNearViewport ||
      !cardRef.current ||
      typeof IntersectionObserver === "undefined"
    ) {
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
  const fullShelfLabel = firstShelf
    ? t("views.library.statusBadges.onShelf", {
        media: localizeMediaLabel(t, firstShelf.mediaLabel),
      })
    : "";
  const storeLabel = `${t(`stores.${game.store}`)}${group.copies.length > 1 ? ` (+${group.copies.length - 1})` : ""}`;
  const sizeLabel = game.sizeBytes > 0 ? formatBytes(game.sizeBytes) : null;
  const fullSubline = sizeLabel ? `${storeLabel} · ${sizeLabel}` : storeLabel;
  const isLandscapeCover =
    (!personalCover && coverSourceMeta?.coverAspect === "landscape") ||
    ((personalCover || coverSourceMeta?.coverAspect !== "portrait") && detectedLandscape);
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
                : game.gamePassCatalog && !game.status.ownedCloudOnly
                  ? ("game_pass_catalog" as const)
                : ("owned_cloud_only" as const),
            isPrimary: true,
          },
        ];
  const storeTooltip = badges
    .map((b) => `${t(`stores.${b.store}`)} (${badgeStatusLabel(b, t)})`)
    .join(t("views.library.storeBadgeTooltipSep"));

  // Fallback extraction when coverPath is absent but hero/icon artwork exists
  useEffect(() => {
    if (
      !dynamicAmbientLighting ||
      !isNearViewport ||
      coverPath ||
      !artPath ||
      cardPalette
    ) {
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
      data-cs-part="game-card"
      data-card-key={cardKey}
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => {
        ensurePaletteOnInteract();
        onHoverKey(cardKey);
      }}
      onFocus={() => {
        ensurePaletteOnInteract();
        onHoverKey(cardKey);
      }}
      className="game-poster-card group relative flex flex-col overflow-hidden rounded-md border bg-[color:var(--surface-panel)]"
    >
      <button
        type="button"
        onClick={() => {
          ensurePaletteOnInteract();
          onSelectKey(cardKey);
          onOpenDetail({ group, displayCopy: game });
        }}
        className="relative aspect-[2/3] w-full overflow-hidden bg-[color:var(--surface-plate)] text-left focus:outline-none"
      >
        {/* Top-right vector store emblem badge pill (single & multi-store) */}
        <div
          data-testid="card-store-badges"
          title={storeTooltip}
          aria-label={storeTooltip}
          className="pointer-events-none absolute right-2 top-2 z-20 flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/85 px-1.5 py-1 backdrop-blur-sm"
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
        {group.copies.some((copy) => copy.gamePassCatalog) &&
          (game.status.installed || game.status.archivedOnShelf || game.status.ownedCloudOnly) && (
            <span className="absolute left-2 top-2 z-20 rounded-sm border border-emerald-500/45 bg-[color:var(--surface-base)]/90 px-1.5 py-1 font-mono text-[10px] text-emerald-200">
              {t("views.library.copyStatusGamePass")}
            </span>
          )}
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
                alt={displayTitle}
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
              alt={displayTitle}
              decoding="async"
              loading="lazy"
              onLoad={handleImgLoad}
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          )
        ) : (
          <GameArtworkFallback
            title={displayTitle}
            store={game.store}
            variant="poster"
            metaText={
              game.sizeBytes > 0
                ? formatBytes(game.sizeBytes)
                : game.gamePassCatalog && !game.status.ownedCloudOnly
                  ? t("views.library.copyStatusGamePass")
                  : t("views.library.statusBadges.cloudOnly")
            }
          />
        )}

        {/* Minimal corner hardware status pill */}
        <div className="absolute inset-x-0 bottom-0 flex items-center justify-between gap-1 bg-gradient-to-t from-black/95 via-black/65 to-transparent px-2.5 pb-2 pt-6">
          {game.status.archivedOnShelf && firstShelf ? (
            <span
              data-testid="card-shelf-badge"
              title={fullShelfLabel}
              aria-label={fullShelfLabel}
              className="inline-flex max-w-full items-center gap-1 whitespace-nowrap rounded-sm border border-amber-500/45 bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-amber-200"
            >
              <Disc3 className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              <span className="truncate">{t("views.library.copyStatusOnShelf")}</span>
            </span>
          ) : game.status.installed ? (
            <span className="inline-flex items-center gap-1 whitespace-nowrap rounded-sm border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-emerald-300">
              <HardDrive className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              {t("views.library.statusBadges.installed")}
            </span>
          ) : game.gamePassCatalog && !game.status.ownedCloudOnly ? (
            <span className="whitespace-nowrap rounded-sm border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-emerald-200">
              {t("views.library.copyStatusGamePass")}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 whitespace-nowrap rounded-sm border border-sky-400/35 bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-sky-200">
              <Cloud className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              {t("views.library.statusBadges.notInstalled")}
            </span>
          )}
        </div>
      </button>

      {/* Clean tactile action strip */}
      <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] bg-[#0D0F14] px-2.5 py-2">
        <div className="min-w-0 flex-1">
          <h3 title={displayTitle} className="line-clamp-2 text-xs font-semibold text-white">{displayTitle}</h3>
          <p
            data-testid="card-subline"
            title={fullSubline}
            className="mt-0.5 flex items-center justify-between gap-1.5 font-mono text-[10px] text-zinc-300"
          >
            <span className="min-w-0 truncate text-zinc-400">{storeLabel}</span>
            {sizeLabel && (
              <span className="shrink-0 whitespace-nowrap text-zinc-300">{sizeLabel}</span>
            )}
          </p>
        </div>

        {game.installedGame && isGameArchivable(game) ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onArchiveGame(game.installedGame!);
            }}
            aria-label={`${t("views.library.archiveAction")}: ${displayTitle}`}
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
            aria-label={`${t("views.library.restoreAction")}: ${displayTitle}`}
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
