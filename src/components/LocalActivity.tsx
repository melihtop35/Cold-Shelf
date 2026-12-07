import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocalActivity } from "../hooks/useLocalActivity";
import { clearActivityExecutable, getActivityExecutable, pickActivityExecutable } from "../types/ipc";

export function LocalActivity({ gameKey, installed }: { gameKey: string; installed: boolean }) {
  const { t, i18n } = useTranslation();
  const { snapshot, error } = useLocalActivity();
  const [selected, setSelected] = useState<string | null>(null);
  const [selectionLoaded, setSelectionLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selectionError, setSelectionError] = useState<string | null>(null);
  useEffect(() => {
    if (!installed) return;
    let active = true;
    void getActivityExecutable(gameKey).then(([path, error]) => {
      if (active) { setSelected(path); setSelectionError(error); setSelectionLoaded(true); }
    }).catch((reason: unknown) => {
      if (active) setSelectionError(String(reason));
    });
    return () => { active = false; };
  }, [gameKey, installed]);

  async function choose() {
    setBusy(true);
    try {
      const path = await pickActivityExecutable(gameKey);
      if (path !== null) { setSelected(path); setSelectionError(null); }
    } catch (reason) { setSelectionError(String(reason)); }
    finally { setBusy(false); }
  }

  async function clear() {
    setBusy(true);
    setSelectionError(null);
    try { await clearActivityExecutable(gameKey); setSelected(null); }
    catch (reason) { setSelectionError(String(reason)); }
    finally { setBusy(false); }
  }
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
      {installed && <div className="space-y-2 border-t border-white/10 pt-3">
        <p className="text-xs text-zinc-400">{t("activitySetup.hint")}</p>
        {selected && <p className="break-all text-xs text-zinc-300">{t("activitySetup.selected")}: {selected}</p>}
        {selectionError && <p role="alert" className="break-words text-xs text-amber-300">{t("common.errorPrefix")}: {selectionError}</p>}
        <div className="flex flex-wrap gap-2">
          <button type="button" disabled={busy || !selectionLoaded} onClick={() => void choose()}
            className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
            {t("activitySetup.choose")}
          </button>
          {selected && <button type="button" disabled={busy} onClick={() => void clear()}
            className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
            {t("activitySetup.reset")}
          </button>}
        </div>
      </div>}
    </section>
  );
}
