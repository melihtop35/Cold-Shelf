import { Archive, HardDriveDownload, Printer, Sparkles } from "lucide-react";
import { memo, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  isStoreArchivable,
  type GameEntry,
  type GameRichMetadata,
  type GroupedGameEntry,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import { localizeBuildVersion } from "../../utils/i18nFormat";
import { personalGameCover, personalGameDescription, personalGameHero, personalGameTitle } from "../../utils/personalFilters";

interface LibraryHeroBannerProps {
  group: GroupedGameEntry;
  focusedGame: UnifiedGameEntry;
  focusedMergedMeta: GameRichMetadata | null;
  onArchiveGame: (game: GameEntry) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onOpenFixMatch: (game: UnifiedGameEntry) => void;
}

export const LibraryHeroBanner = memo(function LibraryHeroBanner({
  group,
  focusedGame,
  focusedMergedMeta,
  onArchiveGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onOpenFixMatch,
}: LibraryHeroBannerProps) {
  const { t } = useTranslation();
  const displayTitle = personalGameTitle(group, focusedGame);
  const displayDescription = personalGameDescription(group, focusedMergedMeta?.description);
  const heroArtUrl = useCachedImageDataUrl(
    personalGameHero(group, focusedMergedMeta?.heroPath ?? personalGameCover(group, focusedMergedMeta?.coverPath)),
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

  return (
    <section
      data-cs-part="library-hero"
      aria-label={displayTitle}
      className="relative overflow-hidden rounded-md border border-white/[0.1] bg-[color:var(--surface-panel)]"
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
        className="pointer-events-none absolute inset-0 bg-[linear-gradient(90deg,var(--surface-base)_0%,color-mix(in_srgb,var(--surface-base)_85%,transparent)_55%,transparent_100%),linear-gradient(0deg,var(--surface-base)_0%,transparent_42%)]"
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
              ·{" "}
              {t("views.library.buildLabel", {
                version: localizeBuildVersion(t, focusedGame.buildVersion),
              })}
            </span>
          </div>

          {logoUrl && !logoFailed && displayTitle === focusedGame.title ? (
            <img
              src={logoUrl}
              alt={displayTitle}
              decoding="async"
              onError={() => setLogoFailed(true)}
              className="max-h-16 max-w-xs object-contain"
            />
          ) : (
            <h2 className="text-2xl font-extrabold tracking-tight text-white md:text-3xl">
              {displayTitle}
            </h2>
          )}

          {focusedMergedMeta?.genres && focusedMergedMeta.genres.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {focusedMergedMeta.genres.slice(0, 3).map((genre) => (
                <span
                  key={genre}
                  className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)]/90 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300"
                >
                  {genre}
                </span>
              ))}
            </div>
          )}

          <p className="line-clamp-2 max-w-2xl text-xs leading-relaxed text-zinc-300">
            {displayDescription || t("views.library.noHeroDescription")}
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
          ) : focusedGame.archivalBlockedReason === "single_file_rom" ? (
            <button
              type="button"
              disabled
              className="rounded-sm border border-amber-400/30 bg-amber-500/10 px-4 py-2 text-xs text-amber-200/85"
            >
              {t("views.library.singleFileRomArchiveHint")}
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
              onClick={() =>
                onRestoreArchivePath(focusedGame.shelfArchives[0].archivePath)
              }
              className="inline-flex items-center gap-2 rounded-sm bg-emerald-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 transition-colors hover:bg-emerald-400"
            >
              <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.library.restoreAction")}
            </button>
          ) : (
            <button
              type="button"
              disabled
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-4 py-2 text-xs text-zinc-500"
            >
              {t("views.library.archiveDisabledHint")}
            </button>
          )}

          {focusedGame.shelfArchives[0] && focusedGame.installedGame && (
            <button
              type="button"
              onClick={() =>
                onRestoreArchivePath(focusedGame.shelfArchives[0].archivePath)
              }
              className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
            >
              <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.library.restoreAction")}
            </button>
          )}

          <button
            type="button"
            onClick={() => onPrintBoxArt(focusedGame)}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)]/90 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
          >
            <Printer className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.shelf.printArtAction")}
          </button>

          <button
            type="button"
            onClick={() => onOpenFixMatch(focusedGame)}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)]/90 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400"
          >
            <Sparkles className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
            {t("views.library.fixMatchButton")}
          </button>
        </div>
      </div>
    </section>
  );
});
