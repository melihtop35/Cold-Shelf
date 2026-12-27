import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  inspectArchiveFolder,
  pickArchiveOutputDir,
  saveSettings,
  type AppSettings,
} from "../../types/ipc";

interface ArchiveFoldersSettingsProps {
  settings: AppSettings;
  onSettingsSaved: (settings: AppSettings) => void;
}

export function ArchiveFoldersSettings({ settings, onSettingsSaved }: ArchiveFoldersSettingsProps) {
  const { t } = useTranslation();
  const folders = settings.archiveFolders ?? [];
  const [unavailable, setUnavailable] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void Promise.all(folders.map(async (path) => {
      try {
        await inspectArchiveFolder(path);
        return null;
      } catch {
        return path;
      }
    })).then((results) => {
      if (active) setUnavailable(results.filter((path): path is string => path !== null));
    });
    return () => { active = false; };
  }, [settings.archiveFolders]);

  async function addFolder() {
    setError(null);
    setBusy(true);
    try {
      const selected = await pickArchiveOutputDir();
      if (!selected) return;
      const folder = await inspectArchiveFolder(selected);
      const path = folder.mountPath;
      if (folders.includes(path)) {
        throw new Error(t("views.settings.archiveFoldersDuplicate"));
      }
      onSettingsSaved(await saveSettings({ ...settings, archiveFolders: [...folders, path] }));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function removeFolder(path: string) {
    setError(null);
    setBusy(true);
    try {
      onSettingsSaved(await saveSettings({
        ...settings,
        archiveFolders: folders.filter((item) => item !== path),
      }));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <h3 className="text-sm font-semibold text-white">{t("views.settings.archiveFoldersTitle")}</h3>
      <p className="text-xs text-zinc-400">{t("views.settings.archiveFoldersHint")}</p>
      <p className="rounded-sm border border-white/[0.08] bg-[color:var(--surface-base)] p-2.5 text-[11px] leading-relaxed text-zinc-300">
        {t("views.settings.archiveFoldersBoundaryNote")}
      </p>
      {folders.map((path) => (
        <div key={path} className="flex items-center justify-between gap-3 text-sm text-zinc-200">
          <span className="break-all">{path}{unavailable.includes(path) && ` — ${t("views.settings.archiveFolderUnavailable")}`}</span>
          <button type="button" disabled={busy} onClick={() => void removeFolder(path)}
            className="rounded border border-white/15 px-3 py-1 text-xs">
            {t("views.settings.archiveFolderRemove")}
          </button>
        </div>
      ))}
      <button type="button" disabled={busy} onClick={() => void addFolder()}
        className="rounded border border-amber-500/50 px-3 py-2 text-sm text-amber-200">
        {t("views.settings.archiveFolderAdd")}
      </button>
      {error && <p role="alert" className="text-sm text-rose-300">{error}</p>}
    </section>
  );
}
