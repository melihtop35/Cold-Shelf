import { Archive, Cloud, Disc3, HardDrive, HardDriveDownload, Printer } from "lucide-react";
import { memo, useEffect, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  isGameArchivable,
  mergeGroupMetadata,
  type GameEntry,
  type GroupedGameEntry,
  type UnifiedGameEntry,
} from "../../types/ipc";
import {
  extractAmbientPalette,
  extractPaletteFromImageElement,
  getCachedAmbientPalette,
  type AmbientPalette,
} from "../../utils/ambientPalette";
import { resolveCachedImageDataUrl, useCachedImageDataUrl } from "../../utils/artworkCache";
import { localizeBuildVersion, localizeMediaLabel } from "../../utils/i18nFormat";
import { personalGameCover, personalGameDescription, personalGameHero, personalGameTitle } from "../../utils/personalFilters";
import { GameArtworkFallback } from "../GameArtworkFallback";
import { StoreIcon } from "../StoreIcon";
import type { DisplayGroupItem } from "./types";

interface GameShowcaseCardProps {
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
  onPrintBoxArt?: (game: UnifiedGameEntry) => void;
}

export const GameShowcaseCard = memo(function GameShowcaseCard({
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
  onPrintBoxArt,
}: GameShowcaseCardProps) {
  const { t } = useTranslation();
  const cardRef = useRef<HTMLElement | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const [isNearViewport, setIsNearViewport] = useState(
    () => typeof IntersectionObserver === "undefined",
  );

  const mergedMeta = mergeGroupMetadata(game, group.copies);
  const displayTitle = personalGameTitle(group, game);
  const displayDescription = personalGameDescription(group, mergedMeta?.description);
  const coverPath = personalGameCover(group, mergedMeta?.coverPath);
  const heroPath = personalGameHero(group, mergedMeta?.heroPath ?? coverPath);
  const artPath = heroPath ?? coverPath ?? mergedMeta?.iconPath ?? null;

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
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setIsNearViewport(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(cardRef.current);
    return () => observer.disconnect();
  }, [isNearViewport]);

  const bannerUrl = useCachedImageDataUrl(isNearViewport ? heroPath : null);
  const thumbUrl = useCachedImageDataUrl(isNearViewport ? coverPath : null);
  const [bannerFailed, setBannerFailed] = useState(false);

  useEffect(() => {
    setBannerFailed(false);
  }, [bannerUrl]);

  useEffect(() => {
    if (!dynamicAmbientLighting || !isNearViewport || !artPath || cardPalette) return;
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
  }, [dynamicAmbientLighting, isNearViewport, artPath, cardPalette]);

  const handleBannerLoad = () => {
    const img = imgRef.current;
    if (!dynamicAmbientLighting || !artPath || cardPalette || !img) return;
    const extracted = extractPaletteFromImageElement(img, artPath);
    if (extracted) setCardPalette(extracted);
  };

  const firstShelf = game.shelfArchives[0];
  const fullShelfLabel = firstShelf
    ? t("views.library.statusBadges.onShelf", {
        media: localizeMediaLabel(t, firstShelf.mediaLabel),
      })
    : "";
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
      data-card-key={cardKey}
      data-card-variant="card"
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => onHoverKey(cardKey)}
      onFocus={() => onHoverKey(cardKey)}
      className="game-poster-card group flex flex-col overflow-hidden rounded-md border bg-[color:var(--surface-panel)]"
    >
      <button
        type="button"
        onClick={() => {
          onSelectKey(cardKey);
          onOpenDetail({ group, displayCopy: game });
        }}
        className="relative flex flex-1 flex-col text-left focus:outline-none"
      >
        {/* Wide 16:9 hero artwork stage */}
        <div className="relative aspect-[16/9] w-full overflow-hidden bg-[color:var(--surface-plate)]">
          {bannerUrl && !bannerFailed ? (
            <img
              ref={imgRef}
              src={bannerUrl}
              alt={displayTitle}
              decoding="async"
              loading="lazy"
              onLoad={handleBannerLoad}
              onError={() => setBannerFailed(true)}
              className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
            />
          ) : (
            <GameArtworkFallback
              title={displayTitle}
              store={game.store}
              variant="showcase"
              showTitle={false}
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[color:var(--surface-panel)] via-[color:var(--surface-base)]/35 to-transparent"
          />

          {/* Top-right store badges */}
          <div
            data-testid="card-store-badges"
            className="pointer-events-none absolute right-2.5 top-2.5 z-10 flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/85 px-1.5 py-1 backdrop-blur-sm"
          >
            {badges.map((badge) => (
              <span
                key={badge.gameKey}
                className={`inline-flex items-center justify-center rounded-[3px] p-0.5 ${
                  badge.store === game.store ? "text-amber-300" : "text-zinc-400"
                }`}
              >
                <StoreIcon store={badge.store} size={13} />
              </span>
            ))}
          </div>

          {/* Bottom-left mini cover + status badge */}
          <div className="absolute inset-x-3 bottom-2.5 z-10 flex items-end justify-between gap-2">
            <div className="flex min-w-0 items-end gap-2.5">
              {thumbUrl && (
                <img
                  src={thumbUrl}
                  alt=""
                  aria-hidden="true"
                  className="hidden h-14 w-10 shrink-0 rounded-xs border border-white/20 object-cover shadow-lg sm:block"
                />
              )}
              <div className="min-w-0">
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
                  <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-emerald-300">
                    <HardDrive className="h-2.5 w-2.5" aria-hidden="true" />
                    {t("views.library.statusBadges.installed")}
                  </span>
                ) : game.gamePassCatalog && !game.status.ownedCloudOnly ? (
                  <span className="rounded-sm border border-emerald-500/45 bg-emerald-500/20 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-emerald-200">
                    {t("views.library.copyStatusGamePass")}
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 rounded-sm border border-sky-400/35 bg-sky-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-sky-200">
                    <Cloud className="h-2.5 w-2.5" aria-hidden="true" />
                    {t("views.library.statusBadges.notInstalled")}
                  </span>
                )}
              </div>
            </div>
            {game.sizeBytes > 0 && (
              <span className="shrink-0 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/85 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-zinc-200">
                {formatBytes(game.sizeBytes)}
              </span>
            )}
          </div>
        </div>

        {/* Metadata body */}
        <div className="flex flex-1 flex-col justify-between gap-2 p-3.5">
          <div className="space-y-1.5">
            <h3 title={displayTitle} className="line-clamp-1 text-sm font-bold text-white">
              {displayTitle}
            </h3>
            <p className="flex flex-wrap items-center gap-x-2 gap-y-0.5 font-mono text-[10px] text-zinc-400">
              <span className="text-amber-300/90">{t(`stores.${game.store}`)}</span>
              {group.copies.length > 1 && <span>(+{group.copies.length - 1})</span>}
              {mergedMeta?.releaseYear && <span>· {mergedMeta.releaseYear}</span>}
              {mergedMeta?.developer && <span className="truncate">· {mergedMeta.developer}</span>}
              <span>
                ·{" "}
                {t("views.library.buildLabel", {
                  version: localizeBuildVersion(t, game.buildVersion),
                })}
              </span>
            </p>
            <p className="line-clamp-2 text-xs leading-relaxed text-zinc-400">
              {displayDescription || t("views.library.noHeroDescription")}
            </p>
          </div>

          {mergedMeta?.genres && mergedMeta.genres.length > 0 && (
            <div className="flex flex-wrap gap-1 pt-0.5">
              {mergedMeta.genres.slice(0, 3).map((genre) => (
                <span
                  key={genre}
                  className="rounded-xs border border-white/10 bg-[color:var(--surface-plate)] px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-wider text-zinc-300"
                >
                  {genre}
                </span>
              ))}
            </div>
          )}
        </div>
      </button>

      {/* Card footer quick actions */}
      <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] bg-[#0D0F14] px-3.5 py-2">
        <span className="font-mono text-[10px] text-zinc-500">
          {group.copies.length > 1
            ? t("views.library.viewModes.multiCopyCount", { count: group.copies.length })
            : t(`stores.${game.store}`)}
        </span>
        <div className="flex items-center gap-1.5">
          {onPrintBoxArt && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onPrintBoxArt(game);
              }}
              aria-label={`${t("views.shelf.printArtAction")}: ${displayTitle}`}
              title={t("views.shelf.printArtAction")}
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 font-mono text-[10px] text-zinc-300 hover:border-amber-400 hover:text-white"
            >
              <Printer className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
          {game.installedGame && isGameArchivable(game) ? (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onArchiveGame(game.installedGame!);
              }}
              aria-label={`${t("views.library.archiveAction")}: ${displayTitle}`}
              title={t("views.library.archiveAction")}
              className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 font-mono text-[10px] font-bold uppercase text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
            >
              <Archive className="h-3 w-3" aria-hidden="true" />
              <span>{t("views.library.viewModes.archiveShort")}</span>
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
              className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2.5 py-1 font-mono text-[10px] font-bold uppercase text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
            >
              <HardDriveDownload className="h-3 w-3" aria-hidden="true" />
              <span>{t("views.library.viewModes.restoreShort")}</span>
            </button>
          ) : null}
        </div>
      </div>
    </article>
  );
});
