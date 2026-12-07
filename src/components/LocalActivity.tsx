import { useTranslation } from "react-i18next";
import { useLocalActivity } from "../hooks/useLocalActivity";

export function LocalActivity({ gameKey }: { gameKey: string }) {
  const { t, i18n } = useTranslation();
  const { snapshot, error } = useLocalActivity();
  const activity = snapshot?.games[gameKey];
  const minutes = activity ? Math.floor(activity.elapsedMillis / 60000) : 0;
  return (
    <section className="space-y-2 rounded-md border border-white/10 bg-[#0c0f15] p-4">
      <h3 className="text-sm font-bold text-white">{t("localActivity.title")}</h3>
      <p className="text-xs text-zinc-400">{t("localActivity.hint")}</p>
      {error && <p role="alert" className="text-xs text-amber-300">{t("localActivity.error")}: {error}</p>}
      {!snapshot && !error && <p className="text-xs text-zinc-400">{t("common.loading")}</p>}
      {snapshot && !activity && <p className="text-xs text-zinc-400">{t("localActivity.unknown")}</p>}
      {activity && <dl className="grid gap-2 text-sm sm:grid-cols-2">
          <div><dt className="text-zinc-400">{t("localActivity.playtime")}</dt>
            <dd>{t("gameDetail.storeActivity.duration", { hours: Math.floor(minutes / 60), minutes: minutes % 60 })}</dd></div>
          <div><dt className="text-zinc-400">{t("localActivity.lastPlayed")}</dt>
            <dd>{new Date(activity.lastPlayed * 1000).toLocaleString(i18n.resolvedLanguage)}</dd></div>
        </dl>}
    </section>
  );
}
