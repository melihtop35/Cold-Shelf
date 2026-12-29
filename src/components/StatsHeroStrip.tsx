import { Disc3, HardDrive, ShieldCheck } from "lucide-react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { formatBytes, type CatalogStats } from "../types/ipc";

interface StatsHeroStripProps {
  stats: CatalogStats;
}

export const StatsHeroStrip = memo(function StatsHeroStrip({ stats }: StatsHeroStripProps) {
  const { t } = useTranslation();

  return (
    <section
      data-cs-part="library-stats"
      aria-label={t("stats.gamesOnShelf")}
      className="grid gap-3 md:grid-cols-3"
    >
      <div data-cs-part="library-stat-card" className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] px-4 py-3 transition-colors hover:border-amber-500/40">
        <div className="flex items-center justify-between font-mono text-[11px] uppercase tracking-wider text-zinc-400">
          <span>{t("stats.gamesOnShelf")}</span>
          <Disc3 className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
        </div>
        <div className="mt-1.5 flex items-baseline justify-between gap-2">
          <p className="font-mono text-xl font-bold text-white">{stats.archivedCount}</p>
          <p className="truncate font-mono text-[11px] text-zinc-400">
            {stats.archivedCount > 0
              ? t("stats.healthDetail", {
                  verified: stats.verifiedOrParityCount,
                  total: stats.archivedCount,
                })
              : t("stats.noArchivesYet")}
          </p>
        </div>
      </div>

      <div data-cs-part="library-stat-card" className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] px-4 py-3 transition-colors hover:border-emerald-500/40">
        <div className="flex items-center justify-between font-mono text-[11px] uppercase tracking-wider text-zinc-400">
          <span>{t("stats.compressionSavings")}</span>
          <HardDrive className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
        </div>
        <div className="mt-1.5 flex items-baseline justify-between gap-2">
          <p className="font-mono text-xl font-bold text-emerald-400">
            {stats.archivedCount > 0 ? formatBytes(stats.totalSavedBytes) : "0 B"}
          </p>
          <p className="truncate font-mono text-[11px] text-zinc-400">
            {t("stats.savingsDetail", {
              raw: formatBytes(stats.totalOriginalBytes),
              compressed: formatBytes(stats.totalCompressedBytes),
              saved: formatBytes(stats.totalSavedBytes),
            })}
          </p>
        </div>
      </div>

      <div data-cs-part="library-stat-card" className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] px-4 py-3 transition-colors hover:border-emerald-500/40">
        <div className="flex items-center justify-between font-mono text-[11px] uppercase tracking-wider text-zinc-400">
          <span>{t("stats.shelfHealth")}</span>
          <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
        </div>
        <div className="mt-1.5 flex items-center gap-3">
          <p className="font-mono text-xl font-bold text-white">{stats.healthPct}%</p>
          <div className="h-1.5 flex-1 overflow-hidden rounded-sm bg-[color:var(--surface-plate)]">
            <div
              className="h-full bg-emerald-500 transition-[width] duration-300"
              style={{ width: `${stats.healthPct}%` }}
            />
          </div>
          <span className="font-mono text-[11px] text-emerald-400">
            {stats.verifiedOrParityCount}/{stats.archivedCount}
          </span>
        </div>
      </div>
    </section>
  );
});
