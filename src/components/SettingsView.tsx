import { Check, ExternalLink, KeyRound, RefreshCw, Save, ShieldAlert, Unlink } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { setAppLanguage, type SupportedLanguage } from "../i18n";
import {
  getOAuthUrls,
  hasSteamGridDbKey,
  linkEpicAccount,
  linkGogAccount,
  linkSteamAccount,
  saveSettings,
  saveSteamGridDbKey,
  syncAllAccounts,
  syncAmazonLibrary,
  unlinkAccount,
  type AppSettings,
  type LinkedAccountInfo,
  type OAuthConfigUrls,
  type StoreKind,
} from "../types/ipc";

interface SettingsViewProps {
  settings: AppSettings;
  onSettingsSaved: (updated: AppSettings) => void;
  onLibraryChanged: () => void;
  onRefreshMetadata?: () => void;
}

export function SettingsView({
  settings,
  onSettingsSaved,
  onLibraryChanged,
  onRefreshMetadata,
}: SettingsViewProps) {
  const { t, i18n } = useTranslation();
  const currentLang: SupportedLanguage = i18n.language === "tr" ? "tr" : "en";
  const [tab, setTab] = useState<"general" | "accounts">("general");

  const [steamText, setSteamText] = useState(settings.steamPaths.join("\n"));
  const [gogText, setGogText] = useState(settings.gogPaths.join("\n"));
  const [epicText, setEpicText] = useState(settings.epicPaths.join("\n"));
  const [amazonText, setAmazonText] = useState(settings.amazonPaths.join("\n"));
  const [tempDir, setTempDir] = useState(settings.tempDir);
  const [compressionLevel, setCompressionLevel] = useState(settings.defaultCompressionLevel);
  const [ambientLighting, setAmbientLighting] = useState(settings.dynamicAmbientLighting ?? true);
  const [soundEffects, setSoundEffects] = useState(settings.uiSoundEffects ?? true);
  const [savedToast, setSavedToast] = useState(false);

  const [oauthUrls, setOauthUrls] = useState<OAuthConfigUrls | null>(null);
  const [steamId64, setSteamId64] = useState("");
  const [steamApiKey, setSteamApiKey] = useState("");
  const [gogCode, setGogCode] = useState("");
  const [epicCode, setEpicCode] = useState("");
  const [steamGridKey, setSteamGridKey] = useState("");
  const [steamGridConfigured, setSteamGridConfigured] = useState(false);
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountError, setAccountError] = useState<string | null>(null);

  useEffect(() => {
    setSteamText(settings.steamPaths.join("\n"));
    setGogText(settings.gogPaths.join("\n"));
    setEpicText(settings.epicPaths.join("\n"));
    setAmazonText(settings.amazonPaths.join("\n"));
    setTempDir(settings.tempDir);
    setCompressionLevel(settings.defaultCompressionLevel);
    setAmbientLighting(settings.dynamicAmbientLighting ?? true);
    setSoundEffects(settings.uiSoundEffects ?? true);
  }, [settings]);

  useEffect(() => {
    void getOAuthUrls().then(setOauthUrls);
    void hasSteamGridDbKey().then(setSteamGridConfigured);
  }, []);

  const splitLines = (raw: string) =>
    raw
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    const updated = await saveSettings({
      ...settings,
      language: currentLang,
      steamPaths: splitLines(steamText),
      gogPaths: splitLines(gogText),
      epicPaths: splitLines(epicText),
      amazonPaths: splitLines(amazonText),
      tempDir: tempDir.trim() || settings.tempDir,
      defaultCompressionLevel: compressionLevel,
      dynamicAmbientLighting: ambientLighting,
      uiSoundEffects: soundEffects,
    });
    onSettingsSaved(updated);
    setSavedToast(true);
    setTimeout(() => setSavedToast(false), 2500);
  }

  function findAccount(store: StoreKind): LinkedAccountInfo | undefined {
    return settings.linkedAccounts.find((a) => a.store === store);
  }

  async function runAccountAction(fn: () => Promise<void>) {
    setAccountBusy(true);
    setAccountError(null);
    try {
      await fn();
      onLibraryChanged();
    } catch (err) {
      setAccountError(err instanceof Error ? err.message : String(err));
    } finally {
      setAccountBusy(false);
    }
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => setTab("general")}
            className={`rounded-sm px-4 py-2 text-xs font-bold uppercase tracking-wider ${
              tab === "general"
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#111318] text-zinc-300 hover:text-white"
            }`}
          >
            {t("views.settings.tabGeneral")}
          </button>
          <button
            type="button"
            onClick={() => setTab("accounts")}
            className={`rounded-sm px-4 py-2 text-xs font-bold uppercase tracking-wider ${
              tab === "accounts"
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#111318] text-zinc-300 hover:text-white"
            }`}
          >
            {t("views.settings.tabAccounts")}
          </button>
        </div>

        {onRefreshMetadata && (
          <button
            type="button"
            onClick={onRefreshMetadata}
            className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.accounts.refreshMetadataButton")}
          </button>
        )}
      </div>

      {tab === "general" ? (
        <div className="grid gap-6 lg:grid-cols-2">
          <section className="rounded-md border border-white/[0.08] bg-[#111318] p-5">
            <h2 className="text-base font-semibold text-white">
              {t("views.settings.languageSection")}
            </h2>
            <p className="mt-1 text-sm text-zinc-400">{t("views.settings.languageHint")}</p>
            <div className="mt-4 flex gap-3">
              <button
                type="button"
                onClick={() => setAppLanguage("en")}
                className={`rounded-sm border px-4 py-2 text-sm font-medium transition-colors ${
                  currentLang === "en"
                    ? "border-amber-500 bg-amber-500/15 text-amber-200"
                    : "border-white/15 bg-[#181B22] text-zinc-300 hover:text-white"
                }`}
              >
                {t("language.englishFull")}
              </button>
              <button
                type="button"
                onClick={() => setAppLanguage("tr")}
                className={`rounded-sm border px-4 py-2 text-sm font-medium transition-colors ${
                  currentLang === "tr"
                    ? "border-amber-500 bg-amber-500/15 text-amber-200"
                    : "border-white/15 bg-[#181B22] text-zinc-300 hover:text-white"
                }`}
              >
                {t("language.turkishFull")}
              </button>
            </div>
          </section>

          <form
            onSubmit={handleSave}
            className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
          >
            <h2 className="text-base font-semibold text-white">
              {t("views.settings.pathsSection")}
            </h2>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.steamPathsLabel")}</span>
              <textarea
                rows={2}
                value={steamText}
                onChange={(e) => setSteamText(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
              />
            </label>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.gogPathsLabel")}</span>
              <textarea
                rows={2}
                value={gogText}
                onChange={(e) => setGogText(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
              />
            </label>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.epicPathsLabel")}</span>
              <textarea
                rows={2}
                value={epicText}
                onChange={(e) => setEpicText(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
              />
            </label>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.amazonPathsLabel")}</span>
              <textarea
                rows={2}
                value={amazonText}
                onChange={(e) => setAmazonText(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
              />
            </label>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.tempDirLabel")}</span>
              <input
                value={tempDir}
                onChange={(e) => setTempDir(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
              />
            </label>

            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("views.settings.compressionLabel", { level: compressionLevel })}</span>
              <input
                type="range"
                min={1}
                max={19}
                value={compressionLevel}
                onChange={(e) => setCompressionLevel(Number(e.target.value))}
                className="w-full accent-amber-500"
              />
            </label>

            <div className="space-y-3 rounded-sm border border-white/10 bg-[#090A0D] p-3">
              <p className="text-xs font-semibold text-white">
                {t("views.settings.experienceSection")}
              </p>
              <label className="flex items-start gap-2.5 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={ambientLighting}
                  onChange={(e) => setAmbientLighting(e.target.checked)}
                  className="mt-0.5 accent-amber-500"
                />
                <span>
                  <span className="block font-medium">
                    {t("views.settings.ambientLightingLabel")}
                  </span>
                  <span className="text-[11px] text-zinc-400">
                    {t("views.settings.ambientLightingHint")}
                  </span>
                </span>
              </label>
              <label className="flex items-start gap-2.5 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={soundEffects}
                  onChange={(e) => setSoundEffects(e.target.checked)}
                  className="mt-0.5 accent-amber-500"
                />
                <span>
                  <span className="block font-medium">
                    {t("views.settings.soundEffectsLabel")}
                  </span>
                  <span className="text-[11px] text-zinc-400">
                    {t("views.settings.soundEffectsHint")}
                  </span>
                </span>
              </label>
            </div>

            <div className="flex items-center gap-3">
              <button
                type="submit"
                className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
              >
                <Save className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.settings.saveButton")}
              </button>
              {savedToast && (
                <span className="inline-flex items-center gap-1 text-xs text-emerald-400">
                  <Check className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.settings.savedToast")}
                </span>
              )}
            </div>
          </form>
        </div>
      ) : (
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

            {/* SteamGridDB Artwork Key (Optional Override) */}
            <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-4 lg:col-span-2">
              <div className="flex items-center justify-between">
                <h3 className="text-sm font-semibold text-white">
                  {t("views.settings.accounts.steamGridTitle")}
                </h3>
                <span className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
                  {steamGridConfigured
                    ? t("views.settings.accounts.steamGridSaved")
                    : t("views.settings.accounts.steamGridMissing")}
                </span>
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
                      setSteamGridConfigured(saved);
                      setSteamGridKey("");
                    })
                  }
                  className="rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold text-zinc-950"
                >
                  {t("views.settings.accounts.saveSteamGridButton")}
                </button>
              </div>
            </section>
          </div>
        </div>
      )}
    </div>
  );
}
