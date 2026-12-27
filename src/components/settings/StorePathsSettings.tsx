import { Check, FolderCog, FolderOpen, HardDrive, RotateCcw, Save } from "lucide-react";
import { useTranslation } from "react-i18next";
import { pickArchiveOutputDir, type StoreKind } from "../../types/ipc";
import { StoreIcon } from "../StoreIcon";
import { SettingsSectionCard } from "./SettingsPrimitives";

interface StorePathsSettingsProps {
  steamText: string;
  setSteamText: (val: string) => void;
  gogText: string;
  setGogText: (val: string) => void;
  epicText: string;
  setEpicText: (val: string) => void;
  amazonText: string;
  setAmazonText: (val: string) => void;
  eaText: string;
  setEaText: (val: string) => void;
  ubisoftText: string;
  setUbisoftText: (val: string) => void;
  tempDir: string;
  setTempDir: (val: string) => void;
  printOutputDir: string;
  setPrintOutputDir: (val: string) => void;
  saveBackupsDir?: string;
  setSaveBackupsDir?: (val: string) => void;
  defaultSaveBackupsDirPath?: string;
  isDirty?: boolean;
  savedToast: boolean;
  onDiscard?: () => void;
  onSubmit: (e: React.FormEvent) => void;
}

export function StorePathsSettings({
  steamText,
  setSteamText,
  gogText,
  setGogText,
  epicText,
  setEpicText,
  amazonText,
  setAmazonText,
  eaText,
  setEaText,
  ubisoftText,
  setUbisoftText,
  tempDir,
  setTempDir,
  printOutputDir,
  setPrintOutputDir,
  saveBackupsDir = "",
  setSaveBackupsDir,
  defaultSaveBackupsDirPath = "",
  isDirty = false,
  savedToast,
  onDiscard,
  onSubmit,
}: StorePathsSettingsProps) {
  const { t } = useTranslation();

  const storeFields: Array<{
    store: StoreKind;
    labelKey: string;
    value: string;
    onChange: (val: string) => void;
  }> = [
    { store: "steam", labelKey: "views.settings.steamPathsLabel", value: steamText, onChange: setSteamText },
    { store: "gog", labelKey: "views.settings.gogPathsLabel", value: gogText, onChange: setGogText },
    { store: "epic", labelKey: "views.settings.epicPathsLabel", value: epicText, onChange: setEpicText },
    { store: "amazon", labelKey: "views.settings.amazonPathsLabel", value: amazonText, onChange: setAmazonText },
    { store: "ea", labelKey: "views.settings.eaPathsLabel", value: eaText, onChange: setEaText },
    { store: "ubisoft", labelKey: "views.settings.ubisoftPathsLabel", value: ubisoftText, onChange: setUbisoftText },
  ];

  function handleBrowse(current: string, onPicked: (path: string) => void) {
    void pickArchiveOutputDir(current.trim() || null).then((picked) => {
      if (picked) onPicked(picked);
    });
  }

  return (
    <form onSubmit={onSubmit} className="space-y-5">
      <SettingsSectionCard
        icon={FolderCog}
        title={t("views.settings.appDirsSection")}
        description={t("views.settings.appDirsHint")}
      >
        <div className="space-y-3.5">
          <div className="space-y-1 text-xs text-zinc-300">
            <label className="block space-y-1">
              <span className="font-medium text-zinc-200">{t("views.settings.tempDirLabel")}</span>
              <div className="flex flex-col gap-2 @md:flex-row">
                <input
                  value={tempDir}
                  onChange={(e) => setTempDir(e.target.value)}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => handleBrowse(tempDir, setTempDir)}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  {t("views.settings.browseFolder")}
                </button>
              </div>
            </label>
          </div>

          <div className="space-y-1 text-xs text-zinc-300">
            <label className="block space-y-1">
              <span className="font-medium text-zinc-200">{t("views.settings.printOutputDirLabel")}</span>
              <div className="flex flex-col gap-2 @md:flex-row">
                <input
                  value={printOutputDir}
                  onChange={(e) => setPrintOutputDir(e.target.value)}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => handleBrowse(printOutputDir, setPrintOutputDir)}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  {t("views.settings.browseFolder")}
                </button>
              </div>
            </label>
            <span className="block text-[11px] text-zinc-500">
              {t("views.settings.printOutputDirHint")}
            </span>
          </div>

          {setSaveBackupsDir && (
            <div className="space-y-1 text-xs text-zinc-300">
              <label className="block space-y-1">
                <span className="font-medium text-zinc-200">{t("saveBackups.settingsDirLabel")}</span>
                <div className="flex flex-col gap-2 @md:flex-row">
                  <input
                    value={saveBackupsDir}
                    onChange={(e) => setSaveBackupsDir(e.target.value)}
                    placeholder={defaultSaveBackupsDirPath}
                    className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white placeholder:text-zinc-500"
                  />
                  <button
                    type="button"
                    onClick={() =>
                      handleBrowse(
                        saveBackupsDir.trim() || defaultSaveBackupsDirPath,
                        setSaveBackupsDir,
                      )
                    }
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    {t("saveBackups.browseDir")}
                  </button>
                </div>
              </label>
              <span className="block text-[11px] text-zinc-500">
                {t("saveBackups.settingsDirHint", { path: defaultSaveBackupsDirPath || "coldshelf/save_backups" })}
              </span>
            </div>
          )}
        </div>
      </SettingsSectionCard>

      <SettingsSectionCard
        icon={HardDrive}
        title={t("views.settings.storeRootsSection")}
        description={t("views.settings.storeRootsHint")}
      >
        <div className="grid gap-4 @2xl:grid-cols-2">
          {storeFields.map(({ store, labelKey, value, onChange }) => (
            <label key={store} className="block space-y-1.5 text-xs text-zinc-300">
              <span className="flex items-center gap-2 font-medium text-zinc-200">
                <StoreIcon store={store} size={14} className="shrink-0 text-amber-400" />
                <span>{t(labelKey)}</span>
              </span>
              <textarea
                rows={2}
                value={value}
                onChange={(e) => onChange(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
              />
            </label>
          ))}
        </div>
      </SettingsSectionCard>

      <div
        className={`flex flex-wrap items-center justify-between gap-3 rounded-md border px-4 py-3 ${
          isDirty
            ? "border-amber-500/40 bg-amber-500/10"
            : "border-white/[0.08] bg-[color:var(--surface-panel)]"
        }`}
      >
        <div className="min-w-0 text-xs">
          {savedToast ? (
            <span role="status" className="inline-flex items-center gap-1.5 font-medium text-emerald-300">
              <Check className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.settings.savedToast")}
            </span>
          ) : isDirty ? (
            <span className="font-medium text-amber-200">
              {t("views.settings.unsavedPathsHint")}
            </span>
          ) : (
            <span className="text-zinc-500">{t("views.settings.storeRootsHint")}</span>
          )}
        </div>

        <div className="flex items-center gap-2">
          {isDirty && onDiscard && (
            <button
              type="button"
              onClick={onDiscard}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-white/30 hover:text-white"
            >
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.settings.discardChanges")}
            </button>
          )}
          <button
            type="submit"
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
          >
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.saveButton")}
          </button>
        </div>
      </div>
    </form>
  );
}
