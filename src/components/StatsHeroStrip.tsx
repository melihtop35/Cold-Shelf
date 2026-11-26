import { Disc3, HardDrive, ShieldCheck } from "lucide-react";
import { useTranslation } from "react-i18next";
import { formatBytes, type CatalogStats } from "../types/ipc";

interface StatsHeroStripProps {
  stats: CatalogStats;
}

export function StatsHeroStrip({ stats }: StatsHeroStripProps) {
  const { t } = useTranslation();

  return (
    <section
      aria-label={t("stats.gamesOnShelf")}
      className="grid gap-3 md:grid-cols-3"
    >
      <div className="rounded-2xl border border-slate-800 bg-slate-900/75 p-4 backdrop-blur transition-colors hover:border-[rgb(var(--ambient-primary)/0.45)]">
        <div className="flex items-center justify-between text-xs text-slate-400">
          <span>{t("stats.gamesOnShelf")}</span>
          <Disc3 className="h-4 w-4 text-[rgb(var(--ambient-primary))]" aria-hidden="true" />
        </div>
        <p className="mt-2 text-2xl font-bold tracking-tight text-white">
          {stats.archivedCount}
        </p>
        <p className="mt-0.5 text-[11px] text-slate-400">
          {stats.archivedCount > 0
            ? t("stats.healthDetail", {
                verified: stats.verifiedOrParityCount,
                total: stats.archivedCount,
              })
            : t("stats.noArchivesYet")}
        </p>
      </div>

      <div className="rounded-2xl border border-slate-800 bg-slate-900/75 p-4 backdrop-blur transition-colors hover:border-[rgb(var(--ambient-accent)/0.45)]">
        <div className="flex items-center justify-between text-xs text-slate-400">
          <span>{t("stats.compressionSavings")}</span>
          <HardDrive className="h-4 w-4 text-[rgb(var(--ambient-accent))]" aria-hidden="true" />
        </div>
        <p className="mt-2 text-lg font-bold tracking-tight text-emerald-300">
          {stats.archivedCount > 0 ? formatBytes(stats.totalSavedBytes) : "0 B"}
        </p>
        <p className="mt-0.5 truncate text-[11px] text-slate-300">
          {t("stats.savingsDetail", {
            raw: formatBytes(stats.totalOriginalBytes),
            compressed: formatBytes(stats.totalCompressedBytes),
            saved: formatBytes(stats.totalSavedBytes),
          })}
        </p>
      </div>

      <div className="rounded-2xl border border-slate-800 bg-slate-900/75 p-4 backdrop-blur transition-colors hover:border-emerald-500/45">
        <div className="flex items-center justify-between text-xs text-slate-400">
          <span>{t("stats.shelfHealth")}</span>
          <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <p className="text-2xl font-bold tracking-tight text-white">{stats.healthPct}%</p>
          <span className="text-[11px] text-emerald-300">
            {stats.verifiedOrParityCount}/{stats.archivedCount}
          </span>
        </div>
        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
          <div
            className="h-full rounded-full bg-emerald-400 transition-all duration-500"
            style={{ width: `${stats.healthPct}%` }}
          />
        </div>
      </div>
    </section>
  );
}
