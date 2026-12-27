import { Save, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  saveSettings,
  saveSteamGridDbKey,
  type AppSettings,
  type ClearMetadataCacheResult,
  type MetadataFieldSources,
  type MetadataSourceId,
} from "../../types/ipc";

const DEFAULT_FIELD_SOURCES: MetadataFieldSources = {
  description: "auto",
  developerPublisher: "auto",
  releaseYear: "auto",
  genres: "auto",
  artwork: "auto",
  preserveExistingFieldsOnRefresh: true,
};

const SOURCE_OPTIONS: MetadataSourceId[] = [
  "auto",
  "native_store",
  "steam",
  "gog",
  "epic",
  "pcgamingwiki",
  "lutris",
  "wikipedia",
  "microsoft_store",
  "disabled",
];

type SourceFieldKey = "description" | "developerPublisher" | "releaseYear" | "genres" | "artwork";

const FIELD_KEYS: SourceFieldKey[] = [
  "description",
  "developerPublisher",
  "releaseYear",
  "genres",
  "artwork",
];

interface MetadataSettingsProps {
  steamGridConfigured: boolean;
  onSteamGridConfiguredChange: (configured: boolean) => void;
  accountBusy: boolean;
  runAccountAction: (fn: () => Promise<void>) => Promise<void>;
  onClearMetadataCache?: (includeLocked?: boolean) => Promise<ClearMetadataCacheResult | void>;
  clearingCache?: boolean;
  onClearCacheClick?: () => void;
  settings?: AppSettings;
  onSettingsSaved?: (settings: AppSettings) => void;
}

export function MetadataSettings({
  steamGridConfigured,
  onSteamGridConfiguredChange,
  accountBusy,
  runAccountAction,
  onClearMetadataCache,
  clearingCache = false,
  onClearCacheClick,
  settings,
  onSettingsSaved,
}: MetadataSettingsProps) {
  const { t } = useTranslation();
  const [steamGridKey, setSteamGridKey] = useState("");
  const [fieldSources, setFieldSources] = useState<MetadataFieldSources>(
    () => settings?.metadataFieldSources ?? DEFAULT_FIELD_SOURCES,
  );
  const [savingPolicy, setSavingPolicy] = useState(false);
  const [policySaved, setPolicySaved] = useState(false);
  const [policyError, setPolicyError] = useState<string | null>(null);

  useEffect(() => {
    setFieldSources(settings?.metadataFieldSources ?? DEFAULT_FIELD_SOURCES);
  }, [settings?.metadataFieldSources]);

  async function handleSaveFieldSources() {
    if (!settings || !onSettingsSaved) return;
    setSavingPolicy(true);
    setPolicySaved(false);
    setPolicyError(null);
    try {
      const updated = await saveSettings({
        ...settings,
        metadataFieldSources: fieldSources,
      });
      onSettingsSaved(updated);
      setPolicySaved(true);
    } catch (err) {
      setPolicyError(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingPolicy(false);
    }
  }

  return (
    <section className="@container space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold text-white">
          {t("views.settings.accounts.steamGridTitle")}
        </h3>
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
            {steamGridConfigured
              ? t("views.settings.accounts.steamGridSaved")
              : t("views.settings.accounts.steamGridMissing")}
          </span>
          {onClearMetadataCache && onClearCacheClick && (
            <button
              type="button"
              disabled={accountBusy || clearingCache}
              onClick={onClearCacheClick}
              className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-semibold text-amber-300 hover:bg-amber-500/20 disabled:opacity-50"
            >
              <Trash2 className="h-3 w-3" aria-hidden="true" />
              {clearingCache
                ? t("views.settings.accounts.clearingCacheLabel")
                : t("views.settings.accounts.clearCacheButton")}
            </button>
          )}
        </div>
      </div>
      <p className="text-xs text-zinc-400">
        {t("views.settings.accounts.steamGridHint")}
      </p>
      <div className="flex flex-col gap-2 @lg:flex-row">
        <input
          type="password"
          value={steamGridKey}
          onChange={(e) => setSteamGridKey(e.target.value)}
          placeholder={t("views.settings.accounts.steamGridKeyLabel")}
          className="min-w-0 w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white @lg:flex-1"
        />
        <button
          type="button"
          disabled={accountBusy}
          onClick={() =>
            void runAccountAction(async () => {
              const saved = await saveSteamGridDbKey(steamGridKey);
              onSteamGridConfiguredChange(saved);
              setSteamGridKey("");
            })
          }
          className="rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold text-zinc-950"
        >
          {t("views.settings.accounts.saveSteamGridButton")}
        </button>
      </div>

      {settings && onSettingsSaved && (
        <div className="space-y-3 border-t border-white/10 pt-4">
          <div>
            <h4 className="text-sm font-semibold text-white">
              {t("metadataSources.title")}
            </h4>
            <p className="mt-1 text-xs leading-relaxed text-zinc-400">
              {t("metadataSources.hint")}
            </p>
          </div>
          <div className="grid gap-3 @lg:grid-cols-2 @3xl:grid-cols-3">
            {FIELD_KEYS.map((fieldKey) => (
              <label key={fieldKey} className="block text-xs text-zinc-300">
                <span>{t(`metadataSources.fields.${fieldKey}`)}</span>
                <select
                  value={fieldSources[fieldKey]}
                  onChange={(e) => {
                    const value = e.target.value as MetadataSourceId;
                    setPolicySaved(false);
                    setFieldSources((prev) => ({ ...prev, [fieldKey]: value }));
                  }}
                  className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
                >
                  {SOURCE_OPTIONS.map((opt) => (
                    <option key={opt} value={opt}>
                      {t(`metadataSources.sources.${opt}`)}
                    </option>
                  ))}
                </select>
              </label>
            ))}
          </div>
          <label className="flex items-start gap-2 text-xs text-zinc-300">
            <input
              type="checkbox"
              checked={fieldSources.preserveExistingFieldsOnRefresh}
              onChange={(e) => {
                setPolicySaved(false);
                setFieldSources((prev) => ({
                  ...prev,
                  preserveExistingFieldsOnRefresh: e.target.checked,
                }));
              }}
              className="mt-0.5"
            />
            <span>{t("metadataSources.preserveExistingLabel")}</span>
          </label>
          <p className="text-[11px] text-zinc-400">
            {t("metadataSources.personalProtectionNote")}
          </p>
          {policyError && (
            <p role="alert" className="text-xs text-rose-300">
              {t("common.errorPrefix")}: {policyError}
            </p>
          )}
          {policySaved && (
            <p role="status" className="text-xs text-emerald-300">
              {t("metadataSources.savedNotice")}
            </p>
          )}
          <div>
            <button
              type="button"
              disabled={savingPolicy}
              onClick={() => void handleSaveFieldSources()}
              className="inline-flex items-center gap-1.5 rounded-sm bg-emerald-500 px-3 py-1.5 text-xs font-bold text-zinc-950 hover:bg-emerald-400 disabled:opacity-50"
            >
              <Save className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{t("metadataSources.saveButton")}</span>
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
