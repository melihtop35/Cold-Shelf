import {
  Archive,
  Cloud,
  Disc3,
  FolderOpen,
  HardDrive,
  HardDriveDownload,
  Lock,
  Printer,
  Play,
  Scissors,
  Sparkles,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useScrollLock } from "../hooks/useScrollLock";
import {
  formatBytes,
  isGameArchivable,
  isStoreArchivable,
  mergeGroupMetadata,
  type GroupedGameEntry,
  openPathInOs,
  openGameInStore,
  type StoreHandoff,
  type UnifiedGameEntry,
} from "../types/ipc";
import { useCachedImageDataUrl } from "../utils/artworkCache";
import { localizeBuildVersion, localizeMediaLabel } from "../utils/i18nFormat";
import { StoreIcon } from "./StoreIcon";

interface GameDetailModalProps {
  group: GroupedGameEntry;
  platform?: "windows" | "linux";
  initialCopyKey?: string;
  onClose: () => void;
  onArchiveGame: (game: NonNullable<UnifiedGameEntry["installedGame"]>) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onFixMatch: (game: UnifiedGameEntry) => void;
  onSplitCopy?: (gameKey: string) => Promise<void> | void;
}

function makeCopyKey(entry: UnifiedGameEntry): string {
  return `${entry.store}:${entry.storeAppId}`;
}

