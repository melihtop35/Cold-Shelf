import { Disc3, HardDriveDownload, Layers, ShieldCheck, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import { useFocusTrap } from "../hooks/useFocusTrap";
import { useScrollLock } from "../hooks/useScrollLock";
import {
  formatBytes,
  listSavedPrintDesigns,
  type StorageDeviceDto,
  type UnifiedGameEntry,
} from "../types/ipc";
import { useCachedImageDataUrl, useCachedImageDataUrls } from "../utils/artworkCache";
import { localizeBusType } from "../utils/i18nFormat";
import {
  computeVaultCollageLayout,
  matchManifestDesign,
  matchManifestGame,
  matchVaultDesign,
  matchVaultGame,
  normalizeTitle,
  parseSavedPrintDesigns,
  resolveCoverArtPath,
  resolveLogoArtPath,
  type ParsedSavedDesign,
} from "../utils/ritualArtwork";
import { playConsoleSelectSound, playMediaLockInSound } from "../utils/soundFx";

interface MediaRitualOverlayProps {
  device: StorageDeviceDto;
  games?: UnifiedGameEntry[];
  soundEnabled: boolean;
  onRestore: (mountPath: string) => void;
  onVerifyHealth: (mountPath: string) => void;
  onDismiss: () => void;
}

interface RitualCollectionEntry {
  key: string;
  archiveId: string;
  title: string;
  store: string;
  compressedSizeBytes: number;
  originalSizeBytes: number;
  fullPath: string;
  coverPath: string | null;
  hasCustomCover: boolean;
}

function designFontClass(fontFamily?: string): string {
  switch (fontFamily) {
    case "serif":
      return "font-serif";
    case "mono":
      return "font-mono";
    default:
      return "font-sans";
  }
}

export function MediaRitualOverlay({
  device,
  games = [],
  soundEnabled,
  onRestore,
  onVerifyHealth,
  onDismiss,
}: MediaRitualOverlayProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const restoreBtnRef = useRef<HTMLButtonElement | null>(null);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(dialogRef, true, { initialFocusRef: restoreBtnRef });
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [savedDesigns, setSavedDesigns] = useState<ParsedSavedDesign[]>([]);

  const standaloneArchives = useMemo(
    () =>
      device.manifests && device.manifests.length > 0
        ? device.manifests
        : device.manifest
          ? [device.manifest]
          : [],
    [device.manifests, device.manifest],
  );
  const vault = device.vault;
  const hasVaultGames = Boolean(vault && vault.games.length > 0);
  const isPureVault = hasVaultGames && standaloneArchives.length === 0;
  const isMultiCollection =
    isPureVault ||
    standaloneArchives.length > 1 ||
    (hasVaultGames && standaloneArchives.length > 0);
  const singleManifest = !isMultiCollection ? (standaloneArchives[0] ?? null) : null;

  useEffect(() => {
    setSelectedIndex(0);
    playMediaLockInSound(soundEnabled);
    restoreBtnRef.current?.focus();
  }, [device.mountPath, soundEnabled]);

  useEffect(() => {
    let cancelled = false;
    void listSavedPrintDesigns()
      .then((list) => {
        if (!cancelled) {
          setSavedDesigns(parseSavedPrintDesigns(list));
        }
      })
      .catch(() => {
        if (!cancelled) {
          setSavedDesigns([]);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [device.mountPath]);

  const singleResolution = useMemo(() => {
    if (isMultiCollection || !singleManifest) return null;
    const matchedGame = matchManifestGame(singleManifest, games);
    const matchedSaved = matchManifestDesign(singleManifest, matchedGame, savedDesigns);
    const customDesign = matchedSaved?.design ?? null;
    return {
      customDesign,
      coverPath: resolveCoverArtPath(customDesign, matchedGame, matchedSaved?.saved ?? null),
      logoPath: resolveLogoArtPath(customDesign, matchedGame),
    };
  }, [isMultiCollection, singleManifest, games, savedDesigns]);

  const singleCoverUrl = useCachedImageDataUrl(singleResolution?.coverPath ?? null);
  const singleLogoUrl = useCachedImageDataUrl(singleResolution?.logoPath ?? null);

  const collectionEntries = useMemo<RitualCollectionEntry[]>(() => {
    if (!isMultiCollection) return [];
    const entries: RitualCollectionEntry[] = [];
    const seenArchiveIds = new Set<string>();

    for (const arch of standaloneArchives) {
      seenArchiveIds.add(arch.archiveId);
      const matchedGame = matchManifestGame(arch, games);
      const matchedSaved = matchManifestDesign(arch, matchedGame, savedDesigns);
      const customDesign = matchedSaved?.design ?? null;
      const coverPath = resolveCoverArtPath(customDesign, matchedGame, matchedSaved?.saved ?? null);
      const fullPath = arch.archivePath ?? device.mountPath;
      entries.push({
        key: `manifest-${arch.archiveId}-${fullPath}`,
        archiveId: arch.archiveId,
        title: arch.gameTitle,
        store: arch.store,
        compressedSizeBytes: arch.compressedSizeBytes,
        originalSizeBytes: arch.originalSizeBytes,
        fullPath,
        coverPath,
        hasCustomCover: Boolean(customDesign?.coverImagePath || customDesign?.heroImagePath),
      });
    }

    if (vault) {
      for (const g of vault.games) {
        if (seenArchiveIds.has(g.archiveId)) continue;
        seenArchiveIds.add(g.archiveId);
        const matchedGame = matchVaultGame(g, games);
        const matchedSaved = matchVaultDesign(g, matchedGame, savedDesigns);
        const customDesign = matchedSaved?.design ?? null;
        const coverPath = resolveCoverArtPath(customDesign, matchedGame, matchedSaved?.saved ?? null);
        entries.push({
          key: `${g.archiveId}-${g.relDir}`,
          archiveId: g.archiveId,
          title: g.title,
          store: g.store,
          compressedSizeBytes: g.compressedSizeBytes,
          originalSizeBytes: g.originalSizeBytes,
          fullPath: g.fullPath,
          coverPath,
          hasCustomCover: Boolean(customDesign?.coverImagePath || customDesign?.heroImagePath),
        });
      }
    }

    return entries;
  }, [isMultiCollection, standaloneArchives, vault, games, savedDesigns, device.mountPath]);

  const clampedSelectedIndex =
    collectionEntries.length > 0 ? Math.min(selectedIndex, collectionEntries.length - 1) : 0;
  const selectedCollectionEntry = isMultiCollection
    ? (collectionEntries[clampedSelectedIndex] ?? collectionEntries[0] ?? null)
    : null;

  const collectionCoverPaths = useMemo(
    () => collectionEntries.map((entry) => entry.coverPath),
    [collectionEntries],
  );
  const collectionCoverUrls = useCachedImageDataUrls(collectionCoverPaths);

  const collageTiles = useMemo(() => {
    const tiles: Array<{
      key: string;
      title: string;
      url: string;
      gameIndices: number[];
    }> = [];
    const seenTileByKey = new Map<string, number>();

    collectionEntries.forEach((entry, idx) => {
      const url = collectionCoverUrls[idx];
      if (!url) return;
      const dedupeKey = entry.hasCustomCover
        ? `custom:${url}`
        : `game:${normalizeTitle(entry.title) || url}`;
      const existingIdx = seenTileByKey.get(dedupeKey);
      if (existingIdx !== undefined) {
        tiles[existingIdx].gameIndices.push(idx);
      } else {
        seenTileByKey.set(dedupeKey, tiles.length);
        tiles.push({
          key: `${entry.key}-${idx}`,
          title: entry.title,
          url,
          gameIndices: [idx],
        });
      }
    });
    return tiles;
  }, [collectionEntries, collectionCoverUrls]);

  const collageLayout = useMemo(
    () => computeVaultCollageLayout(collageTiles.length),
    [collageTiles.length],
  );

  useGamepad(
    (action) => {
      if (isMultiCollection && collectionEntries.length > 0) {
        if (action === "left" || action === "up") {
          setSelectedIndex(
            (idx) => (idx - 1 + collectionEntries.length) % collectionEntries.length,
          );
          playConsoleSelectSound(soundEnabled);
          return true;
        }
        if (action === "right" || action === "down") {
          setSelectedIndex((idx) => (idx + 1) % collectionEntries.length);
          playConsoleSelectSound(soundEnabled);
          return true;
        }
      }

      if (action === "confirm") {
        onRestore(
          selectedCollectionEntry?.fullPath ?? singleManifest?.archivePath ?? device.mountPath,
        );
        return true;
      }
      if (action === "cancel") {
        onDismiss();
        return true;
      }
      return true;
    },
    { priority: 100 },
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onDismiss();
      } else if (isMultiCollection && collectionEntries.length > 0) {
        if (e.key === "ArrowDown" || e.key === "ArrowRight") {
          e.preventDefault();
          setSelectedIndex((idx) => (idx + 1) % collectionEntries.length);
          playConsoleSelectSound(soundEnabled);
        } else if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
          e.preventDefault();
          setSelectedIndex(
            (idx) => (idx - 1 + collectionEntries.length) % collectionEntries.length,
          );
          playConsoleSelectSound(soundEnabled);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onDismiss, isMultiCollection, collectionEntries.length, soundEnabled]);

  if (!singleManifest && !isMultiCollection) return null;

  const restoreTargetPath =
    selectedCollectionEntry?.fullPath ?? singleManifest?.archivePath ?? device.mountPath;
  const collectionLabel = isPureVault && vault ? vault.vaultLabel : device.label;
  const collectionCount = isPureVault && vault ? vault.gameCount : collectionEntries.length;
  const collectionTotalBytes =
    isPureVault && vault
      ? vault.totalCompressedBytes
      : collectionEntries.reduce((sum, entry) => sum + entry.compressedSizeBytes, 0);

  const customDesign = singleResolution?.customDesign ?? null;
  const hasSingleShelfVisual = Boolean(
    !isMultiCollection && singleManifest && (customDesign || singleCoverUrl || singleLogoUrl),
  );
  const frontAccent = customDesign?.palette.accent ?? "#F59E0B";
  const frontSurface = customDesign?.palette.surface ?? "#090A0D";
  const frontText = customDesign?.palette.textPrimary ?? "#FFFFFF";
  const badgeBg = customDesign?.palette.badgeBg ?? frontAccent;
  const badgeText = customDesign?.palette.badgeText ?? "#090A0D";
  const overlayOpacity = customDesign?.frontOverlayOpacity ?? 0.55;
  const displaySingleTitle = customDesign?.title || singleManifest?.gameTitle || "";
  const showSingleStoreBadge = customDesign ? customDesign.showStoreBadge : true;
  const showSingleLogo = (customDesign?.showLogo ?? true) && Boolean(singleLogoUrl);

  return (
    <div
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby="ritual-title"
      className="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto overscroll-contain bg-[color:var(--surface-base)]/95 p-3 sm:p-6"
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 bg-[radial-gradient(circle_at_center,rgb(var(--ambient-glow)/0.18),transparent_60%)]"
      />

      <div className="relative z-10 grid max-h-[calc(100dvh-1.5rem)] w-full max-w-4xl items-center gap-8 overflow-y-auto rounded-md border border-amber-500/45 bg-[color:var(--surface-panel)] p-5 shadow-2xl sm:p-8 md:grid-cols-[260px_1fr]">
        {/* Static Elevated Case Card */}
        <div className="mx-auto w-60">
          {isMultiCollection && collageTiles.length > 0 ? (
            <div className="flex h-80 overflow-hidden rounded-md border-2 border-amber-500/60 bg-[color:var(--surface-base)] shadow-[0_24px_48px_-12px_rgb(var(--ambient-glow)/0.45)]">
              {/* Molded Plastic Left Hinge Edge */}
              <div
                className="flex h-full w-3 shrink-0 flex-col items-center justify-between border-r border-black/40 py-3"
                style={{ backgroundColor: "#14161c" }}
              >
                <span className="h-3 w-1.5 rounded-[1px] bg-amber-400" />
                <span className="h-10 w-px bg-white/25" />
                <span className="h-2 w-1.5 rounded-[1px] bg-white/20" />
              </div>

              <div className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden">
                {/* Combined Multi-Game Collage Grid */}
                <div
                  data-testid="ritual-vault-collage"
                  className="absolute inset-0 grid gap-[2px] bg-[color:var(--surface-base)]"
                  style={{
                    gridTemplateColumns: `repeat(${collageLayout.cols}, minmax(0, 1fr))`,
                    gridTemplateRows: `repeat(${collageLayout.rows}, minmax(0, 1fr))`,
                  }}
                >
                  {collageTiles.map((tile, tileIdx) => {
                    const isTileSelected = tile.gameIndices.includes(clampedSelectedIndex);
                    const tileStyle: CSSProperties = {};
                    if (tileIdx === 0 && collageLayout.firstColSpan > 1) {
                      tileStyle.gridColumn = `span ${collageLayout.firstColSpan} / span ${collageLayout.firstColSpan}`;
                    }
                    if (tileIdx === 0 && collageLayout.firstRowSpan > 1) {
                      tileStyle.gridRow = `span ${collageLayout.firstRowSpan} / span ${collageLayout.firstRowSpan}`;
                    }
                    return (
                      <div
                        key={tile.key}
                        style={tileStyle}
                        data-selected={isTileSelected ? "true" : "false"}
                        className={`relative overflow-hidden transition-opacity ${
                          isTileSelected
                            ? "opacity-100 ring-1 ring-inset ring-amber-400/90"
                            : "opacity-85"
                        }`}
                      >
                        <img
                          src={tile.url}
                          alt={tile.title}
                          decoding="async"
                          className="h-full w-full object-cover"
                        />
                      </div>
                    );
                  })}
                </div>

                {/* Top-to-Bottom Readability Scrim */}
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-0"
                  style={{
                    background:
                      "linear-gradient(180deg, rgba(9,10,13,0.72) 0%, rgba(9,10,13,0.22) 38%, rgba(9,10,13,0.52) 70%, rgba(9,10,13,0.92) 100%)",
                  }}
                />

                {/* Header Strip */}
                <div className="relative z-10 flex items-center justify-between gap-2 border-b border-amber-500/35 bg-[color:var(--surface-base)]/80 px-3 py-2 font-mono text-[10px] font-bold tracking-widest text-amber-400">
                  <span className="truncate">{t("ritual.catalogBadge")}</span>
                  <span className="shrink-0">{device.label}</span>
                </div>

                {/* Lower-Middle Label Band keeping top ~65% clear for combined covers */}
                <div className="relative z-10 mt-auto space-y-1.5 px-3 pb-2.5 pt-10 text-center">
                  <div className="rounded-sm bg-black/75 px-2.5 py-1.5 backdrop-blur-[2px]">
                    <p className="truncate text-sm font-extrabold text-white">{collectionLabel}</p>
                    <span className="mt-1 inline-block rounded-sm border border-amber-500/40 bg-amber-500/15 px-2.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-amber-200">
                      {t(isPureVault ? "ritual.vaultGameCount" : "ritual.collectionArchiveCount", {
                        count: collectionCount,
                      })}
                    </span>
                  </div>
                </div>

                {/* Footer */}
                <div className="relative z-10 flex items-center justify-between gap-2 border-t border-white/15 bg-[color:var(--surface-base)]/90 px-3 py-2 font-mono text-[11px] text-zinc-200">
                  <span className="truncate">
                    {selectedCollectionEntry?.title ?? collectionLabel}
                  </span>
                  <span className="shrink-0 text-amber-300">
                    {formatBytes(collectionTotalBytes)}
                  </span>
                </div>
              </div>
            </div>
          ) : hasSingleShelfVisual && singleManifest ? (
            <div
              className="flex h-80 overflow-hidden rounded-md border-2 shadow-[0_24px_48px_-12px_rgb(var(--ambient-glow)/0.45)]"
              style={{
                backgroundColor: frontSurface,
                borderColor: `${frontAccent}99`,
              }}
            >
              {/* Molded Plastic Left Hinge Edge */}
              <div
                className="flex h-full w-3 shrink-0 flex-col items-center justify-between border-r border-black/40 py-3"
                style={{ backgroundColor: customDesign?.casePlasticColor ?? "#14161c" }}
              >
                <span
                  className="h-3 w-1.5 rounded-[1px]"
                  style={{ backgroundColor: frontAccent }}
                />
                <span className="h-10 w-px bg-white/25" />
                <span className="h-2 w-1.5 rounded-[1px] bg-white/20" />
              </div>

              <div className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden">
                {singleCoverUrl && (
                  <img
                    data-testid="ritual-single-cover"
                    src={singleCoverUrl}
                    alt={displaySingleTitle}
                    decoding="async"
                    className="absolute inset-0 h-full w-full object-cover"
                    style={{
                      opacity: customDesign?.frontStyle === "header_band" ? 0.55 : 0.78,
                    }}
                  />
                )}
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-0"
                  style={{
                    background: `linear-gradient(180deg, rgba(9,10,13,0.68) 0%, rgba(9,10,13,${
                      overlayOpacity * 0.35
                    }) 42%, rgba(9,10,13,${Math.min(0.94, overlayOpacity + 0.16)}) 100%)`,
                  }}
                />

                {/* Header Badge Strip */}
                <div
                  className="relative z-10 flex items-center justify-between gap-2 px-3 py-2 font-mono text-[10px] font-bold tracking-widest"
                  style={{
                    backgroundColor: "rgba(9,10,13,0.78)",
                    borderBottom: `1px solid ${frontAccent}55`,
                    color: frontAccent,
                  }}
                >
                  <span className="truncate">
                    {customDesign?.editionBadge ??
                      (customDesign ? t("views.shelf.caseHeaderBadge") : t("ritual.catalogBadge"))}
                  </span>
                  {customDesign?.showCatalogNumber && customDesign.catalogNumber ? (
                    <span
                      className="shrink-0 rounded-[2px] px-1.5 py-0.5 text-[9px] font-black"
                      style={{ backgroundColor: badgeBg, color: badgeText }}
                    >
                      {customDesign.catalogNumber}
                    </span>
                  ) : (
                    <span className="shrink-0">{device.label}</span>
                  )}
                </div>

                {/* Center Logo + Title + Store Badge */}
                <div className="relative z-10 my-auto space-y-2.5 px-3 text-center">
                  {showSingleLogo && singleLogoUrl ? (
                    <img
                      data-testid="ritual-single-logo"
                      src={singleLogoUrl}
                      alt=""
                      aria-hidden="true"
                      className="mx-auto max-h-16 max-w-[88%] object-contain drop-shadow-[0_2px_10px_rgba(0,0,0,0.9)]"
                    />
                  ) : (
                    !singleCoverUrl && (
                      <Disc3
                        className="mx-auto h-12 w-12"
                        style={{ color: frontAccent }}
                        aria-hidden="true"
                      />
                    )
                  )}
                  <p
                    className={`line-clamp-3 rounded-sm bg-black/75 px-2.5 py-1.5 text-base font-extrabold ${designFontClass(
                      customDesign?.fontFamily,
                    )}`}
                    style={{ color: frontText }}
                  >
                    {displaySingleTitle}
                  </p>
                  {showSingleStoreBadge && (
                    <span
                      className="inline-block rounded-sm border px-2.5 py-0.5 font-mono text-[10px] font-semibold uppercase"
                      style={{
                        borderColor: `${frontAccent}66`,
                        backgroundColor: "rgba(9,10,13,0.8)",
                        color: frontAccent,
                      }}
                    >
                      {t(`stores.${singleManifest.store}`, { defaultValue: singleManifest.store })}
                    </span>
                  )}
                </div>

                {/* Case Footer */}
                <div
                  className="relative z-10 flex items-center justify-between gap-2 border-t px-3 py-2 font-mono text-[11px]"
                  style={{
                    borderColor: `${frontAccent}40`,
                    backgroundColor: "rgba(9,10,13,0.88)",
                    color: frontText,
                  }}
                >
                  <span className="truncate">
                    {t("ritual.volumeLabel", {
                      index: singleManifest.volumeIndex,
                      total: singleManifest.totalVolumes,
                    })}
                  </span>
                  <span className="shrink-0" style={{ color: frontAccent }}>
                    {formatBytes(singleManifest.compressedSizeBytes)}
                  </span>
                </div>
              </div>
            </div>
          ) : (
            <div className="flex h-80 flex-col justify-between rounded-md border-2 border-amber-500/60 bg-[color:var(--surface-base)] p-5 shadow-[0_24px_48px_-12px_rgb(var(--ambient-glow)/0.45)]">
              <div className="flex items-center justify-between font-mono text-[10px] font-bold tracking-widest text-amber-400">
                <span>{t("ritual.catalogBadge")}</span>
                <span>{device.label}</span>
              </div>

              <div className="my-auto space-y-3 text-center">
                {isMultiCollection ? (
                  <Layers
                    className="mx-auto h-16 w-16 text-amber-400"
                    aria-hidden="true"
                  />
                ) : (
                  <Disc3
                    className="mx-auto h-16 w-16 text-amber-400"
                    aria-hidden="true"
                  />
                )}
                <p className="text-base font-extrabold text-white">
                  {isMultiCollection ? collectionLabel : singleManifest!.gameTitle}
                </p>
                <span className="inline-block rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-0.5 font-mono text-[11px] font-semibold uppercase text-amber-200">
                  {isMultiCollection
                    ? t(isPureVault ? "ritual.vaultGameCount" : "ritual.collectionArchiveCount", {
                        count: collectionCount,
                      })
                    : t(`stores.${singleManifest!.store}`, {
                        defaultValue: singleManifest!.store,
                      })}
                </span>
              </div>

              <div className="flex items-center justify-between border-t border-white/10 pt-2 font-mono text-[11px] text-zinc-300">
                <span>
                  {isMultiCollection
                    ? selectedCollectionEntry?.title ?? collectionLabel
                    : t("ritual.volumeLabel", {
                        index: singleManifest!.volumeIndex,
                        total: singleManifest!.totalVolumes,
                      })}
                </span>
                <span>
                  {formatBytes(
                    isMultiCollection
                      ? collectionTotalBytes
                      : singleManifest!.compressedSizeBytes,
                  )}
                </span>
              </div>
            </div>
          )}
        </div>

        {/* Ritual Action Column */}
        <div className="space-y-5">
          <div className="flex items-start justify-between gap-4">
            <div>
              <p className="font-mono text-xs font-bold uppercase tracking-widest text-amber-400">
                {isPureVault ? t("ritual.vaultDetected") : t("ritual.mediaDetected")}
              </p>
              <h2 id="ritual-title" className="mt-1 text-3xl font-black text-white">
                {isMultiCollection ? collectionLabel : singleManifest!.gameTitle}
              </h2>
              <p className="mt-1 font-mono text-xs text-zinc-400">
                {device.mountPath} · {device.label} · {localizeBusType(t, device.busType)}
              </p>
            </div>
            <button
              type="button"
              onClick={onDismiss}
              aria-label={t("ritual.dismissCta")}
              className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] p-2 text-zinc-400 hover:text-white"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>

          {isMultiCollection ? (
            <div className="max-h-48 space-y-1.5 overflow-y-auto overscroll-contain pr-1">
              {collectionEntries.map((entry, idx) => {
                const selected = idx === clampedSelectedIndex;
                const thumbUrl = collectionCoverUrls[idx];
                return (
                  <button
                    key={entry.key}
                    type="button"
                    onClick={() => {
                      setSelectedIndex(idx);
                      playConsoleSelectSound(soundEnabled);
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-sm border px-3 py-2 text-left text-xs transition-colors ${
                      selected
                        ? "border-amber-500 bg-amber-500/15 text-white"
                        : "border-white/10 bg-[color:var(--surface-base)] text-zinc-300 hover:border-white/25"
                    }`}
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      {thumbUrl && (
                        <img
                          src={thumbUrl}
                          alt=""
                          aria-hidden="true"
                          className="h-7 w-5 shrink-0 rounded-[2px] object-cover"
                        />
                      )}
                      <span className="truncate font-semibold">{entry.title}</span>
                    </span>
                    <span className="shrink-0 font-mono text-[11px] text-zinc-400">
                      {t(`stores.${entry.store}`, { defaultValue: entry.store })} ·{" "}
                      {formatBytes(entry.compressedSizeBytes)}
                    </span>
                  </button>
                );
              })}
            </div>
          ) : (
            singleManifest && (
              <div className="flex flex-wrap gap-2 font-mono text-xs">
                <span className="rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-1 font-semibold text-amber-200">
                  {t("ritual.volumeLabel", {
                    index: singleManifest.volumeIndex,
                    total: singleManifest.totalVolumes,
                  })}
                </span>
                <span className="rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-1 font-semibold text-emerald-300">
                  {t("ritual.parityProtected")}
                </span>
                <span className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-1 text-zinc-300">
                  {t("ritual.sizeSummary", {
                    raw: formatBytes(singleManifest.originalSizeBytes),
                    compressed: formatBytes(singleManifest.compressedSizeBytes),
                  })}
                </span>
              </div>
            )
          )}

          <div className="flex flex-wrap gap-3 pt-2">
            <button
              ref={restoreBtnRef}
              type="button"
              onClick={() => onRestore(restoreTargetPath)}
              className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-6 py-3 text-sm font-bold uppercase tracking-wider text-zinc-950 transition-colors hover:bg-amber-400"
            >
              <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
              {isMultiCollection ? t("ritual.restoreSelectedCta") : t("ritual.restoreCta")}
            </button>
            <button
              type="button"
              onClick={() => onVerifyHealth(restoreTargetPath)}
              className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-4 py-3 text-xs font-semibold text-zinc-200 hover:border-emerald-400"
            >
              <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
              {isPureVault ? t("ritual.verifyVaultCta") : t("ritual.verifyHealthCta")}
            </button>
            <button
              type="button"
              onClick={onDismiss}
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-4 py-3 text-xs font-medium text-zinc-300 hover:text-white"
            >
              {t("ritual.dismissCta")}
            </button>
          </div>

          <p className="font-mono text-[11px] text-zinc-500">{t("ritual.keyboardHint")}</p>
        </div>
      </div>
    </div>
  );
}
