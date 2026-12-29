import { Archive, ChevronRight, Cloud, Disc3, HardDrive, HardDriveDownload } from "lucide-react";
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
import { getCachedAmbientPalette, type AmbientPalette } from "../../utils/ambientPalette";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import { localizeMediaLabel } from "../../utils/i18nFormat";
import { personalGameCover, personalGameTitle } from "../../utils/personalFilters";
import { StoreIcon } from "../StoreIcon";
import type { DisplayGroupItem } from "./types";

interface GameListRowProps {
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

export const GameListRow = memo(function GameListRow({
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
}: GameListRowProps) {
  const { t } = useTranslation();
  const displayTitle = personalGameTitle(group, game);
  const rowRef = useRef<HTMLElement | null>(null);
  const [isNearViewport, setIsNearViewport] = useState(
    () => typeof IntersectionObserver === "undefined",
  );

  const mergedMeta = mergeGroupMetadata(game, group.copies);
  const coverPath = personalGameCover(group, mergedMeta?.coverPath ?? mergedMeta?.iconPath);
  const coverUrl = useCachedImageDataUrl(isNearViewport ? coverPath : null);
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [coverUrl]);

  useEffect(() => {
    if (isNearViewport || !rowRef.current || typeof IntersectionObserver === "undefined") {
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
    observer.observe(rowRef.current);
    return () => observer.disconnect();
  }, [isNearViewport]);

  const cardPalette: AmbientPalette | null = getCachedAmbientPalette(coverPath);
  const firstShelf = game.shelfArchives[0];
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

  const rowStyle =
    dynamicAmbientLighting && cardPalette
      ? ({
          "--card-primary": cardPalette.primaryRgb,
          "--card-glow": cardPalette.glowRgb,
        } as CSSProperties)
      : undefined;

  return (
    <article
      ref={rowRef}
      style={rowStyle}
      data-card-key={cardKey}
      data-card-variant="list"
      data-focused={focused ? "true" : undefined}
      onMouseEnter={() => onHoverKey(cardKey)}
      onFocus={() => onHoverKey(cardKey)}
      className="game-poster-card flex items-center justify-between gap-3 rounded-md border bg-[color:var(--surface-panel)] px-3 py-2"
    >
      <button
        type="button"
        onClick={() => {
          onSelectKey(cardKey);
          onOpenDetail({ group, displayCopy: game });
        }}
        className="flex min-w-0 flex-1 items-center gap-3 text-left focus:outline-none"
      >
        {/* Thumbnail */}
        <div className="h-14 w-10 shrink-0 overflow-hidden rounded-xs border border-white/10 bg-[color:var(--surface-plate)]">
          {coverUrl && !imgFailed ? (
            <img
              src={coverUrl}
              alt={displayTitle}
              decoding="async"
              loading="lazy"
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center font-mono text-[10px] font-bold uppercase text-amber-400/80">
              {displayTitle.slice(0, 2)}
            </div>
          )}
        </div>

        {/* Title & secondary info */}
        <div className="min-w-0 flex-1">
          <h3 title={displayTitle} className="truncate text-sm font-semibold text-white">
            {displayTitle}
          </h3>
          <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-400">
            {t(`stores.${game.store}`)}
            {group.copies.length > 1 ? ` (+${group.copies.length - 1})` : ""}
            {mergedMeta?.developer ? ` · ${mergedMeta.developer}` : ""}
            {mergedMeta?.releaseYear ? ` · ${mergedMeta.releaseYear}` : ""}
          </p>
        </div>

        {/* Store badges */}
        <div
          data-testid="card-store-badges"
          className="hidden items-center gap-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-1.5 py-1 sm:flex"
        >
          {badges.map((badge) => (
            <span
              key={badge.gameKey}
              className={`inline-flex items-center justify-center rounded-[3px] p-0.5 ${
                badge.store === game.store ? "text-amber-300" : "text-zinc-500"
              }`}
            >
              <StoreIcon store={badge.store} size={13} />
            </span>
          ))}
        </div>

        {/* Status pill */}
        <div className="hidden shrink-0 md:block">
          {game.status.archivedOnShelf && firstShelf ? (
            <span
              data-testid="card-shelf-badge"
              title={t("views.library.statusBadges.onShelf", {
                media: localizeMediaLabel(t, firstShelf.mediaLabel),
              })}
              aria-label={t("views.library.statusBadges.onShelf", {
                media: localizeMediaLabel(t, firstShelf.mediaLabel),
              })}
              className="inline-flex items-center gap-1 whitespace-nowrap rounded-sm border border-amber-500/45 bg-amber-500/15 px-2 py-0.5 font-mono text-[10px] font-bold uppercase text-amber-200"
            >
              <Disc3 className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              <span>{t("views.library.copyStatusOnShelf")}</span>
            </span>
          ) : game.status.installed ? (
            <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-2 py-0.5 font-mono text-[10px] font-bold uppercase text-emerald-300">
              <HardDrive className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.installed")}
            </span>
          ) : game.gamePassCatalog && !game.status.ownedCloudOnly ? (
            <span className="rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold uppercase text-emerald-200">
              {t("views.library.copyStatusGamePass")}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 rounded-sm border border-sky-400/35 bg-sky-500/10 px-2 py-0.5 font-mono text-[10px] font-semibold uppercase text-sky-200">
              <Cloud className="h-2.5 w-2.5" aria-hidden="true" />
              {t("views.library.statusBadges.notInstalled")}
            </span>
          )}
        </div>

        {/* Size */}
        <span className="hidden w-24 shrink-0 text-right font-mono text-xs text-zinc-300 lg:inline-block">
          {game.sizeBytes > 0 ? formatBytes(game.sizeBytes) : "—"}
        </span>
      </button>

      {/* Quick actions */}
      <div className="flex shrink-0 items-center gap-1.5">
        {game.installedGame && isGameArchivable(game) ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onArchiveGame(game.installedGame!);
            }}
            aria-label={`${t("views.library.archiveAction")}: ${displayTitle}`}
            title={t("views.library.archiveAction")}
            className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-2.5 py-1.5 font-mono text-[10px] font-bold uppercase text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
          >
            <Archive className="h-3.5 w-3.5" aria-hidden="true" />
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
            className="rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2.5 py-1.5 font-mono text-[10px] font-bold uppercase text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
          >
            <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        ) : null}

        <button
          type="button"
          onClick={() => {
            onSelectKey(cardKey);
            onOpenDetail({ group, displayCopy: game });
          }}
          aria-label={displayTitle}
          className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] p-1.5 text-zinc-400 hover:border-amber-400/50 hover:text-white"
        >
          <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>
    </article>
  );
});
