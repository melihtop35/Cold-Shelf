import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAutostart, setAutostart } from "../../types/ipc";
import { SettingsToggleRow } from "./SettingsPrimitives";

interface AutostartSettingsProps {
  embedded?: boolean;
}

export function AutostartSettings({ embedded = false }: AutostartSettingsProps) {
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

  const toggle = (
    <SettingsToggleRow
      label={t("autostart.setting")}
      hint={t("autostart.hint")}
      checked={enabled === true}
      disabled={enabled === null || busy}
      error={error ? `${t("common.errorPrefix")}: ${error}` : null}
      onChange={(next) => void change(next)}
    />
  );

  if (embedded) {
    return toggle;
  }

  return (
    <section className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      {toggle}
    </section>
  );
}
