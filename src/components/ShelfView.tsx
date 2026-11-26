import {
  Disc3,
  HardDrive,
  Printer,
  RotateCcw,
  ShieldCheck,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import {
  formatBytes,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import { playConsoleSelectSound } from "../utils/soundFx";

interface ShelfViewProps {
  games: UnifiedGameEntry[];
  soundEnabled: boolean;
  onFocusGame: (title: string, store: StoreKind, appId: string) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onInspectMediaPath: (path: string) => void;
}

const SPINE_ACCENTS = [
  "from-sky-500/80 to-blue-700/90",
  "from-emerald-500/80 to-teal-700/90",
  "from-violet-500/80 to-indigo-700/90",
  "from-amber-500/80 to-orange-700/90",
  "from-rose-500/80 to-pink-700/90",
];

function inferMediaTypeTag(mediaLabel: string, archivePath: string): string {
  const lower = `${mediaLabel} ${archivePath}`.toLowerCase();
  if (lower.includes(".iso") || lower.includes("dvd") || lower.includes("bd")) return "ISO";
  if (lower.includes("sd")) return "SD";
  return "USB";
}

export function ShelfView({
  games,
  soundEnabled,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onInspectMediaPath,
}: ShelfViewProps) {
  const { t } = useTranslation();
  const shelfGames = useMemo(
    () => games.filter((g) => g.status.archivedOnShelf && g.shelfArchives.length > 0),
    [games],
  );
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [flipped, setFlipped] = useState(false);

  const selectedGame = shelfGames[selectedIndex] ?? null;

  useEffect(() => {
    if (selectedIndex >= shelfGames.length && shelfGames.length > 0) {
      setSelectedIndex(0);
    }
  }, [selectedIndex, shelfGames.length]);

  function selectAndFocus(idx: number, openInspector = false) {
    if (shelfGames.length === 0) return;
    const bounded = (idx + shelfGames.length) % shelfGames.length;
    setSelectedIndex(bounded);
    const g = shelfGames[bounded];
    playConsoleSelectSound(soundEnabled);
    onFocusGame(g.title, g.store, g.storeAppId);
    if (openInspector) {
      setFlipped(false);
      setInspectorOpen(true);
    }
  }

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
  });

  if (shelfGames.length === 0) {
    return (
      <div className="rounded-2xl border border-dashed border-slate-800 bg-slate-900/40 p-10 text-center">
        <Disc3 className="mx-auto h-10 w-10 text-slate-600" aria-hidden="true" />
        <p className="mt-3 text-sm font-semibold text-white">{t("views.shelf.emptyTitle")}</p>
        <p className="mt-1 text-xs text-slate-400">{t("views.shelf.emptyBody")}</p>
      </div>
    );
  }

  const activeArchive = selectedGame?.shelfArchives[0] ?? null;
  const vaultSiblings = useMemo(() => {
    if (!activeArchive?.vaultId) return [];
    return shelfGames.filter((g) =>
      g.shelfArchives.some((a) => a.vaultId && a.vaultId === activeArchive.vaultId),
    );
  }, [activeArchive, shelfGames]);
  const catalogIdText = `#${String(selectedIndex + 1).padStart(3, "0")}`;
  const ratioPct =
    activeArchive && activeArchive.originalSizeBytes > 0
      ? Math.round((activeArchive.compressedSizeBytes / activeArchive.originalSizeBytes) * 100)
      : 100;

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between text-xs text-slate-400">
        <span>{t("views.shelf.keyboardHint")}</span>
        <span>
          {selectedIndex + 1} / {shelfGames.length}
        </span>
      </div>

      {/* Physical Shelf Spines Row */}
      <div className="rounded-3xl border border-slate-800/80 bg-slate-950/75 p-6">
        <div className="flex items-end gap-2.5 overflow-x-auto px-2 pb-4">
          {shelfGames.map((game, idx) => {
            const rec = game.shelfArchives[0];
            const isSelected = idx === selectedIndex;
            const mediaTag = inferMediaTypeTag(rec.mediaLabel, rec.archivePath);
            const gradient = SPINE_ACCENTS[idx % SPINE_ACCENTS.length];
            const catNum = `#${String(idx + 1).padStart(3, "0")}`;

            return (
              <button
                key={`${game.store}-${game.storeAppId}-${rec.archiveId}`}
                type="button"
                aria-label={game.title}
                onClick={() => selectAndFocus(idx, true)}
                onFocus={() => selectAndFocus(idx, false)}
                className={`group relative flex h-64 w-14 shrink-0 flex-col justify-between overflow-hidden rounded-t-lg rounded-b-sm border text-left transition-all duration-300 ${
                  isSelected
                    ? "-translate-y-3 scale-105 border-[rgb(var(--ambient-primary))] shadow-[0_14px_30px_-8px_rgb(var(--ambient-glow)/0.65)]"
                    : "border-slate-700/80 bg-slate-900 hover:-translate-y-1.5 hover:border-slate-500"
                }`}
              >
                <div className={`w-full bg-gradient-to-b ${gradient} px-1 py-1.5 text-center`}>
                  <p className="text-[9px] font-black tracking-widest text-white">COLDSHELF</p>
                  <p className="text-[8px] font-mono text-white/90">{catNum}</p>
                </div>

                <div className="flex flex-1 items-center justify-center overflow-hidden px-1">
                  <span className="[writing-mode:vertical-rl] rotate-180 truncate text-xs font-bold tracking-wide text-slate-100">
                    {game.title}
                  </span>
                </div>

                <div className="border-t border-slate-800 bg-slate-950/90 px-1 py-1.5 text-center">
                  <p className="truncate text-[9px] font-semibold uppercase text-sky-300">
                    {game.store}
                  </p>
                  <p className="truncate text-[8px] font-mono text-slate-400">
                    {rec.vaultLabel ? `V:${mediaTag}` : mediaTag}
                  </p>
                </div>
              </button>
            );
          })}
        </div>

        <div className="shelf-ledge h-4 rounded-xl border border-slate-700/70 bg-gradient-to-b from-slate-800 to-slate-900" />
      </div>

      {/* 3D CSS Case Inspector */}
      {inspectorOpen && selectedGame && activeArchive && (
        <section
          aria-label={selectedGame.title}
          className="grid gap-6 rounded-3xl border border-[rgb(var(--ambient-primary)/0.45)] bg-slate-900/85 p-6 backdrop-blur lg:grid-cols-[260px_1fr]"
        >
          <div className="flex flex-col items-center gap-3">
            <div className="case-perspective h-80 w-60">
              <div
                className={`case-3d-inner h-full w-full ${flipped ? "case-3d-flipped" : ""}`}
              >
                {/* Front Face */}
                <div className="case-face absolute inset-0 flex flex-col justify-between overflow-hidden rounded-2xl border-2 border-sky-400/50 bg-gradient-to-br from-slate-900 via-slate-950 to-sky-950/80 p-4 shadow-2xl">
                  <div className="flex items-center justify-between border-b border-white/10 pb-2 text-[10px] font-bold tracking-widest text-sky-300">
                    <span>COLDSHELF PHYSICAL</span>
                    <span>{catalogIdText}</span>
                  </div>
                  <div className="my-auto space-y-2 text-center">
                    <Disc3
                      className="mx-auto h-14 w-14 text-[rgb(var(--ambient-primary))]"
                      aria-hidden="true"
                    />
                    <h3 className="line-clamp-3 text-base font-extrabold text-white">
                      {selectedGame.title}
                    </h3>
                    <span className="inline-block rounded-full border border-sky-400/40 bg-sky-500/15 px-2.5 py-0.5 text-[11px] font-semibold uppercase text-sky-200">
                      {t(`stores.${selectedGame.store}`)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between border-t border-white/10 pt-2 text-[11px] text-slate-300">
                    <span>{activeArchive.mediaLabel}</span>
                    <span>
                      {t("views.shelf.volumeTag", { count: activeArchive.volumeCount })}
                    </span>
                  </div>
                </div>

                {/* Back Face */}
                <div className="case-face-back absolute inset-0 flex flex-col justify-between rounded-2xl border-2 border-emerald-400/45 bg-slate-950 p-4 shadow-2xl">
                  <div className="space-y-2 text-xs">
                    <p className="font-bold text-white">{selectedGame.title}</p>
                    <div className="space-y-1 text-[11px] text-slate-300">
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
                        {t("views.shelf.mediaType")}: {activeArchive.mediaLabel}
                      </p>
                      <p>
                        {t("views.shelf.archivedDate")}:{" "}
                        {new Date(activeArchive.archivedAt).toLocaleDateString()}
                      </p>
                    </div>
                  </div>
                  <p className="truncate font-mono text-[10px] text-slate-500">
                    {activeArchive.archiveId}
                  </p>
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setFlipped((f) => !f)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3.5 py-1.5 text-xs font-medium text-slate-200 hover:border-sky-400"
            >
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              {flipped ? t("views.shelf.flipToFront") : t("views.shelf.flipToBack")}
            </button>
          </div>

          <div className="flex flex-col justify-between space-y-4">
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-xs font-mono text-[rgb(var(--ambient-primary))]">
                    {catalogIdText} · {activeArchive.mediaLabel}
                  </span>
                  {activeArchive.vaultLabel && (
                    <span className="rounded-md border border-violet-500/40 bg-violet-500/15 px-2 py-0.5 text-[11px] font-semibold text-violet-200">
                      {t("views.shelf.vaultSharedBadge", { label: activeArchive.vaultLabel })}
                    </span>
                  )}
                </div>
                <h2 className="mt-1 text-2xl font-bold text-white">{selectedGame.title}</h2>
                <p className="mt-1 truncate text-xs text-slate-400">{activeArchive.archivePath}</p>
              </div>
              <button
                type="button"
                onClick={() => setInspectorOpen(false)}
                aria-label={t("views.shelf.closeInspector")}
                className="rounded-lg border border-slate-700 bg-slate-950 p-1.5 text-slate-400 hover:text-white"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="grid gap-3 sm:grid-cols-3">
              <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3 text-xs">
                <p className="text-slate-400">{t("views.shelf.rawVsCompressed")}</p>
                <p className="mt-1 font-semibold text-white">
                  {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                  {formatBytes(activeArchive.compressedSizeBytes)}
                </p>
              </div>
              <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3 text-xs">
                <p className="text-slate-400">{t("views.shelf.compressionRatio")}</p>
                <p className="mt-1 font-semibold text-emerald-300">{ratioPct}%</p>
              </div>
              <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3 text-xs">
                <p className="text-slate-400">{t("views.shelf.archivedDate")}</p>
                <p className="mt-1 font-semibold text-white">
                  {new Date(activeArchive.archivedAt).toLocaleDateString()}
                </p>
              </div>
            </div>

            {vaultSiblings.length > 1 && (
              <div className="rounded-xl border border-violet-500/30 bg-violet-500/10 p-3 text-xs">
                <p className="font-semibold text-violet-200">
                  {t("views.shelf.vaultSiblingsLabel")} ({vaultSiblings.length})
                </p>
                <div className="mt-1.5 flex flex-wrap gap-1.5">
                  {vaultSiblings.map((sib) => (
                    <span
                      key={`${sib.store}:${sib.storeAppId}`}
                      className="rounded-md border border-violet-400/30 bg-slate-950/70 px-2 py-0.5 text-[11px] text-slate-200"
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
                className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-sky-400"
              >
                <HardDrive className="h-4 w-4" aria-hidden="true" />
                {t("views.shelf.restoreAction")}
              </button>
              <button
                type="button"
                onClick={() => onPrintBoxArt(selectedGame)}
                className="inline-flex items-center gap-2 rounded-xl border border-slate-700 bg-slate-950 px-4 py-2 text-xs font-medium text-slate-200 hover:border-sky-400"
              >
                <Printer className="h-4 w-4 text-sky-400" aria-hidden="true" />
                {t("views.shelf.printArtAction")}
              </button>
              <button
                type="button"
                onClick={() => onInspectMediaPath(activeArchive.archivePath)}
                className="inline-flex items-center gap-2 rounded-xl border border-slate-700 bg-slate-950 px-4 py-2 text-xs font-medium text-slate-200 hover:border-emerald-400"
              >
                <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
                {t("views.shelf.healthCheckAction")}
              </button>
            </div>
          </div>
        </section>
      )}
    </div>
  );
}
