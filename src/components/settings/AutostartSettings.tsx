import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAutostart, setAutostart } from "../../types/ipc";

export function AutostartSettings() {
  const { t } = useTranslation();
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void getAutostart()
      .then((value) => { if (active) setEnabled(value); })
      .catch((reason: unknown) => { if (active) setError(String(reason)); });
    return () => { active = false; };
  }, []);

  async function change(value: boolean) {
    setBusy(true);
    setError(null);
    try { setEnabled(await setAutostart(value)); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  return (
    <section className="space-y-2 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <label className="flex items-start justify-between gap-4">
        <span>
          <span className="block text-sm font-medium text-white">{t("autostart.setting")}</span>
          <span className="block text-xs text-zinc-400">{t("autostart.hint")}</span>
        </span>
        <input type="checkbox" role="switch" aria-label={t("autostart.setting")}
          checked={enabled === true} disabled={enabled === null || busy}
          onChange={(event) => void change(event.target.checked)}
          className="mt-1 h-4 w-4 accent-amber-500 disabled:opacity-50" />
      </label>
      {error && <p role="alert" className="break-words text-xs text-amber-300">{t("common.errorPrefix")}: {error}</p>}
    </section>
  );
}