export function GameDetailModal({
  group,
  platform,
  initialCopyKey,
  onClose,
  onArchiveGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onFixMatch,
  onSplitCopy,
}: GameDetailModalProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const [selectedCopyKey, setSelectedCopyKey] = useState<string>(
    () => initialCopyKey || makeCopyKey(group.primary),
  );
  const [splitting, setSplitting] = useState(false);

  useEffect(() => {
    setSelectedCopyKey(initialCopyKey || makeCopyKey(group.primary));
  }, [group.groupId, group.primary, initialCopyKey]);

  const game =
    group.copies.find((c) => makeCopyKey(c) === selectedCopyKey) ?? group.primary;

  const displayMeta = mergeGroupMetadata(game, group.copies);

  const coverUrl = useCachedImageDataUrl(displayMeta?.coverPath);
  const heroUrl = useCachedImageDataUrl(
    displayMeta?.heroPath ?? displayMeta?.coverPath,
  );
  const logoUrl = useCachedImageDataUrl(displayMeta?.logoPath);

  const [coverFailed, setCoverFailed] = useState(false);
  const [heroFailed, setHeroFailed] = useState(false);
  const [logoFailed, setLogoFailed] = useState(false);
  const [detectedLandscape, setDetectedLandscape] = useState(false);
  const [folderError, setFolderError] = useState<string | null>(null);
  const [openingStore, setOpeningStore] = useState(false);
  const [storeResult, setStoreResult] = useState<{ key: string; error?: string; notice?: Exclude<StoreHandoff, "requested"> } | null>(null);

  useEffect(() => {
    setCoverFailed(false);
    setDetectedLandscape(false);
  }, [coverUrl]);
  useEffect(() => {
    setHeroFailed(false);
  }, [heroUrl]);
  useEffect(() => {
    setLogoFailed(false);
  }, [logoUrl]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const firstShelf = game.shelfArchives[0] ?? null;
  const activeAspect = game.metadata?.coverAspect ?? displayMeta?.coverAspect;
  const isLandscapeCover =
    activeAspect === "landscape" ||
    (activeAspect !== "portrait" && detectedLandscape);

  const statusLabel =
    game.status.archivedOnShelf && firstShelf
      ? t("views.library.statusBadges.onShelf", {
          media: localizeMediaLabel(t, firstShelf.mediaLabel),
        })
      : game.status.installed
        ? t("views.library.statusBadges.installed")
        : game.gamePassCatalog && !game.status.ownedCloudOnly
          ? t("views.library.copyStatusGamePass")
        : t("views.library.statusBadges.notInstalled");

  async function handleOpenInstallFolder() {
    if (!game.installPath) return;
    setFolderError(null);
    try {
      await openPathInOs(game.installPath);
    } catch (err) {
      setFolderError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleOpenStore() {
    const key = makeCopyKey(game);
    setStoreResult(null);
    setOpeningStore(true);
    try {
      const result = await openGameInStore(game.store, game.storeAppId, game.status.installed, game.installPath);
      setStoreResult({ key, notice: result === "requested" ? undefined : result });
    } catch (error) {
      setStoreResult({ key, error: error instanceof Error ? error.message : String(error) });
    } finally {
      setOpeningStore(false);
    }
  }

  async function handleSplitDuplicate() {
    if (!onSplitCopy || splitting) return;
    setSplitting(true);
    try {
      await onSplitCopy(makeCopyKey(game));
      onClose();
    } finally {
      setSplitting(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={game.title}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          onClose();
        }
      }}
      className="fixed inset-0 z-50 flex items-center justify-center overscroll-contain bg-black/80 p-4 backdrop-blur-sm"
    >
      <div className="relative flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden rounded-md border border-white/15 bg-[#0D0F14] shadow-2xl">
        {/* Hero Banner Header */}
        <div className="relative min-h-[190px] overflow-hidden border-b border-white/[0.08] bg-[#111318]">
          {heroUrl && !heroFailed ? (
            <img
              src={heroUrl}
              alt=""
              aria-hidden="true"
              decoding="async"
              onError={() => setHeroFailed(true)}
              className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-40"
            />
          ) : (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 bg-[radial-gradient(600px_circle_at_80%_20%,rgb(var(--ambient-glow)/0.18),transparent_65%)]"
            />
          )}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-[linear-gradient(90deg,#0D0F14_0%,rgba(13,15,20,0.82)_55%,rgba(13,15,20,0.45)_100%),linear-gradient(0deg,#0D0F14_0%,transparent_55%)]"
          />

          <button
            type="button"
            onClick={onClose}
            aria-label={t("drawer.close")}
            className="absolute right-4 top-4 z-20 inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#090A0D]/90 px-3 py-1.5 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
            {t("drawer.close")}
          </button>

          <div className="relative z-10 flex flex-col gap-5 p-6 sm:flex-row sm:items-end">
            {/* Vertical Poster Frame with anti-crop landscape fallback */}
            <div className="relative aspect-[2/3] w-28 shrink-0 overflow-hidden rounded-sm border border-white/15 bg-[#181B22] shadow-xl sm:w-36">
              {coverUrl && !coverFailed ? (
                isLandscapeCover ? (
                  <>
                    <img
                      src={coverUrl}
                      alt=""
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-0 h-full w-full scale-110 object-cover opacity-45 blur-md"
                    />
                    <img
                      src={coverUrl}
                      alt={game.title}
                      onError={() => setCoverFailed(true)}
                      className="relative z-10 h-full w-full object-contain p-1 drop-shadow-[0_6px_14px_rgba(0,0,0,0.85)]"
                    />
                  </>
                ) : (
                  <img
                    src={coverUrl}
                    alt={game.title}
                    onLoad={(e) => {
                      const el = e.currentTarget;
                      if (el.naturalWidth > el.naturalHeight * 1.12) {
                        setDetectedLandscape(true);
                      }
                    }}
                    onError={() => setCoverFailed(true)}
                    className="h-full w-full object-cover"
                  />
                )
              ) : (
                <div className="flex h-full w-full flex-col justify-between bg-gradient-to-b from-[#181B22] to-[#090A0D] p-2.5">
                  <span className="font-mono text-[9px] uppercase tracking-wider text-amber-400">
                    {t(`stores.${game.store}`)}
                  </span>
                  <span className="line-clamp-4 text-xs font-bold text-white">{game.title}</span>
                  <span className="font-mono text-[9px] text-zinc-500">
                    {game.sizeBytes > 0
                      ? formatBytes(game.sizeBytes)
                      : t("views.library.copyStatusCloud")}
                  </span>
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 space-y-2.5">
              <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider">
                <span className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
                  <StoreIcon store={game.store} size={13} />
                  {t(`stores.${game.store}`)}
                </span>
                {displayMeta?.releaseYear && (
                  <span className="text-zinc-300">{displayMeta.releaseYear}</span>
                )}
                {displayMeta?.developer && (
                  <span className="text-zinc-300">· {displayMeta.developer}</span>
                )}
                {displayMeta?.publisher &&
                  displayMeta.publisher !== displayMeta.developer && (
                    <span className="text-zinc-400">/ {displayMeta.publisher}</span>
                  )}
              </div>

              {logoUrl && !logoFailed ? (
                <img
                  src={logoUrl}
                  alt={game.title}
                  onError={() => setLogoFailed(true)}
                  className="max-h-16 max-w-sm object-contain"
                />
              ) : (
                <h2 className="text-2xl font-extrabold tracking-tight text-white">{game.title}</h2>
              )}

              {displayMeta?.genres && displayMeta.genres.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {displayMeta.genres.map((genre) => (
                    <span
                      key={genre}
                      className="rounded-sm border border-white/10 bg-[#181B22]/90 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300"
                    >
                      {genre}
                    </span>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Scrollable Details & Telemetry Body */}
        <div className="flex-1 space-y-5 overflow-y-auto overscroll-contain p-6">
          {group.copies.length > 1 && (
            <div className="space-y-2">
              <span className="block font-mono text-[10px] uppercase tracking-wider text-zinc-400">
                {t("gameDetail.availableCopies", { count: group.copies.length })}
              </span>
              <div className="flex flex-wrap gap-2" role="tablist" aria-label={t("gameDetail.availableCopies", { count: group.copies.length })}>
                {group.copies.map((copy) => {
                  const key = makeCopyKey(copy);
                  const active = key === makeCopyKey(game);
                  const hasSameStoreSibling =
                    group.copies.filter((c) => c.store === copy.store).length > 1;
                  const copyBadgeText = copy.status.installed
                    ? t("views.library.copyStatusInstalled")
                    : copy.status.archivedOnShelf
                      ? t("views.library.copyStatusOnShelf")
                      : copy.gamePassCatalog && !copy.status.ownedCloudOnly
                        ? t("views.library.copyStatusGamePass")
                        : t("views.library.copyStatusCloud");
                  const pillTone = copy.status.installed
                    ? "text-emerald-300 border-emerald-500/40 bg-emerald-500/10"
                    : copy.status.archivedOnShelf
                      ? "text-amber-300 border-amber-500/40 bg-amber-500/10"
                      : "text-zinc-400 border-white/10 bg-[#090A0D]";
                  return (
                    <button
                      key={key}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      title={copy.title}
                      onClick={() => setSelectedCopyKey(key)}
                      className={`inline-flex items-center gap-2 rounded-sm border px-3 py-1.5 text-xs font-medium transition-colors ${
                        active
                          ? "border-amber-500 bg-amber-500/15 text-amber-100"
                          : "border-white/10 bg-[#111318] text-zinc-300 hover:border-white/25 hover:text-white"
                      }`}
                    >
                      <StoreIcon store={copy.store} size={14} />
                      <span>{t(`stores.${copy.store}`)}</span>
                      {hasSameStoreSibling && (
                        <span className="font-mono text-[10px] text-zinc-400">
                          #{copy.storeAppId}
                        </span>
                      )}
                      <span
                        className={`rounded-sm border px-1.5 py-0.5 font-mono text-[10px] uppercase ${pillTone}`}
                      >
                        {copyBadgeText}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <p className="text-sm leading-relaxed text-zinc-300">
            {displayMeta?.description || t("views.library.noHeroDescription")}
          </p>

          {group.copies.some((copy) => copy.gamePassCatalog) && (
            <p className="text-xs text-emerald-200">{t("views.library.gamePassNotice")}</p>
          )}

          {/* Hardware & Store Telemetry Grid */}
          <div className="grid gap-3 rounded-sm border border-white/[0.08] bg-[#111318] p-4 font-mono text-xs sm:grid-cols-2 lg:grid-cols-3">
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.storeLabel")}
              </span>
              <span className="text-zinc-200">{t(`stores.${game.store}`)}</span>
            </div>
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.appIdLabel")}
              </span>
              <span className="break-all text-zinc-200">{game.storeAppId}</span>
            </div>
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.statusLabel")}
              </span>
              <span className="inline-flex items-center gap-1.5 text-emerald-300">
                {game.status.archivedOnShelf ? (
                  <Disc3 className="h-3 w-3 text-amber-400" aria-hidden="true" />
                ) : game.status.installed ? (
                  <HardDrive className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                ) : (
                  <Cloud className="h-3 w-3 text-sky-300" aria-hidden="true" />
                )}
                {statusLabel}
              </span>
            </div>
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.sizeLabel")}
              </span>
              <span className="text-zinc-200">
                {game.sizeBytes > 0 ? formatBytes(game.sizeBytes) : t("common.unknown")}
              </span>
            </div>
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.buildLabel")}
              </span>
              <span className="text-zinc-200">{localizeBuildVersion(t, game.buildVersion)}</span>
            </div>
            {firstShelf && (
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                  {t("gameDetail.shelfVaultLabel")}
                </span>
                <span className="text-amber-300">
                  {firstShelf.vaultLabel ?? firstShelf.shelfId ?? localizeMediaLabel(t, firstShelf.mediaLabel)}
                </span>
              </div>
            )}
            {game.installPath && (
              <div className="sm:col-span-2 lg:col-span-3">
                <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                  {t("gameDetail.installPathLabel")}
                </span>
                <span className="break-all text-zinc-300">{game.installPath}</span>
              </div>
            )}
          </div>

          {!isStoreArchivable(game.store) && (
            <div
              role="note"
              className="flex items-center gap-2 rounded-sm border border-sky-400/30 bg-sky-500/10 p-3 text-xs text-sky-200"
            >
              <Lock className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{t("views.library.archiveNotSupportedStoreHint")}</span>
            </div>
          )}

          {game.archivalBlockedReason === "protected_xbox_package" && (
            <div
              role="note"
              className="flex items-center gap-2 rounded-sm border border-amber-400/30 bg-amber-500/10 p-3 text-xs text-amber-200"
            >
              <Lock className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{t("views.library.protectedXboxPackageHint")}</span>
            </div>
          )}

          {folderError && (
            <p className="text-xs text-rose-400">
              {t("common.errorPrefix")}: {folderError}
            </p>
          )}
          {storeResult?.key === makeCopyKey(game) && (
            <p role={storeResult.error ? "alert" : "status"} className={storeResult.error ? "text-xs text-rose-400" : "text-xs text-zinc-300"}>
              {storeResult.error
                ? `${t("common.errorPrefix")}: ${storeResult.error}`
                : t(storeResult.notice === "gogGame" ? "gameDetail.gogGameNotice" : storeResult.notice === "gogInstall" ? "gameDetail.gogInstallNotice" : storeResult.notice === "epicLibrary" ? "gameDetail.epicLibraryNotice" : storeResult.notice === "xboxApp" ? "gameDetail.xboxAppNotice" : storeResult.notice === "xboxProduct" ? "gameDetail.xboxProductNotice" : storeResult.notice === "eaClient" ? "gameDetail.eaClientNotice" : storeResult.notice === "amazonInstall" ? "gameDetail.amazonInstallNotice" : storeResult.notice === "ubisoftClient" ? "gameDetail.ubisoftClientNotice" : storeResult.notice === "ubisoftLaunch" ? "gameDetail.ubisoftLaunchNotice" : storeResult.notice === "ubisoftInstall" ? "gameDetail.ubisoftInstallNotice" : "gameDetail.storeHandoffNotice")}
            </p>
          )}
        </div>

        {/* Footer Action Bar */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.08] bg-[#090A0D] px-6 py-4">
          <div className="flex flex-wrap items-center gap-2.5">
            {platform === "windows" && game.store !== "manual" && game.store !== "playstation" && (
              <button
                type="button"
                disabled={openingStore}
                onClick={() => void handleOpenStore()}
                className="inline-flex items-center gap-2 rounded-sm bg-sky-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-sky-400 disabled:opacity-50"
              >
                <Play className="h-3.5 w-3.5" aria-hidden="true" />
                {openingStore
                  ? t("gameDetail.openingStore")
                  : game.store === "steam"
                    ? t(game.status.installed ? "gameDetail.playSteam" : "gameDetail.installSteam")
                    : game.store === "epic"
                      ? t(game.status.installed ? "gameDetail.playEpic" : "gameDetail.installEpic")
                    : game.store === "xbox"
                      ? t(game.status.installed ? "gameDetail.playXbox" : "gameDetail.openXbox")
                    : game.store === "ea"
                      ? t(game.status.installed ? "gameDetail.playEa" : "gameDetail.openEa")
                    : game.store === "amazon"
                      ? t(game.status.installed ? "gameDetail.playAmazon" : "gameDetail.openAmazonInstall")
                      : game.store === "ubisoft"
                        ? t(game.status.installed ? "gameDetail.playUbisoft" : "gameDetail.installUbisoft")
                      : game.store === "gog"
                        ? t(game.status.installed ? "gameDetail.playGog" : "gameDetail.installGog")
                      : t("gameDetail.openStoreClient")}
              </button>
            )}
            {game.installedGame && isGameArchivable(game) && (
              <button
                type="button"
                onClick={() => {
                  const installed = game.installedGame!;
                  onClose();
                  onArchiveGame(installed);
                }}
                className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
              >
                <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.library.archiveAction")}
              </button>
            )}

            {firstShelf && (
              <button
                type="button"
                onClick={() => {
                  onClose();
                  onRestoreArchivePath(firstShelf.archivePath);
                }}
                className="inline-flex items-center gap-2 rounded-sm bg-emerald-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-emerald-400"
              >
                <HardDriveDownload className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.library.restoreAction")}
              </button>
            )}

            <button
              type="button"
              onClick={() => {
                onClose();
                onPrintBoxArt(game);
              }}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3.5 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
            >
              <Printer className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              {t("views.shelf.printArtAction")}
            </button>

            <button
              type="button"
              onClick={() => {
                onClose();
                onFixMatch(game);
              }}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3.5 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400"
            >
              <Sparkles className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
              {t("views.library.fixMatchButton")}
            </button>

            {game.installPath && (
              <button
                type="button"
                onClick={() => void handleOpenInstallFolder()}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3.5 py-2 text-xs font-medium text-zinc-200 hover:border-white/30"
              >
                <FolderOpen className="h-3.5 w-3.5 text-zinc-300" aria-hidden="true" />
                {t("gameDetail.openFolderButton")}
              </button>
            )}
          </div>

          {group.copies.length > 1 && onSplitCopy && (
            <button
              type="button"
              disabled={splitting}
              onClick={() => void handleSplitDuplicate()}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/10 bg-[#111318] px-3 py-2 text-xs text-zinc-300 hover:border-amber-400/50 hover:text-amber-200 disabled:opacity-50"
            >
              <Scissors className="h-3.5 w-3.5 text-zinc-400" aria-hidden="true" />
              {splitting ? t("gameDetail.splittingLabel") : t("gameDetail.splitDuplicateButton")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
