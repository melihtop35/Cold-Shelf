import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveSteamGridDbKey, type ClearMetadataCacheResult } from "../../types/ipc";

interface MetadataSettingsProps {
  steamGridConfigured: boolean;
  onSteamGridConfiguredChange: (configured: boolean) => void;
  accountBusy: boolean;
  runAccountAction: (fn: () => Promise<void>) => Promise<void>;
  onClearMetadataCache?: (includeLocked?: boolean) => Promise<ClearMetadataCacheResult | void>;
  clearingCache?: boolean;
  onClearCacheClick?: () => void;
}

export function MetadataSettings({
  steamGridConfigured,
  onSteamGridConfiguredChange,
  accountBusy,
  runAccountAction,
  onClearMetadataCache,
  clearingCache = false,
  onClearCacheClick,
}: MetadataSettingsProps) {
  const { t } = useTranslation();
  const [steamGridKey, setSteamGridKey] = useState("");

  return (
    <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4 lg:col-span-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold text-white">
          {t("views.settings.accounts.steamGridTitle")}
        </h3>
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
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
      <div className="flex flex-wrap gap-2">
        <input
          type="password"
          value={steamGridKey}
          onChange={(e) => setSteamGridKey(e.target.value)}
          placeholder={t("views.settings.accounts.steamGridKeyLabel")}
          className="min-w-64 flex-1 rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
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
    </section>
  );
}
