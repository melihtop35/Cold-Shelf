import { ExternalLink, KeyRound, RefreshCw, ShieldAlert, Unlink } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  linkEpicAccount,
  linkGogAccount,
  linkSteamAccount,
  syncAllAccounts,
  syncAmazonLibrary,
  unlinkAccount,
  type AppSettings,
  type LinkedAccountInfo,
  type OAuthConfigUrls,
  type StoreKind,
} from "../../types/ipc";

interface AccountsSettingsProps {
  settings: AppSettings;
  oauthUrls: OAuthConfigUrls | null;
  accountBusy: boolean;
  accountError: string | null;
  runAccountAction: (fn: () => Promise<void>) => Promise<void>;
  onSettingsSaved: (updated: AppSettings) => void;
  extraSlot?: React.ReactNode;
}

export function AccountsSettings({
  settings,
  oauthUrls,
  accountBusy,
  accountError,
  runAccountAction,
  onSettingsSaved,
  extraSlot,
}: AccountsSettingsProps) {
  const { t } = useTranslation();
  const [steamId64, setSteamId64] = useState("");
  const [steamApiKey, setSteamApiKey] = useState("");
  const [gogCode, setGogCode] = useState("");
  const [epicCode, setEpicCode] = useState("");

  function findAccount(store: StoreKind): LinkedAccountInfo | undefined {
    return settings.linkedAccounts.find((a) => a.store === store);
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-amber-500/30 bg-amber-500/10 p-4">
        <div className="flex items-center gap-2 text-xs text-amber-200">
          <KeyRound className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
          <span>{t("views.settings.accounts.securityNote")}</span>
        </div>
        <button
          type="button"
          disabled={accountBusy}
          onClick={() =>
            void runAccountAction(async () => {
              const updated = await syncAllAccounts();
              onSettingsSaved({ ...settings, linkedAccounts: updated });
            })
          }
          className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-2 text-xs font-bold text-zinc-950 disabled:opacity-50"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${accountBusy ? "animate-spin" : ""}`}
            aria-hidden="true"
          />
          {t("views.settings.accounts.syncAll")}
        </button>
      </div>

      {accountError && (
        <div className="flex items-center gap-2 rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          <ShieldAlert className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>
            {t("common.errorPrefix")}: {accountError}
          </span>
        </div>
      )}

      <div className="grid gap-4 lg:grid-cols-2">
        {/* Steam Account */}
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold text-white">{t("stores.steam")}</h3>
            <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
              {findAccount("steam")?.linked
                ? t("views.settings.accounts.linkedBadge", {
                    count: findAccount("steam")!.ownedCount,
                  })
                : t("views.settings.accounts.notLinkedBadge")}
            </span>
          </div>
          <div className="grid gap-2 sm:grid-cols-2">
            <input
              value={steamId64}
              onChange={(e) => setSteamId64(e.target.value)}
              placeholder={t("views.settings.accounts.steamIdLabel")}
              className="rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
            />
            <input
              type="password"
              value={steamApiKey}
              onChange={(e) => setSteamApiKey(e.target.value)}
              placeholder={t("views.settings.accounts.steamKeyLabel")}
              className="rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
            />
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={accountBusy}
              onClick={() =>
                void runAccountAction(async () => {
                  const info = await linkSteamAccount(steamId64, steamApiKey);
                  onSettingsSaved({
                    ...settings,
                    linkedAccounts: [
                      ...settings.linkedAccounts.filter((a) => a.store !== "steam"),
                      info,
                    ],
                  });
                  setSteamApiKey("");
                })
              }
              className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950"
            >
              {t("views.settings.accounts.linkSteamButton")}
            </button>
            {findAccount("steam")?.linked && (
              <button
                type="button"
                onClick={() =>
                  void runAccountAction(async () => {
                    await unlinkAccount("steam");
                    onSettingsSaved({
                      ...settings,
                      linkedAccounts: settings.linkedAccounts.filter((a) => a.store !== "steam"),
                    });
                  })
                }
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300"
              >
                <Unlink className="h-3 w-3" aria-hidden="true" />
                {t("views.settings.accounts.unlinkButton")}
              </button>
            )}
          </div>
        </section>

        {/* GOG Account */}
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold text-white">{t("stores.gog")}</h3>
            <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
              {findAccount("gog")?.linked
                ? t("views.settings.accounts.linkedBadge", {
                    count: findAccount("gog")!.ownedCount,
                  })
                : t("views.settings.accounts.notLinkedBadge")}
            </span>
          </div>
          {oauthUrls && (
            <a
              href={oauthUrls.gogAuthUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 text-xs text-amber-400 hover:underline"
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
              {t("views.settings.accounts.openAuthPage")}
            </a>
          )}
          <input
            value={gogCode}
            onChange={(e) => setGogCode(e.target.value)}
            placeholder={t("views.settings.accounts.authCodeLabel")}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
          />
          <div className="flex gap-2">
            <button
              type="button"
              disabled={accountBusy}
              onClick={() =>
                void runAccountAction(async () => {
                  const info = await linkGogAccount(gogCode);
                  onSettingsSaved({
                    ...settings,
                    linkedAccounts: [
                      ...settings.linkedAccounts.filter((a) => a.store !== "gog"),
                      info,
                    ],
                  });
                  setGogCode("");
                })
              }
              className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950"
            >
              {t("views.settings.accounts.linkGogButton")}
            </button>
            {findAccount("gog")?.linked && (
              <button
                type="button"
                onClick={() =>
                  void runAccountAction(async () => {
                    await unlinkAccount("gog");
                    onSettingsSaved({
                      ...settings,
                      linkedAccounts: settings.linkedAccounts.filter((a) => a.store !== "gog"),
                    });
                  })
                }
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300"
              >
                <Unlink className="h-3 w-3" aria-hidden="true" />
                {t("views.settings.accounts.unlinkButton")}
              </button>
            )}
          </div>
        </section>

        {/* Epic Account */}
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold text-white">{t("stores.epic")}</h3>
            <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
              {findAccount("epic")?.linked
                ? t("views.settings.accounts.linkedBadge", {
                    count: findAccount("epic")!.ownedCount,
                  })
                : t("views.settings.accounts.notLinkedBadge")}
            </span>
          </div>
          {oauthUrls && (
            <a
              href={oauthUrls.epicAuthUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 text-xs text-amber-400 hover:underline"
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
              {t("views.settings.accounts.openAuthPage")}
            </a>
          )}
          <input
            value={epicCode}
            onChange={(e) => setEpicCode(e.target.value)}
            placeholder={t("views.settings.accounts.authCodeLabel")}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
          />
          <div className="flex gap-2">
            <button
              type="button"
              disabled={accountBusy}
              onClick={() =>
                void runAccountAction(async () => {
                  const info = await linkEpicAccount(epicCode);
                  onSettingsSaved({
                    ...settings,
                    linkedAccounts: [
                      ...settings.linkedAccounts.filter((a) => a.store !== "epic"),
                      info,
                    ],
                  });
                  setEpicCode("");
                })
              }
              className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950"
            >
              {t("views.settings.accounts.linkEpicButton")}
            </button>
            {findAccount("epic")?.linked && (
              <button
                type="button"
                onClick={() =>
                  void runAccountAction(async () => {
                    await unlinkAccount("epic");
                    onSettingsSaved({
                      ...settings,
                      linkedAccounts: settings.linkedAccounts.filter((a) => a.store !== "epic"),
                    });
                  })
                }
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300"
              >
                <Unlink className="h-3 w-3" aria-hidden="true" />
                {t("views.settings.accounts.unlinkButton")}
              </button>
            )}
          </div>
        </section>

        {/* Amazon Games Local SQLite Sync */}
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold text-white">{t("stores.amazon")}</h3>
            <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
              {findAccount("amazon")?.linked
                ? t("views.settings.accounts.linkedBadge", {
                    count: findAccount("amazon")!.ownedCount,
                  })
                : t("views.settings.accounts.notLinkedBadge")}
            </span>
          </div>
          <p className="text-xs text-zinc-400">{t("views.settings.accounts.amazonHint")}</p>
          <button
            type="button"
            disabled={accountBusy}
            onClick={() =>
              void runAccountAction(async () => {
                const info = await syncAmazonLibrary();
                onSettingsSaved({
                  ...settings,
                  linkedAccounts: [
                    ...settings.linkedAccounts.filter((a) => a.store !== "amazon"),
                    info,
                  ],
                });
              })
            }
            className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950"
          >
            {t("views.settings.accounts.syncAmazonButton")}
          </button>
        </section>

        {extraSlot}
      </div>
    </div>
  );
}
