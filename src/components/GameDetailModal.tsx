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
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import { useFocusTrap } from "../hooks/useFocusTrap";
import { useScrollLock } from "../hooks/useScrollLock";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
  scrollActiveScope,
} from "../utils/gamepadSpatialNav";
import {
  formatBytes,
  isGameArchivable,
  isStoreArchivable,
  mergeGroupMetadata,
  listArchiveExtras,
  type ExtraFileEntry,
  type GroupedGameEntry,
  type PersonalGameCopy,
  openPathInOs,
  revealPathInFolder,
  openGameInStore,
  type StoreHandoff,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import { useCachedImageDataUrl } from "../utils/artworkCache";
import { localizeBuildVersion, localizeMediaLabel } from "../utils/i18nFormat";
import {
  personalGameCover,
  personalGameDescription,
  personalGameEdition,
  personalGameHero,
  personalGamePlatform,
  personalGameRating,
  personalGameTitle,
} from "../utils/personalFilters";
import { getStoreButtonTheme, StoreIcon } from "./StoreIcon";
import { ExtrasViewer } from "./ExtrasViewer";
import { EmulatorLaunchConfigPanel } from "./EmulatorLaunchConfigPanel";
import { GameActivity } from "./GameActivity";
import { GameLaunchActionsPanel } from "./GameLaunchActionsPanel";
import { GameRecoverabilityOverview } from "./GameRecoverabilityOverview";
import { GameSaveBackups } from "./GameSaveBackups";
import { LocalActivity } from "./LocalActivity";
import { PersonalGameEditor } from "./PersonalGameEditor";

const STORE_NOTICE_KEYS: Record<Exclude<StoreHandoff, "requested">, string> = {
  epicInstall: "gameDetail.epicInstallNotice",
  epicLibrary: "gameDetail.epicLibraryNotice",
  xboxApp: "gameDetail.xboxAppNotice",
  xboxProduct: "gameDetail.xboxProductNotice",
  gogGame: "gameDetail.gogGameNotice",
  gogInstall: "gameDetail.gogInstallNotice",
  eaClient: "gameDetail.eaClientNotice",
  amazonInstall: "gameDetail.amazonInstallNotice",
  ubisoftClient: "gameDetail.ubisoftClientNotice",
  ubisoftLaunch: "gameDetail.ubisoftLaunchNotice",
  ubisoftInstall: "gameDetail.ubisoftInstallNotice",
  manualLaunch: "gameDetail.manualLaunchNotice",
  emulatorLaunch: "gameDetail.emulatorLaunchNotice",
  storeWebFallback: "gameDetail.storeWebFallbackNotice",
};

function getStoreActionLabelKey(store: StoreKind, installed: boolean): string {
  switch (store) {
    case "steam":
      return installed ? "gameDetail.playSteam" : "gameDetail.installSteam";
    case "epic":
      return installed ? "gameDetail.playEpic" : "gameDetail.installEpic";
    case "xbox":
      return installed ? "gameDetail.playXbox" : "gameDetail.openXbox";
    case "ea":
      return installed ? "gameDetail.playEa" : "gameDetail.openEa";
    case "amazon":
      return installed ? "gameDetail.playAmazon" : "gameDetail.openAmazonInstall";
    case "ubisoft":
      return installed ? "gameDetail.playUbisoft" : "gameDetail.installUbisoft";
    case "gog":
      return installed ? "gameDetail.playGog" : "gameDetail.installGog";
    case "playstation":
      return "gameDetail.openPlaystation";
    case "manual":
      return "gameDetail.playManual";
  }
}

interface GameDetailModalProps {
  group: GroupedGameEntry;
  platform?: "windows" | "linux";
  initialCopyKey?: string;
  onClose: () => void;
  onArchiveGame: (game: NonNullable<UnifiedGameEntry["installedGame"]>) => void;
  onRestoreArchivePath: (path: string) => void;
  onInspectArchivePath?: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onFixMatch: (game: UnifiedGameEntry) => void;
  onSplitCopy?: (gameKey: string) => Promise<void> | void;
  onPersonalDataSaved?: (copies: PersonalGameCopy[]) => void;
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
  onInspectArchivePath,
  onPrintBoxArt,
  onFixMatch,
  onSplitCopy,
  onPersonalDataSaved,
}: GameDetailModalProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const [selectedCopyKey, setSelectedCopyKey] = useState<string>(
    () => initialCopyKey || makeCopyKey(group.primary),
  );
  const [splitting, setSplitting] = useState(false);
  const [extrasPath, setExtrasPath] = useState("");
  const [extras, setExtras] = useState<ExtraFileEntry[]>([]);
  const [extrasError, setExtrasError] = useState<string | null>(null);
  const [extrasLoading, setExtrasLoading] = useState(false);

  const archives = group.copies.flatMap((copy) => copy.shelfArchives)
    .filter((archive, index, all) => all.findIndex((other) => other.archivePath === archive.archivePath) === index);

  useEffect(() => {
    setExtrasPath("");
  }, [group.groupId]);

  useEffect(() => {
    if (!extrasPath) return;
    let cancelled = false;
    setExtras([]);
    setExtrasError(null);
    setExtrasLoading(true);
    void listArchiveExtras(extrasPath)
      .then((items) => { if (!cancelled) setExtras(items); })
      .catch((error) => { if (!cancelled) setExtrasError(error instanceof Error ? error.message : String(error)); })
      .finally(() => { if (!cancelled) setExtrasLoading(false); });
    return () => { cancelled = true; };
  }, [extrasPath]);

  useEffect(() => {
    setSelectedCopyKey(initialCopyKey || makeCopyKey(group.primary));
  }, [group.groupId, group.primary, initialCopyKey]);

  const game =
    group.copies.find((c) => makeCopyKey(c) === selectedCopyKey) ?? group.primary;

  const displayMeta = mergeGroupMetadata(game, group.copies);
  const displayTitle = personalGameTitle(group, game);
  const displayDescription = personalGameDescription(group, displayMeta?.description);

  const personalCover = personalGameCover(group);
  const coverPath = personalCover ?? displayMeta?.coverPath;
  const coverUrl = useCachedImageDataUrl(coverPath);
  const heroUrl = useCachedImageDataUrl(
    personalGameHero(group, displayMeta?.heroPath ?? coverPath),
  );
  const logoUrl = useCachedImageDataUrl(displayMeta?.logoPath);

  const [coverFailed, setCoverFailed] = useState(false);
  const [heroFailed, setHeroFailed] = useState(false);
  const [logoFailed, setLogoFailed] = useState(false);
  const [detectedLandscape, setDetectedLandscape] = useState(false);
  const [folderError, setFolderError] = useState<string | null>(null);
  const [openingStore, setOpeningStore] = useState(false);
  const [storeResult, setStoreResult] = useState<{ key: string; error?: string; notice?: Exclude<StoreHandoff, "requested"> } | null>(null);
  const modalRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(modalRef, true);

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

  useEffect(() => {
    if (typeof document !== "undefined" && document.documentElement.dataset.inputMode === "gamepad") {
      focusFirstInScope(modalRef.current ?? undefined);
    }
  }, [group.groupId]);

  useGamepad(
    (action) => {
      const scope = modalRef.current ?? undefined;
      if (action === "cancel") {
        onClose();
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action, scope);
        return true;
      }
      if (action === "confirm") {
        activateFocusedElement(scope);
        return true;
      }
      if (action === "scroll_up") {
        scrollActiveScope(-140);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(140);
        return true;
      }
      return true;
    },
    { priority: 90 },
  );

  const firstShelf = game.shelfArchives[0] ?? null;
  const activeAspect = personalCover ? undefined : game.metadata?.coverAspect ?? displayMeta?.coverAspect;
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
      if (game.emulatorGame?.isSingleFileRom) {
        await revealPathInFolder(game.installPath);
      } else {
        await openPathInOs(game.installPath);
      }
    } catch (err) {
      setFolderError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleOpenStore() {
    const key = makeCopyKey(game);
    setStoreResult(null);
    setOpeningStore(true);
    try {
      const result = await openGameInStore(
        game.store,
        game.storeAppId,
        game.status.installed,
        game.installPath,
        game.executableRelPath ?? null,
      );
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

  const storeTheme = getStoreButtonTheme(game.store);
  const canOpenStoreOrLaunch =
    (platform === "windows" || platform === "linux") &&
    (game.store !== "manual" || game.status.installed);
  const footerActionClass =
    "inline-flex min-w-[min(6rem,100%)] flex-1 items-center justify-center gap-1.5 rounded-sm px-2 py-2 text-center text-xs leading-tight [overflow-wrap:anywhere]";

  return (
    <div
      ref={modalRef}
      role="dialog"
      aria-modal="true"
      aria-label={displayTitle}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          onClose();
        }
      }}
      className="fixed inset-0 z-50 flex items-center justify-center overscroll-contain bg-black/80 p-4 backdrop-blur-sm"
    >
      <div
        data-store-theme={game.store}
        className={`relative max-h-[calc(100dvh-2rem)] w-full max-w-4xl overflow-y-auto overscroll-contain rounded-md border bg-[#0D0F14] transition-colors duration-200 ${storeTheme.modalBorderClass}`}
      >
        <div
          aria-hidden="true"
          className={`h-[3px] w-full shrink-0 ${storeTheme.topBarClass}`}
        />

        {/* Hero Banner Header */}
        <div className="relative min-h-[190px] overflow-hidden border-b border-white/[0.08] bg-[color:var(--surface-panel)]">
          {heroUrl && !heroFailed ? (
            <img
              src={heroUrl}
              alt=""
              aria-hidden="true"
              decoding="async"
              onError={() => setHeroFailed(true)}
              className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-40"
            />
          ) : null}
          <div
            aria-hidden="true"
            style={{ backgroundImage: storeTheme.heroGlowBackground }}
            className="pointer-events-none absolute inset-0"
          />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 bg-[linear-gradient(90deg,#0D0F14_0%,rgba(13,15,20,0.82)_55%,rgba(13,15,20,0.45)_100%),linear-gradient(0deg,#0D0F14_0%,transparent_55%)]"
          />

          {/* Subtle store-themed decorative emblem watermark */}
          <div
            aria-hidden="true"
            className={`pointer-events-none absolute -right-4 -top-4 select-none opacity-[0.075] transition-colors duration-200 ${storeTheme.watermarkColorClass}`}
          >
            <StoreIcon store={game.store} size={136} className="-rotate-6" />
          </div>
          {game.store === "playstation" && (
            <svg
              aria-hidden="true"
              viewBox="0 0 120 28"
              className="pointer-events-none absolute bottom-3 right-5 h-5 w-24 select-none text-[#7dd3fc] opacity-[0.14]"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
            >
              <polygon points="14,5 23,22 5,22" />
              <circle cx="46" cy="14" r="8.5" />
              <path d="M70,6 L86,22 M86,6 L70,22" />
              <rect x="98" y="6" width="16" height="16" rx="1.5" />
            </svg>
          )}

          <button
            type="button"
            onClick={onClose}
            aria-label={t("drawer.close")}
            className={`absolute right-4 top-4 z-20 inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-base)]/90 px-3 py-1.5 font-mono text-xs font-semibold text-zinc-200 transition-colors hover:text-white ${storeTheme.closeButtonHoverClass}`}
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
            {t("drawer.close")}
          </button>

          <div className="relative z-10 flex flex-col gap-5 px-4 pb-6 pt-16 sm:flex-row sm:items-end sm:px-6">
            {/* Vertical Poster Frame with anti-crop landscape fallback */}
            <div className={`relative aspect-[2/3] w-28 shrink-0 overflow-hidden rounded-sm border bg-[color:var(--surface-plate)] shadow-xl transition-colors duration-200 sm:w-36 ${storeTheme.posterBorderClass}`}>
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
                      alt={displayTitle}
                      onError={() => setCoverFailed(true)}
                      className="relative z-10 h-full w-full object-contain p-1 drop-shadow-[0_6px_14px_rgba(0,0,0,0.85)]"
                    />
                  </>
                ) : (
                  <img
                    src={coverUrl}
                    alt={displayTitle}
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
                <div className="flex h-full w-full flex-col justify-between bg-gradient-to-b from-[color:var(--surface-plate)] to-[color:var(--surface-base)] p-2.5">
                  <span className={`font-mono text-[9px] uppercase tracking-wider ${storeTheme.accentTextClass}`}>
                    {t(`stores.${game.store}`)}
                  </span>
                  <span className="line-clamp-4 text-xs font-bold text-white">{displayTitle}</span>
                  <span className="font-mono text-[9px] text-zinc-500">
                    {game.sizeBytes > 0
                      ? formatBytes(game.sizeBytes)
                      : t("views.library.copyStatusCloud")}
                  </span>
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 space-y-2.5">
              <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider [overflow-wrap:anywhere]">
                <span className={`inline-flex items-center gap-1.5 rounded-sm border px-2 py-0.5 font-bold ${storeTheme.badgeClass}`}>
                  <StoreIcon store={game.store} size={13} />
                  {t(`stores.${game.store}`)}
                </span>
                {game.store === "playstation" && (
                  <span className="rounded-sm border border-amber-400/45 bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-bold text-amber-300">
                    {t("views.settings.accounts.betaBadge")}
                  </span>
                )}
                {game.emulatorGame && (
                  <span className="rounded-sm border border-amber-400/45 bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-bold text-amber-200">
                    {game.emulatorGame.profileName} · {game.emulatorGame.platformLabel}
                  </span>
                )}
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

              {logoUrl && !logoFailed && displayTitle === game.title ? (
                <img
                  src={logoUrl}
                  alt={displayTitle}
                  onError={() => setLogoFailed(true)}
                  className="max-h-16 max-w-full object-contain"
                />
              ) : (
                <h2 className="text-2xl font-extrabold tracking-tight text-white [overflow-wrap:anywhere]">{displayTitle}</h2>
              )}

              {displayMeta?.genres && displayMeta.genres.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {displayMeta.genres.map((genre) => (
                    <span
                      key={genre}
                      className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)]/90 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300"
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
        <div className="space-y-5 px-4 py-6 sm:px-6">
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
                      : "text-zinc-400 border-white/10 bg-[color:var(--surface-base)]";
                  const copyTheme = getStoreButtonTheme(copy.store);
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
                          ? copyTheme.activeTabClass
                          : "border-white/10 bg-[color:var(--surface-panel)] text-zinc-300 hover:border-white/25 hover:text-white"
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

          <div className="space-y-4">
            <p className="min-w-0 text-sm leading-relaxed text-zinc-300 [overflow-wrap:anywhere]">
              {displayDescription || t("views.library.noHeroDescription")}
            </p>
            <div className={`grid min-w-0 items-start gap-3 ${game.store !== "manual" ? "lg:grid-cols-2" : ""}`}>
              {game.store !== "manual" && (
                <GameActivity key={makeCopyKey(game)} appId={game.storeAppId} store={game.store} />
              )}
              <LocalActivity
                key={`local:${makeCopyKey(game)}`}
                gameKey={makeCopyKey(game)}
                installed={game.status.installed && Boolean(game.installPath) && !game.emulatorGame?.isSingleFileRom}
              />
            </div>
          </div>
          {game.emulatorGame && <EmulatorLaunchConfigPanel game={game} />}
          <GameLaunchActionsPanel key={`actions:${makeCopyKey(game)}`} game={game} />
          <PersonalGameEditor key={JSON.stringify(group.copies.map(makeCopyKey).sort())} keys={group.copies.map(makeCopyKey)} onSaved={onPersonalDataSaved} />

          <GameSaveBackups game={game} />

          <GameRecoverabilityOverview
            game={game}
            copiesCount={group.copies.length}
            otherCopiesHaveArchives={group.copies.some(
              (copy) => makeCopyKey(copy) !== makeCopyKey(game) && copy.shelfArchives.length > 0,
            )}
            onInspectArchivePath={
              onInspectArchivePath
                ? (path) => {
                    onClose();
                    onInspectArchivePath(path);
                  }
                : undefined
            }
          />

          {group.copies.some((copy) => copy.gamePassCatalog) && (
            <p className="text-xs text-emerald-200">{t("views.library.gamePassNotice")}</p>
          )}

          {/* Hardware & Store Telemetry Grid */}
          <div className={`grid gap-3 rounded-sm border bg-[color:var(--surface-panel)] p-4 font-mono text-xs transition-colors duration-200 sm:grid-cols-2 lg:grid-cols-3 ${storeTheme.telemetryBorderClass}`}>
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("gameDetail.storeLabel")}
              </span>
              <span className={`inline-flex items-center gap-1.5 font-semibold ${storeTheme.accentTextClass}`}>
                <StoreIcon store={game.store} size={12} />
                {t(`stores.${game.store}`)}
              </span>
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
            <div>
              <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                {t("personalGame.platformLabel")}
              </span>
              <span className="text-zinc-200">{personalGamePlatform(group, game)}</span>
            </div>
            {personalGameEdition(group) && (
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                  {t("personalGame.edition")}
                </span>
                <span className="text-zinc-200">{personalGameEdition(group)}</span>
              </div>
            )}
            {personalGameRating(group) != null && (
              <div>
                <span className="block text-[10px] uppercase tracking-wider text-zinc-500">
                  {t("personalGame.rating")}
                </span>
                <span className="text-amber-300">
                  {t("personalGame.ratingStars", { count: personalGameRating(group) ?? 0 })}
                </span>
              </div>
            )}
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

          {archives.length > 0 && (
            <section className="space-y-3">
              <button
                type="button"
                aria-expanded={Boolean(extrasPath)}
                onClick={() => setExtrasPath((path) => path ? "" : (firstShelf?.archivePath ?? archives[0].archivePath))}
                className="rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs font-semibold text-amber-200 hover:bg-amber-500/20"
              >
                {t("gameDetail.extrasToggle")}
              </button>
              {extrasPath && (
                <>
                  {archives.length > 1 && (
                    <label className="block text-xs text-zinc-300">
                      {t("gameDetail.extrasArchive")}
                      <select value={extrasPath} onChange={(event) => setExtrasPath(event.target.value)} className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-panel)] p-2 text-zinc-200">
                        {archives.map((archive) => (
                          <option key={archive.archivePath} value={archive.archivePath}>
                            {archive.vaultLabel ?? archive.shelfId ?? localizeMediaLabel(t, archive.mediaLabel)} — {archive.archivePath}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                  {extrasLoading ? <p className="text-xs text-zinc-400">{t("gameDetail.extrasLoading")}</p>
                    : extrasError ? <p role="alert" className="text-xs text-rose-300">{t("gameDetail.extrasError", { error: extrasError })}</p>
                    : <ExtrasViewer volumeOnePath={extrasPath} extras={extras} />}
                </>
              )}
            </section>
          )}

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

          {game.archivalBlockedReason === "single_file_rom" && (
            <div
              role="note"
              className="flex items-center gap-2 rounded-sm border border-amber-400/30 bg-amber-500/10 p-3 text-xs text-amber-200"
            >
              <Lock className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{t("views.library.singleFileRomArchiveHint")}</span>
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
                : t(storeResult.notice ? STORE_NOTICE_KEYS[storeResult.notice] : "gameDetail.storeHandoffNotice")}
            </p>
          )}
        </div>

        {/* Footer Action Bar */}
        <div className="flex flex-wrap items-stretch gap-2 border-t border-white/[0.08] bg-[color:var(--surface-base)] px-4 py-4 sm:px-6">
          {canOpenStoreOrLaunch && (
            <button
              type="button"
              disabled={openingStore}
              onClick={() => void handleOpenStore()}
              className={`${footerActionClass} font-bold uppercase tracking-wider transition-colors ${storeTheme.buttonClass}`}
            >
              <Play className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{openingStore
                ? t("gameDetail.openingStore")
                : game.emulatorGame
                  ? t("gameDetail.playEmulator", { emulator: game.emulatorGame.profileName })
                  : t(getStoreActionLabelKey(game.store, game.status.installed))}</span>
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
              className={`${footerActionClass} bg-amber-500 font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400`}
            >
              <Archive className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{t("views.library.archiveAction")}</span>
            </button>
          )}

          {firstShelf && (
            <button
              type="button"
              onClick={() => {
                onClose();
                onRestoreArchivePath(firstShelf.archivePath);
              }}
              className={`${footerActionClass} bg-emerald-500 font-bold uppercase tracking-wider text-zinc-950 hover:bg-emerald-400`}
            >
              <HardDriveDownload className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{t("views.library.restoreAction")}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => {
              onClose();
              onPrintBoxArt(game);
            }}
            className={`${footerActionClass} border border-white/15 bg-[color:var(--surface-plate)] font-medium text-zinc-200 hover:border-amber-400`}
          >
            <Printer className="h-3.5 w-3.5 shrink-0 text-amber-400" aria-hidden="true" />
            <span>{t("views.shelf.printArtAction")}</span>
          </button>

          <button
            type="button"
            onClick={() => {
              onClose();
              onFixMatch(game);
            }}
            className={`${footerActionClass} border border-white/15 bg-[color:var(--surface-plate)] font-medium text-zinc-200 hover:border-emerald-400`}
          >
            <Sparkles className="h-3.5 w-3.5 shrink-0 text-emerald-400" aria-hidden="true" />
            <span>{t("views.library.fixMatchButton")}</span>
          </button>

          {game.installPath && (
            <button
              type="button"
              onClick={() => void handleOpenInstallFolder()}
              className={`${footerActionClass} border border-white/15 bg-[color:var(--surface-plate)] font-medium text-zinc-200 hover:border-white/30`}
            >
              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-zinc-300" aria-hidden="true" />
              <span>{t("gameDetail.openFolderButton")}</span>
            </button>
          )}

          {group.copies.length > 1 && onSplitCopy && (
            <button
              type="button"
              disabled={splitting}
              onClick={() => void handleSplitDuplicate()}
              className={`${footerActionClass} border border-white/10 bg-[color:var(--surface-panel)] text-zinc-300 hover:border-amber-400/50 hover:text-amber-200 disabled:opacity-50`}
            >
              <Scissors className="h-3.5 w-3.5 shrink-0 text-zinc-400" aria-hidden="true" />
              <span>{splitting ? t("gameDetail.splittingLabel") : t("gameDetail.splitDuplicateButton")}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
