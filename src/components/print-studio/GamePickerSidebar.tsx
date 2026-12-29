import { Cloud, Disc3, HardDrive, Layers, Search } from "lucide-react";
import { useMemo, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import type { SavedPrintDesign, UnifiedGameEntry } from "../../types/ipc";

interface GamePickerSidebarProps {
  games: UnifiedGameEntry[];
  savedDesigns: SavedPrintDesign[];
  selectedGameKey: string;
  activeTab: "games" | "saved";
  onChangeTab: (tab: "games" | "saved") => void;
  onSelectGame: (game: UnifiedGameEntry) => void;
  childrenSavedSlot: React.ReactNode;
  maxHeightPx?: number | null;
}

export function GamePickerSidebar({
  games,
  savedDesigns,
  selectedGameKey,
  activeTab,
  onChangeTab,
  onSelectGame,
  childrenSavedSlot,
  maxHeightPx,
}: GamePickerSidebarProps) {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");

  const filteredGames = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return games;
    return games.filter(
      (g) =>
        g.title.toLowerCase().includes(q) ||
        g.store.toLowerCase().includes(q) ||
        g.storeAppId.toLowerCase().includes(q),
    );
  }, [games, search]);

  const savedCountByGameKey = useMemo(() => {
    const counts: Record<string, number> = {};
    for (const d of savedDesigns) {
      counts[d.gameKey] = (counts[d.gameKey] ?? 0) + 1;
    }
    return counts;
  }, [savedDesigns]);

  return (
    <aside
      style={
        maxHeightPx && maxHeightPx > 0
          ? ({ "--studio-col-h": `${Math.round(maxHeightPx)}px` } as CSSProperties)
          : undefined
      }
      className="flex flex-col rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] lg:max-h-[var(--studio-col-h,780px)]"
    >
      <div className="grid grid-cols-2 border-b border-white/[0.08] p-1.5">
        <button
          type="button"
          onClick={() => onChangeTab("games")}
          className={`rounded-sm px-2 py-1.5 text-[11px] font-bold uppercase tracking-wider ${
            activeTab === "games"
              ? "bg-amber-500 text-zinc-950"
              : "text-zinc-400 hover:text-white"
          }`}
        >
          {t("views.print.tabs.games", { count: games.length })}
        </button>
        <button
          type="button"
          onClick={() => onChangeTab("saved")}
          className={`inline-flex items-center justify-center gap-1 rounded-sm px-2 py-1.5 text-[11px] font-bold uppercase tracking-wider ${
            activeTab === "saved"
              ? "bg-amber-500 text-zinc-950"
              : "text-zinc-400 hover:text-white"
          }`}
        >
          <Layers className="h-3 w-3" aria-hidden="true" />
          {t("views.print.tabs.savedDesigns", { count: savedDesigns.length })}
        </button>
      </div>

      {activeTab === "games" ? (
        <div className="flex min-h-0 flex-1 flex-col">
          <div className="border-b border-white/[0.06] p-2.5">
            <div className="relative">
              <Search
                className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
                aria-hidden="true"
              />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t("views.print.searchPlaceholder")}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] py-1.5 pl-8 pr-2.5 text-xs text-white placeholder:text-zinc-500"
              />
            </div>
          </div>

          <div className="flex-1 space-y-1 overflow-y-auto overscroll-contain p-2">
            {filteredGames.map((g) => {
              const key = `${g.store}:${g.storeAppId}`;
              const active = key === selectedGameKey;
              const designCount = savedCountByGameKey[key] ?? 0;
              return (
                <button
                  key={`${key}:${g.installPath ?? "cloud"}`}
                  type="button"
                  onClick={() => onSelectGame(g)}
                  className={`flex w-full items-center justify-between gap-2 rounded-sm border px-2.5 py-2 text-left transition-colors ${
                    active
                      ? "border-amber-500/60 bg-amber-500/15 text-white"
                      : "border-white/[0.05] bg-[color:var(--surface-base)]/70 text-zinc-300 hover:border-white/15 hover:text-white"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold">{g.title}</div>
                    <div className="flex items-center gap-1.5 font-mono text-[10px] text-zinc-500">
                      <span>{t(`stores.${g.store}`)}</span>
                      {g.metadata?.releaseYear && <span>· {g.metadata.releaseYear}</span>}
                    </div>
                  </div>
                  <span className="flex shrink-0 items-center gap-1.5">
                    {designCount > 0 && (
                      <span
                        title={t("views.print.gameSavedDesignsCount", { count: designCount })}
                        className="inline-flex items-center gap-0.5 rounded-xs border border-amber-500/40 bg-amber-500/15 px-1 py-0.5 font-mono text-[9px] font-bold text-amber-300"
                      >
                        <Layers className="h-2.5 w-2.5" aria-hidden="true" />
                        {designCount}
                      </span>
                    )}
                    {g.status.archivedOnShelf ? (
                      <Disc3 className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    ) : g.status.installed ? (
                      <HardDrive className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                    ) : (
                      <Cloud className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
                    )}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">{childrenSavedSlot}</div>
      )}
    </aside>
  );
}
