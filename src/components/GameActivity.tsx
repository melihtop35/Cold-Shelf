import { Activity, CalendarDays, Check, Clock3, Info, LockKeyhole, RefreshCw, Trophy } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getSteamGameActivity, getStoreGameActivity, type StoreGameActivity as ActivityData } from "../types/ipc";
import { getStoreButtonTheme, StoreIcon } from "./StoreIcon";

type ActivityStore = "steam" | "xbox" | "playstation" | "epic" | "gog" | "ea" | "ubisoft" | "amazon";

export function GameActivity({ appId, store }: { appId: string; store: ActivityStore }) {
  const { t, i18n } = useTranslation();
  const [refresh, setRefresh] = useState(0);
  const language = i18n.resolvedLanguage ?? i18n.language;
  const requestKey = JSON.stringify([store, appId, language, refresh]);
  const [result, setResult] = useState<
    { key: string; activity: ActivityData; failed: false } | { key: string; activity: null; failed: true } | null
  >(null);
  const currentResult = result?.key === requestKey ? result : null;
  const activity = currentResult?.activity ?? null;
  const loadFailed = currentResult?.failed ?? false;
  const loading = store !== "amazon" && !currentResult;

  useEffect(() => {
    if (store === "amazon") return;
    let active = true;
    // Let StrictMode's immediate cleanup cancel the first effect before starting a request.
    void Promise.resolve().then(async () => {
      if (!active) return;
      try {
        const activity = await (store === "steam" ? getSteamGameActivity(appId, language) : getStoreGameActivity(store, appId, language));
        if (active) setResult({ key: requestKey, activity, failed: false });
      } catch (reason) {
        if (active) {
          console.warn("Could not load store activity", store, reason);
          setResult({ key: requestKey, activity: null, failed: true });
        }
      }
    });
    return () => { active = false; };
  }, [store, appId, language, requestKey]);

  const date = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(i18n.resolvedLanguage);
  const brand = t(`stores.${store}`);
  const label = (key: string, extra: Record<string, string> = {}) => t(`gameDetail.storeActivity.${key}`, { store: brand, ...extra });
  const dateTime = (seconds: number) => new Date(seconds * 1000).toLocaleString(i18n.resolvedLanguage);
  const achievementsErrorMessage = activity?.errorKind ? label(`errorKind.${activity.errorKind}`) : t("gameDetail.storeActivity.achievementsError");
  const theme = getStoreButtonTheme(store);
  const achievements = activity?.achievements;
  const unlocked = achievements?.filter((item) => item.unlocked).length ?? 0;
  const achievementLabel = t("gameDetail.storeActivity.achievements", { unlocked, total: achievements?.length ?? 0 });
  const percentage = achievements?.length ? Math.round((unlocked / achievements.length) * 100) : 0;

  return (
    <section aria-busy={loading} className="relative overflow-hidden rounded-md border border-white/10 bg-[#0c0f15] shadow-[0_12px_30px_-20px_rgba(0,0,0,0.9)]">
      <div aria-hidden="true" className={`h-0.5 ${theme.topBarClass}`} />
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 opacity-60" style={{ backgroundImage: theme.heroGlowBackground }} />
      <div className="relative space-y-4 p-4 sm:p-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex min-w-0 items-center gap-3">
            <div className={`flex h-11 w-11 shrink-0 items-center justify-center rounded-md border ${theme.badgeClass}`}>
              <StoreIcon store={store} size={21} />
            </div>
            <div className="min-w-0">
              <p className={`font-mono text-[10px] font-semibold uppercase tracking-[0.16em] ${theme.accentTextClass}`}>{brand}</p>
              <h3 className="mt-0.5 text-base font-bold tracking-tight text-white">{label("title")}</h3>
            </div>
          </div>
          {store !== "amazon" && (
            <button type="button" onClick={() => setRefresh((value) => value + 1)} disabled={loading}
              className={`inline-flex min-h-9 items-center justify-center gap-2 rounded-sm px-3 py-2 text-xs font-semibold transition-colors ${theme.buttonClass}`}>
              <RefreshCw aria-hidden="true" className={`h-3.5 w-3.5 ${loading ? "motion-safe:animate-spin" : ""}`} />
              {loading ? t("common.loading") : t("common.refresh")}
            </button>
          )}
        </div>

        {store === "amazon" ? (
          <div className="flex items-start gap-2 rounded-sm border border-white/10 bg-black/20 p-3 text-xs leading-relaxed text-zinc-400">
            <Info aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0" />
            <p>{t("gameDetail.activityUnsupported")}</p>
          </div>
        ) : (
          <div className="flex items-start gap-2 text-xs leading-relaxed text-zinc-400">
            <Activity aria-hidden="true" className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${theme.accentTextClass}`} />
            <div>
              <p>{label("hint")}</p>
              {store === "ubisoft" && <p className="mt-1">{t("gameDetail.storeActivity.ubisoftPlaytimeHint")}</p>}
            </div>
          </div>
        )}

        {loadFailed && <p role="alert" className="rounded-sm border border-amber-400/25 bg-amber-400/10 p-3 text-xs leading-relaxed text-amber-200">{label("error")}</p>}
        {activity && (
          <div className="space-y-4">
            <dl className="grid gap-2 sm:grid-cols-2">
              <div className="min-w-0 rounded-sm border border-white/[0.08] bg-white/[0.035] p-3.5">
                <dt className="flex items-center gap-2 text-xs font-medium text-zinc-400">
                  <Clock3 aria-hidden="true" className={`h-4 w-4 ${theme.accentTextClass}`} />
                  {t("gameDetail.storeActivity.playtime")}:
                </dt>
                {activity.playtimeError && activity.playtimeMinutes == null ? (
                  <dd role="alert" className="mt-2 break-words text-xs leading-relaxed text-amber-300">{t("gameDetail.storeActivity.playtimeError")}</dd>
                ) : (
                  <dd className="mt-2 font-mono text-xl font-bold tracking-tight text-zinc-100">{activity.playtimeMinutes == null
                    ? t("gameDetail.storeActivity.playtimeUnavailable")
                    : t("gameDetail.storeActivity.duration", { hours: Math.floor(activity.playtimeMinutes / 60), minutes: activity.playtimeMinutes % 60 })}</dd>
                )}
              </div>
              <div className="min-w-0 rounded-sm border border-white/[0.08] bg-white/[0.035] p-3.5">
                <dt className="flex items-center gap-2 text-xs font-medium text-zinc-400">
                  <CalendarDays aria-hidden="true" className={`h-4 w-4 ${theme.accentTextClass}`} />
                  {t("gameDetail.storeActivity.lastPlayed")}:
                </dt>
                {(activity.lastPlayed != null || !activity.lastPlayedError) && (
                  <dd className="mt-2 font-mono text-xl font-bold tracking-tight text-zinc-100">{activity.lastPlayed == null ? t("gameDetail.storeActivity.lastPlayedUnavailable") : date(activity.lastPlayed)}</dd>
                )}
                {store === "epic" && activity.lastPlayed != null && (
                  <dd className="mt-2 text-xs leading-relaxed text-zinc-400">{t("gameDetail.storeActivity.epicLastPlayedSource")}</dd>
                )}
                {store === "epic" && activity.lastPlayed == null && !activity.lastPlayedError && (
                  <dd className="mt-2 text-xs leading-relaxed text-zinc-400">{t("gameDetail.storeActivity.epicLastPlayedHint")}</dd>
                )}
                {activity.lastPlayedError && <dd role="alert" className="mt-2 break-words text-xs leading-relaxed text-amber-300">{t("gameDetail.storeActivity.lastPlayedError")}</dd>}
              </div>
            </dl>

            {activity.achievementsError && (
              <p role="alert" className="rounded-sm border border-amber-400/25 bg-amber-400/10 p-3 text-xs leading-relaxed text-amber-200">{achievementsErrorMessage}</p>
            )}
            {activity.staleSince != null && (
              <p className="rounded-sm border border-white/[0.08] bg-black/20 p-3 text-xs leading-relaxed text-zinc-400">{label("staleNotice", { date: dateTime(activity.staleSince) })}</p>
            )}
            {achievements ? (
              <div className="overflow-hidden rounded-sm border border-white/[0.08] bg-black/20">
                <div className="space-y-3 border-b border-white/[0.08] p-3.5">
                  <div className="flex items-center justify-between gap-3">
                    <h4 className="flex min-w-0 items-center gap-2 text-sm font-semibold text-zinc-100">
                      <Trophy aria-hidden="true" className={`h-4 w-4 shrink-0 ${theme.accentTextClass}`} />
                      {achievementLabel}
                    </h4>
                    {achievements.length > 0 && <span className={`shrink-0 font-mono text-sm font-bold ${theme.accentTextClass}`}>{new Intl.NumberFormat(i18n.resolvedLanguage, { style: "percent", maximumFractionDigits: 0 }).format(unlocked / achievements.length)}</span>}
                  </div>
                  {achievements.length > 0 && (
                    <div role="progressbar" aria-label={achievementLabel} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percentage}
                      className="h-1.5 overflow-hidden rounded-full bg-white/10">
                      <div className="h-full rounded-full transition-[width] motion-reduce:transition-none" style={{ width: `${percentage}%`, backgroundColor: theme.accentHex }} />
                    </div>
                  )}
                </div>
                {achievements.length === 0 && <p className="p-3.5 text-sm text-zinc-400">{t("gameDetail.storeActivity.empty")}</p>}
                <ul className="max-h-80 divide-y divide-white/[0.06] overflow-y-auto overscroll-contain">
                  {achievements.map((item) => (
                    <li key={item.id} className="flex items-start gap-3 px-3.5 py-3 transition-colors hover:bg-white/[0.025]">
                      <div className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-sm border ${item.unlocked ? theme.badgeClass : "border-white/10 bg-white/[0.03] text-zinc-500"}`}>
                        {item.unlocked ? <Check aria-hidden="true" className="h-4 w-4" /> : <LockKeyhole aria-hidden="true" className="h-4 w-4" />}
                      </div>
                      <div className="min-w-0 flex-1">
                        <p className={`break-words text-sm font-semibold ${item.unlocked ? "text-zinc-100" : "text-zinc-400"}`}>{item.name || item.id}</p>
                        {item.description && <p className="mt-0.5 break-words text-xs leading-relaxed text-zinc-400">{item.description}</p>}
                        <p className={`mt-1.5 text-[11px] ${item.unlocked ? theme.accentTextClass : "text-zinc-500"}`}>
                          {t(item.unlocked ? "gameDetail.storeActivity.unlocked" : "gameDetail.storeActivity.locked")}
                          {item.unlockedAt != null && ` · ${date(item.unlockedAt)}`}
                        </p>
                      </div>
                    </li>
                  ))}
                </ul>
              </div>
            ) : !activity.achievementsError ? <p className="rounded-sm border border-white/[0.08] bg-black/20 p-3.5 text-sm text-zinc-400">{t("gameDetail.storeActivity.achievementsUnavailable")}</p> : null}
          </div>
        )}
      </div>
    </section>
  );
}
