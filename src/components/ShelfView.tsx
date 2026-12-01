import {
  AlertTriangle,
  Box,
  Disc3,
  HardDrive,
  Printer,
  RotateCcw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import {
  deleteShelfArchive,
  formatBytes,
  listSavedPrintDesigns,
  type BoxArtDesign,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import {
  extractAmbientPalette,
  getCachedAmbientPalette,
  type AmbientPalette,
} from "../utils/ambientPalette";
import { resolveCachedImageDataUrl, useCachedImageDataUrl } from "../utils/artworkCache";
import { formatLocaleDate, localizeMediaLabel } from "../utils/i18nFormat";
import { playConsoleSelectSound } from "../utils/soundFx";
import { BoxArt3DViewer } from "./print-studio/BoxArt3DViewer";
import { buildAutoDesign, normalizeBoxArtDesign } from "./print-studio/templates";

interface ShelfViewProps {
  games: UnifiedGameEntry[];
  soundEnabled: boolean;
  dynamicAmbientLighting: boolean;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onInspectMediaPath: (path: string) => void;
  onShelfChanged?: () => void;
}

const SPINE_STRIPES = [
  "bg-amber-500 text-zinc-950",
  "bg-emerald-500 text-zinc-950",
  "bg-orange-500 text-zinc-950",
  "bg-teal-400 text-zinc-950",
  "bg-rose-500 text-white",
];

function inferMediaTypeTag(mediaLabel: string, archivePath: string): string {
  const lower = `${mediaLabel} ${archivePath}`.toLowerCase();
  if (lower.includes(".iso") || lower.includes("dvd") || lower.includes("bd")) return "ISO";
  if (lower.includes("sd")) return "SD";
  return "USB";
}

interface ShelfSpineProps {
  game: UnifiedGameEntry;
  idx: number;
  isSelected: boolean;
  dynamicAmbientLighting: boolean;
  onSelect: (idx: number, openInspector: boolean) => void;
}

const ShelfSpine = memo(function ShelfSpine({
  game,
  idx,
  isSelected,
  dynamicAmbientLighting,
  onSelect,
}: ShelfSpineProps) {
  const { t } = useTranslation();
  const rec = game.shelfArchives[0];
  const mediaTag = inferMediaTypeTag(rec.mediaLabel, rec.archivePath);
  const stripe = SPINE_STRIPES[idx % SPINE_STRIPES.length];
  const catNum = `#${String(idx + 1).padStart(3, "0")}`;

  const artPath =
    game.metadata?.coverPath ?? game.metadata?.heroPath ?? game.metadata?.iconPath ?? null;
  const artUrl = useCachedImageDataUrl(artPath);
  const [palette, setPalette] = useState<AmbientPalette | null>(() =>
    getCachedAmbientPalette(artPath),
  );

  useEffect(() => {
    setPalette(getCachedAmbientPalette(artPath));
  }, [artPath]);

  const ensureSpinePalette = useCallback(() => {
    if (!dynamicAmbientLighting || !artPath || palette) return;
    const cached = getCachedAmbientPalette(artPath);
    if (cached) {
      setPalette(cached);
      return;
    }
    void resolveCachedImageDataUrl(artPath).then((dataUrl) => {
      if (!dataUrl) return;
      void extractAmbientPalette(dataUrl, artPath).then((extracted) => {
        setPalette(extracted);
      });
    });
  }, [dynamicAmbientLighting, artPath, palette]);

  useEffect(() => {
    if (isSelected) {
      ensureSpinePalette();
    }
  }, [isSelected, ensureSpinePalette]);

  const spineStyle =
    dynamicAmbientLighting && palette
      ? ({
          "--card-primary": palette.primaryRgb,
          "--card-glow": palette.glowRgb,
        } as CSSProperties)
      : undefined;

  return (
    <button
      type="button"
      aria-label={game.title}
      style={{
        ...spineStyle,
        animationDelay: `${Math.min(idx, 10) * 35}ms`,
      }}
      data-selected={isSelected ? "true" : undefined}
      onMouseEnter={ensureSpinePalette}
      onClick={() => onSelect(idx, true)}
      onFocus={() => {
        ensureSpinePalette();
        onSelect(idx, false);
      }}
      className="shelf-spine-card group relative flex h-[17rem] w-[4.25rem] shrink-0 flex-col overflow-hidden rounded-[3px] border text-left"
    >
      <div className={`shelf-spine-stamp relative z-10 w-full px-1 py-1.5 text-center ${stripe}`}>
        <p className="font-mono text-[7px] font-black tracking-[0.16em]">
          {t("views.shelf.spineVaultTag")}
        </p>
        <p className="font-mono text-[8px] font-bold">{catNum}</p>
      </div>

      <div className="shelf-spine-art relative h-14 shrink-0 overflow-hidden">
        {artUrl && (
          <img
            src={artUrl}
            alt=""
            aria-hidden="true"
            decoding="async"
            className="absolute inset-0 h-full w-full object-cover"
          />
        )}
        <div className="shelf-spine-art-shade absolute inset-0" />
      </div>

      <div className="shelf-spine-title relative flex min-h-0 flex-1 items-center justify-center overflow-hidden px-1.5">
        <span className="[writing-mode:vertical-rl] rotate-180 truncate text-[11px] font-bold tracking-wide text-zinc-100">
          {game.title}
        </span>
      </div>

      <div className="shelf-spine-label relative z-10 border-t px-1 py-1.5 text-center font-mono">
        <p className="truncate text-[8px] font-bold uppercase text-amber-300">
          {t(`stores.${game.store}`)}
        </p>
        <p className="mt-0.5 truncate text-[7px] tracking-wide text-zinc-400">
          {rec.vaultLabel ? `V:${mediaTag}` : mediaTag}
        </p>
      </div>
    </button>
  );
});

export function ShelfView({
  games,
  soundEnabled,
  dynamicAmbientLighting,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onInspectMediaPath,
  onShelfChanged,
}: ShelfViewProps) {
  const { t, i18n } = useTranslation();
  const shelfGames = useMemo(
    () => games.filter((g) => g.status.archivedOnShelf && g.shelfArchives.length > 0),
    [games],
  );
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [flipped, setFlipped] = useState(false);
  const [inspect3d, setInspect3d] = useState(false);
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [deleteFilesFromDisk, setDeleteFilesFromDisk] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [errorNotice, setErrorNotice] = useState<string | null>(null);
  const [savedDesigns, setSavedDesigns] = useState<Record<string, BoxArtDesign>>({});

  useEffect(() => {
    void listSavedPrintDesigns()
      .then((list) => {
        const map: Record<string, BoxArtDesign> = {};
        for (const item of list) {
          if (!map[item.gameKey]) {
            try {
              map[item.gameKey] = normalizeBoxArtDesign(
                JSON.parse(item.designJson) as Partial<BoxArtDesign>,
              );
            } catch {
              // ignore malformed JSON
            }
          }
        }
        setSavedDesigns(map);
      })
      .catch(() => {});
  }, []);

  const selectedGame = shelfGames[selectedIndex] ?? null;
  const coverUrl = useCachedImageDataUrl(selectedGame?.metadata?.coverPath);
  const heroUrl = useCachedImageDataUrl(
    selectedGame?.metadata?.heroPath ?? selectedGame?.metadata?.coverPath,
  );
  const logoUrl = useCachedImageDataUrl(selectedGame?.metadata?.logoPath);
  const selectedDesign = useMemo(() => {
    if (!selectedGame) return null;
    const key = `${selectedGame.store}:${selectedGame.storeAppId}`;
    return (
      savedDesigns[key] ??
      buildAutoDesign(selectedGame, `#${String(selectedIndex + 1).padStart(3, "0")}`)
    );
  }, [selectedGame, selectedIndex, savedDesigns]);
  const activeArchive = selectedGame?.shelfArchives[0] ?? null;
  const vaultSiblings = useMemo(() => {
    if (!activeArchive?.vaultId) return [];
    return shelfGames.filter((g) =>
      g.shelfArchives.some((a) => a.vaultId && a.vaultId === activeArchive.vaultId),
    );
  }, [activeArchive, shelfGames]);

  useEffect(() => {
    if (selectedIndex >= shelfGames.length && shelfGames.length > 0) {
      setSelectedIndex(0);
    }
  }, [selectedIndex, shelfGames.length]);

  const selectAndFocus = useCallback(
    (idx: number, openInspector = false) => {
      if (shelfGames.length === 0) return;
      const bounded = (idx + shelfGames.length) % shelfGames.length;
      setSelectedIndex(bounded);
      const g = shelfGames[bounded];
      playConsoleSelectSound(soundEnabled);
      onFocusGame(
        g.title,
        g.store,
        g.storeAppId,
        g.metadata?.coverPath ?? g.metadata?.heroPath ?? g.metadata?.iconPath ?? null,
      );
      if (openInspector) {
        setFlipped(false);
        setDeleteConfirmOpen(false);
        setDeleteFilesFromDisk(false);
        setErrorNotice(null);
        setInspectorOpen(true);
      }
    },
    [onFocusGame, shelfGames, soundEnabled],
  );

  const handleConfirmDelete = async () => {
    if (!selectedGame || !activeArchive) return;
    setDeleting(true);
    setErrorNotice(null);
    setStatusNotice(null);
    try {
      const res = await deleteShelfArchive(activeArchive.archiveId, deleteFilesFromDisk);
      setDeleteConfirmOpen(false);
      setDeleteFilesFromDisk(false);
      if (selectedGame.shelfArchives.length <= 1) {
        setInspectorOpen(false);
        setInspect3d(false);
      }
      if (deleteFilesFromDisk && res.storageWasOffline) {
        setStatusNotice(
          t("views.shelf.deleteSuccessStorageOffline", { title: selectedGame.title }),
        );
      } else if (res.deletedFromStorage) {
        setStatusNotice(
          t("views.shelf.deleteSuccessWithStorage", { title: selectedGame.title }),
        );
      } else {
        setStatusNotice(
          t("views.shelf.deleteSuccessCatalogOnly", { title: selectedGame.title }),
        );
      }
      onShelfChanged?.();
    } catch (err) {
      setErrorNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setDeleting(false);
    }
  };

  useGamepad((action) => {
    if (shelfGames.length === 0) return;
    if (action === "left") {
      selectAndFocus(selectedIndex - 1);
    } else if (action === "right") {
      selectAndFocus(selectedIndex + 1);
    } else if (action === "confirm") {
      if (!inspectorOpen) {
        setFlipped(false);
        setInspectorOpen(true);
      } else {
        setFlipped((f) => !f);
      }
    } else if (action === "cancel" && inspectorOpen) {
      setInspectorOpen(false);
    }
  });

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (shelfGames.length === 0) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        selectAndFocus(selectedIndex - 1);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        selectAndFocus(selectedIndex + 1);
      } else if (e.key === "Enter" && !inspectorOpen) {
        setFlipped(false);
        setInspectorOpen(true);
      } else if (e.key === "Escape" && inspectorOpen) {
        setInspectorOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [shelfGames.length, selectedIndex, inspectorOpen, selectAndFocus]);

  if (shelfGames.length === 0) {
    return (
      <div className="space-y-3">
        {statusNotice && (
          <div className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
            {statusNotice}
          </div>
        )}
        <div className="rounded-md border border-dashed border-white/15 bg-[#111318] p-10 text-center">
          <Disc3 className="mx-auto h-10 w-10 text-zinc-600" aria-hidden="true" />
          <p className="mt-3 text-sm font-semibold text-white">{t("views.shelf.emptyTitle")}</p>
          <p className="mt-1 text-xs text-zinc-400">{t("views.shelf.emptyBody")}</p>
        </div>
      </div>
    );
  }

  const catalogIdText = `#${String(selectedIndex + 1).padStart(3, "0")}`;
  const ratioPct =
    activeArchive && activeArchive.originalSizeBytes > 0
      ? Math.round((activeArchive.compressedSizeBytes / activeArchive.originalSizeBytes) * 100)
      : 100;

  return (
    <div className="space-y-5">
      {statusNotice && (
        <div className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
          {statusNotice}
        </div>
      )}
      {errorNotice && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200">
          {errorNotice}
        </div>
      )}
      <div className="flex items-center justify-between font-mono text-xs text-zinc-400">
        <span>{t("views.shelf.keyboardHint")}</span>
        <span>
          {selectedIndex + 1} / {shelfGames.length}
        </span>
      </div>

      {/* Physical Shelf Spines Rack */}
      <div className="shelf-rack rounded-md p-3 sm:p-5">
        <div className="shelf-rack-interior flex items-end gap-2 overflow-x-auto px-3 pb-5 pt-5 sm:gap-2.5 sm:px-5 sm:pb-6 sm:pt-6">
          {shelfGames.map((game, idx) => {
            const rec = game.shelfArchives[0];
            return (
              <ShelfSpine
                key={`${game.store}-${game.storeAppId}-${rec.archiveId}`}
                game={game}
                idx={idx}
                isSelected={idx === selectedIndex}
                dynamicAmbientLighting={dynamicAmbientLighting}
                onSelect={selectAndFocus}
              />
            );
          })}
        </div>

        <div className="shelf-ledge h-4 rounded-b-sm" />
      </div>

      {/* 3D CSS Case Inspector */}
      {inspectorOpen && selectedGame && activeArchive && (
        <section
          aria-label={selectedGame.title}
          className="shelf-inspector grid gap-6 rounded-md border border-[rgb(var(--ambient-primary)/0.4)] bg-[#111318] p-6 lg:grid-cols-[260px_1fr]"
        >
          <div className="flex flex-col items-center gap-3">
            <div className="case-perspective h-80 w-60">
              <div
                className={`case-3d-inner h-full w-full ${flipped ? "case-3d-flipped" : ""}`}
              >
                {/* Front Face */}
                <div className="case-face absolute inset-0 flex flex-col justify-between overflow-hidden rounded-md border-2 border-[rgb(var(--ambient-primary)/0.5)] bg-[#0D0F14] shadow-2xl">
                  {coverUrl && (
                    <img
                      src={coverUrl}
                      alt={selectedGame.title}
                      decoding="async"
                      className="absolute inset-0 h-full w-full object-cover opacity-55"
                    />
                  )}
                  <div className="relative z-10 flex items-center justify-between border-b border-white/15 bg-black/75 px-3 py-2 font-mono text-[10px] font-bold tracking-widest text-amber-300">
                    <span>{t("views.shelf.caseHeaderBadge")}</span>
                    <span>{catalogIdText}</span>
                  </div>
                  <div className="relative z-10 my-auto space-y-2 px-4 text-center">
                    {!coverUrl && (
                      <Disc3 className="mx-auto h-12 w-12 text-amber-400" aria-hidden="true" />
                    )}
                    <h3 className="line-clamp-3 rounded-sm bg-black/80 px-2 py-1 text-base font-extrabold text-white">
                      {selectedGame.title}
                    </h3>
                  </div>
                  <div className="relative z-10 flex items-center justify-between border-t border-white/15 bg-black/80 px-3 py-2 font-mono text-[10px] text-zinc-200">
                    <span>{localizeMediaLabel(t, activeArchive.mediaLabel)}</span>
                    <span>
                      {t("views.shelf.volumeTag", { count: activeArchive.volumeCount })}
                    </span>
                  </div>
                </div>

                {/* Back Face */}
                <div className="case-face-back absolute inset-0 flex flex-col justify-between rounded-md border-2 border-emerald-500/45 bg-[#090A0D] p-4 shadow-2xl">
                  <div className="space-y-2 text-xs">
                    <p className="font-bold text-white">{selectedGame.title}</p>
                    <div className="space-y-1 font-mono text-[11px] text-zinc-300">
                      <p>
                        {t("views.shelf.catalogNumber")}: {catalogIdText}
                      </p>
                      <p>
                        {t("views.shelf.rawVsCompressed")}:{" "}
                        {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                        {formatBytes(activeArchive.compressedSizeBytes)}
                      </p>
                      <p>
                        {t("views.shelf.compressionRatio")}: {ratioPct}%
                      </p>
                      <p>
                        {t("views.shelf.mediaType")}:{" "}
                        {localizeMediaLabel(t, activeArchive.mediaLabel)}
                      </p>
                      <p>
                        {t("views.shelf.archivedDate")}:{" "}
                        {formatLocaleDate(activeArchive.archivedAt, i18n.language)}
                      </p>
                    </div>
                  </div>
                  <p className="truncate font-mono text-[10px] text-zinc-500">
                    {activeArchive.archiveId}
                  </p>
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setFlipped((f) => !f)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3.5 py-1.5 font-mono text-xs font-medium text-zinc-200 hover:border-amber-400"
            >
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              {flipped ? t("views.shelf.flipToFront") : t("views.shelf.flipToBack")}
            </button>
          </div>

          <div className="flex flex-col justify-between space-y-4">
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="flex flex-wrap items-center gap-2 font-mono">
                  <span className="text-xs font-bold text-amber-400">
                    {catalogIdText} · {localizeMediaLabel(t, activeArchive.mediaLabel)}
                  </span>
                  {activeArchive.vaultLabel && (
                    <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
                      {t("views.shelf.vaultSharedBadge", { label: activeArchive.vaultLabel })}
                    </span>
                  )}
                </div>
                <h2 className="mt-1 text-2xl font-bold text-white">{selectedGame.title}</h2>
                <p className="mt-1 truncate font-mono text-xs text-zinc-400">
                  {activeArchive.archivePath}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setInspectorOpen(false)}
                aria-label={t("views.shelf.closeInspector")}
                className="rounded-sm border border-white/15 bg-[#090A0D] p-1.5 text-zinc-400 hover:text-white"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="grid gap-3 font-mono sm:grid-cols-3">
              <div className="rounded-sm border border-white/10 bg-[#090A0D] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.rawVsCompressed")}</p>
                <p className="mt-1 font-semibold text-white">
                  {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                  {formatBytes(activeArchive.compressedSizeBytes)}
                </p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[#090A0D] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.compressionRatio")}</p>
                <p className="mt-1 font-semibold text-emerald-400">{ratioPct}%</p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[#090A0D] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.archivedDate")}</p>
                <p className="mt-1 font-semibold text-white">
                  {formatLocaleDate(activeArchive.archivedAt, i18n.language)}
                </p>
              </div>
            </div>

            {vaultSiblings.length > 1 && (
              <div className="rounded-sm border border-amber-500/30 bg-amber-500/10 p-3 text-xs">
                <p className="font-mono font-semibold text-amber-200">
                  {t("views.shelf.vaultSiblingsLabel")} ({vaultSiblings.length})
                </p>
                <div className="mt-1.5 flex flex-wrap gap-1.5">
                  {vaultSiblings.map((sib) => (
                    <span
                      key={`${sib.store}:${sib.storeAppId}`}
                      className="rounded-sm border border-amber-500/30 bg-[#090A0D] px-2 py-0.5 text-[11px] text-zinc-200"
                    >
                      {sib.title}
                    </span>
                  ))}
                </div>
              </div>
            )}

            <div className="flex flex-wrap gap-2.5">
              <button
                type="button"
                onClick={() => onRestoreArchivePath(activeArchive.archivePath)}
                className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
              >
                <HardDrive className="h-4 w-4" aria-hidden="true" />
                {t("views.shelf.restoreAction")}
              </button>
              <button
                type="button"
                onClick={() => onPrintBoxArt(selectedGame)}
                className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[#181B22] px-4 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
              >
                <Printer className="h-4 w-4 text-amber-400" aria-hidden="true" />
                {t("views.shelf.printArtAction")}
              </button>
              <button
                type="button"
                onClick={() => onInspectMediaPath(activeArchive.archivePath)}
                className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[#181B22] px-4 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400"
              >
                <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
                {t("views.shelf.healthCheckAction")}
              </button>
              <button
                type="button"
                onClick={() => setInspect3d((v) => !v)}
                className={`inline-flex items-center gap-2 rounded-sm border px-4 py-2 text-xs font-medium ${
                  inspect3d
                    ? "border-amber-400 bg-amber-500/20 text-amber-300"
                    : "border-white/15 bg-[#181B22] text-zinc-200 hover:border-amber-400"
                }`}
              >
                <Box className="h-4 w-4 text-amber-400" aria-hidden="true" />
                {inspect3d ? t("views.shelf.close3dToggle") : t("views.shelf.inspect3dToggle")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setDeleteConfirmOpen((v) => !v);
                  setDeleteFilesFromDisk(false);
                  setErrorNotice(null);
                }}
                className="inline-flex items-center gap-2 rounded-sm border border-rose-500/35 bg-rose-500/10 px-4 py-2 text-xs font-medium text-rose-300 hover:border-rose-400 hover:bg-rose-500/20"
              >
                <Trash2 className="h-4 w-4" aria-hidden="true" />
                {t("views.shelf.deleteAction")}
              </button>
            </div>

            {deleteConfirmOpen && (
              <div className="space-y-3 rounded-sm border border-rose-500/45 bg-rose-950/30 p-3.5 text-xs">
                <div className="flex items-start gap-2 text-rose-200">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" aria-hidden="true" />
                  <div className="space-y-1">
                    <p className="font-bold text-white">{t("views.shelf.deleteConfirmTitle")}</p>
                    <p className="text-zinc-300">
                      {t("views.shelf.deleteConfirmBody", {
                        title: selectedGame.title,
                        path: activeArchive.archivePath,
                      })}
                    </p>
                  </div>
                </div>
                <label className="flex cursor-pointer items-center gap-2 rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-zinc-200">
                  <input
                    type="checkbox"
                    checked={deleteFilesFromDisk}
                    onChange={(e) => setDeleteFilesFromDisk(e.target.checked)}
                    className="h-4 w-4 accent-rose-500"
                  />
                  <span>{t("views.shelf.deleteFilesOption")}</span>
                </label>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    disabled={deleting}
                    onClick={() => void handleConfirmDelete()}
                    className="inline-flex items-center gap-1.5 rounded-sm bg-rose-600 px-3.5 py-1.5 font-bold text-white hover:bg-rose-500 disabled:opacity-50"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.shelf.deleteConfirmButton")}
                  </button>
                  <button
                    type="button"
                    disabled={deleting}
                    onClick={() => {
                      setDeleteConfirmOpen(false);
                      setDeleteFilesFromDisk(false);
                    }}
                    className="rounded-sm border border-white/15 bg-[#181B22] px-3 py-1.5 text-zinc-200 hover:border-white/30"
                  >
                    {t("views.shelf.deleteCancelButton")}
                  </button>
                </div>
              </div>
            )}
          </div>
        </section>
      )}

      {inspectorOpen && inspect3d && selectedDesign && (
        <section className="rounded-md border border-white/10 bg-[#111318] p-4">
          <BoxArt3DViewer
            design={selectedDesign}
            coverUrl={coverUrl}
            heroUrl={heroUrl}
            logoUrl={logoUrl}
            qrMatrix={null}
          />
        </section>
      )}
    </div>
  );
}
