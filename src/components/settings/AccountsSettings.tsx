import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  KeyRound,
  LogIn,
  LogOut,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  IPC_EVENTS,
  getLinkedAccounts,
  isStoreArchivable,
  isTauriRuntime,
  linkEpicAccount,
  linkPlaystationNpsso,
  linkSteamAccount,
  openExternalUrl,
  startStoreWebviewLogin,
  subscribeEvent,
  syncAllAccounts,
  syncSingleAccount,
  unlinkAccount,
  type AccountAuthEventPayload,
  type AccountSyncProgress,
  type AppSettings,
  type LinkedAccountInfo,
  type OAuthConfigUrls,
  type StoreKind,
} from "../../types/ipc";
import {
  classifyLinkedAccountState,
  getProviderLimitationKey,
  type ClassifiedAccountSyncState,
} from "../../utils/accountSyncStatus";
import {
  formatLocaleDateTime,
  localizeAccountLabel,
  localizeAuthMode,
} from "../../utils/i18nFormat";
import { MiniProgressBar } from "../MiniProgressBar";

interface AccountsSettingsProps {
  settings: AppSettings;
  oauthUrls: OAuthConfigUrls | null;
  accountBusy: boolean;
  accountError: string | null;
  syncProgress?: Partial<Record<StoreKind, AccountSyncProgress>>;
  runAccountAction: (fn: () => Promise<void>) => Promise<void>;
  onSettingsSaved: (updated: AppSettings) => void;
  onLibraryChanged: () => void;
  extraSlot?: React.ReactNode;
}

interface AuthBannerState {
  tone: "success" | "warning" | "error";
  text: string;
  store: StoreKind;
}

const DIRECT_STORES: StoreKind[] = [
  "steam",
  "gog",
  "epic",
  "amazon",
  "ea",
  "ubisoft",
  "xbox",
  "playstation",
];

function syncStatusBadgeClass(tone: ClassifiedAccountSyncState["tone"]): string {
  switch (tone) {
    case "emerald":
      return "border-emerald-500/40 bg-emerald-500/15 text-emerald-300";
    case "rose":
      return "border-rose-500/45 bg-rose-500/15 text-rose-300";
    case "amber":
      return "border-amber-500/45 bg-amber-500/15 text-amber-300";
    default:
      return "border-white/10 bg-[color:var(--surface-plate)] text-zinc-400";
  }
}

export function AccountsSettings({
  settings,
  oauthUrls,
  accountBusy,
  accountError,
  syncProgress,
  runAccountAction,
  onSettingsSaved,
  onLibraryChanged,
  extraSlot,
}: AccountsSettingsProps) {
  const { t, i18n } = useTranslation();
  const [steamId64, setSteamId64] = useState("");
  const [steamApiKey, setSteamApiKey] = useState("");
  const [epicCode, setEpicCode] = useState("");
  const [psnNpsso, setPsnNpsso] = useState("");
  const [pendingStore, setPendingStore] = useState<StoreKind | null>(null);
  const [syncingStore, setSyncingStore] = useState<StoreKind | "all" | null>(null);
  const [unlinkingStores, setUnlinkingStores] = useState<Partial<Record<StoreKind, boolean>>>({});
  const [authBanner, setAuthBanner] = useState<AuthBannerState | null>(null);

  const unlinkedInSessionRef = useRef<Set<StoreKind>>(new Set());
  const latestRef = useRef({ onLibraryChanged, onSettingsSaved, settings, t });
  latestRef.current = { onLibraryChanged, onSettingsSaved, settings, t };

  useEffect(() => {
    let mounted = true;
    const unlistenPromise = subscribeEvent<AccountAuthEventPayload>(
      IPC_EVENTS.ACCOUNT_AUTH_RESULT,
      (payload) => {
        if (!mounted) return;
        const {
          onLibraryChanged: notifyLibrary,
          onSettingsSaved: saveUpdated,
          settings: curSettings,
          t: tr,
        } = latestRef.current;
        setPendingStore(null);
        if ((payload.status === "linked" || payload.status === "local_fallback") && payload.account) {
          if (unlinkedInSessionRef.current.has(payload.store)) {
            return;
          }
          saveUpdated({
            ...curSettings,
            linkedAccounts: [
              ...curSettings.linkedAccounts.filter((a) => a.store !== payload.store),
              payload.account,
            ],
          });
          setAuthBanner({
            tone: payload.status === "local_fallback" ? "warning" : "success",
            store: payload.store,
            text:
              payload.message ??
              tr("views.settings.accounts.authSuccess", {
                store: tr(`stores.${payload.store}`),
                count: payload.account.ownedCount,
              }),
          });
          notifyLibrary();
        } else if (payload.status === "cancelled") {
          setAuthBanner({
            tone: "warning",
            store: payload.store,
            text: tr("views.settings.accounts.authCancelled"),
          });
        } else if (payload.status === "error" && payload.message) {
          setAuthBanner({
            tone: "error",
            store: payload.store,
            text: `${tr("common.errorPrefix")}: ${payload.message}`,
          });
        }
      },
    );
    return () => {
      mounted = false;
      void unlistenPromise.then((u) => u());
    };
  }, []);

  function findAccount(store: StoreKind): LinkedAccountInfo | undefined {
    return settings.linkedAccounts.find((a) => a?.store === store);
  }

  function formatSyncTimestamp(iso: string | null): string {
    if (!iso) return t("views.settings.accounts.noCompleteSync");
    return formatLocaleDateTime(iso, i18n.language);
  }

  async function reconcileAccountsAfterUnlink(unlinkedStore: StoreKind): Promise<LinkedAccountInfo[]> {
    const cur = latestRef.current.settings.linkedAccounts;
    const filteredLocal = cur.filter(
      (a) => a.store !== unlinkedStore && !unlinkedInSessionRef.current.has(a.store),
    );
    const authoritative = await getLinkedAccounts().catch(() => null);
    if (Array.isArray(authoritative)) {
      const cleaned = authoritative.filter(
        (a) => a.store !== unlinkedStore && !unlinkedInSessionRef.current.has(a.store),
      );
      if (isTauriRuntime() || cleaned.length > 0 || filteredLocal.length === 0) {
        return cleaned;
      }
    }
    return filteredLocal;
  }

  async function handleSignOutStore(store: StoreKind) {
    const storeLabel = t(`stores.${store}`);
    const hadInFlightSync = syncingStore === store || syncingStore === "all";
    unlinkedInSessionRef.current.add(store);
    setUnlinkingStores((prev) => ({ ...prev, [store]: true }));
    if (pendingStore === store) {
      setPendingStore(null);
    }
    try {
      await unlinkAccount(store);
      const nextAccounts = await reconcileAccountsAfterUnlink(store);
      const { settings: curSettings, onSettingsSaved: saveUpdated, onLibraryChanged: notifyLibrary } =
        latestRef.current;
      saveUpdated({
        ...curSettings,
        linkedAccounts: nextAccounts,
      });
      if (hadInFlightSync) {
        setAuthBanner({
          tone: "warning",
          store,
          text: latestRef.current.t("views.settings.accounts.signOutCancelledSync", {
            store: storeLabel,
          }),
        });
      }
      notifyLibrary();
    } catch (err) {
      setAuthBanner({
        tone: "error",
        store,
        text: `${t("common.errorPrefix")}: ${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      setUnlinkingStores((prev) => ({ ...prev, [store]: false }));
    }
  }

  return (
    <div className="@container space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-amber-500/30 bg-amber-500/10 p-4">
        <div className="flex items-center gap-2 text-xs text-amber-200">
          <KeyRound className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
          <span>{t("views.settings.accounts.securityNote")}</span>
        </div>
        <button
          type="button"
          disabled={accountBusy || settings.linkedAccounts.length === 0}
          onClick={() =>
            void runAccountAction(async () => {
              unlinkedInSessionRef.current.clear();
              setSyncingStore("all");
              try {
                const updated = await syncAllAccounts();
                const { settings: curSettings, onSettingsSaved: saveUpdated, onLibraryChanged: notifyLibrary } =
                  latestRef.current;
                const remaining = updated.filter(
                  (account) => !unlinkedInSessionRef.current.has(account.store),
                );
                saveUpdated({ ...curSettings, linkedAccounts: remaining });
                const hasIssue = remaining.some((account) => {
                  const st = classifyLinkedAccountState(account);
                  return st.status === "partial" || st.status === "failed" || st.status === "expired";
                });
                if (hasIssue) {
                  setAuthBanner({
                    tone: "warning",
                    store: remaining[0]?.store ?? "steam",
                    text: latestRef.current.t("views.settings.accounts.syncBanners.bulkPartial"),
                  });
                }
                notifyLibrary();
              } finally {
                setSyncingStore(null);
              }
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

      {accountBusy && (
        <div className="rounded-sm border border-sky-500/35 bg-sky-500/10 p-3">
          <MiniProgressBar
            tone="sky"
            size="xs"
            label={t("progress.actions.syncingAccounts")}
          />
        </div>
      )}

      {authBanner && (
        <div
          role="status"
          data-tone={authBanner.tone}
          className={`flex items-center gap-2 rounded-sm border p-3 text-xs ${
            authBanner.tone === "success"
              ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-200"
              : authBanner.tone === "warning"
                ? "border-amber-500/45 bg-amber-500/10 text-amber-200"
                : "border-rose-500/40 bg-rose-500/10 text-rose-300"
          }`}
        >
          {authBanner.tone === "success" ? (
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
          ) : authBanner.tone === "warning" ? (
            <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
          ) : (
            <ShieldAlert className="h-4 w-4 shrink-0 text-rose-400" aria-hidden="true" />
          )}
          <span>{authBanner.text}</span>
        </div>
      )}

      {accountError && (
        <div className="flex items-center gap-2 rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          <ShieldAlert className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>
            {t("common.errorPrefix")}: {accountError}
          </span>
        </div>
      )}

      <div className="grid gap-4 @3xl:grid-cols-2">
        {DIRECT_STORES.map((store) => {
          const info = findAccount(store);
          const connected = Boolean(info?.linked);
          const isSigning = pendingStore === store;
          const isUnlinking = Boolean(unlinkingStores[store]);
          const syncState = info ? classifyLinkedAccountState(info) : null;
          const activeSync = syncProgress?.[store];
          const isSyncingNow = Boolean(
            activeSync && activeSync.stage !== "done" && activeSync.stage !== "error",
          );
          const storeLabel = t(`stores.${store}`);

          return (
            <section
              key={store}
              className="flex flex-col justify-between gap-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4"
            >
              <div className="space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="rounded-sm border border-amber-500/35 bg-amber-500/10 px-2 py-0.5 font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
                      {storeLabel}
                    </span>
                    <h3 className="text-sm font-semibold text-white">{storeLabel}</h3>
                    {store === "playstation" && (
                      <span className="rounded-sm border border-amber-400/45 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
                        {t("views.settings.accounts.betaBadge")}
                      </span>
                    )}
                    {!isStoreArchivable(store) && (
                      <span className="rounded-sm border border-sky-400/30 bg-sky-500/10 px-1.5 py-0.5 font-mono text-[10px] text-sky-300">
                        {t("views.settings.accounts.catalogOnlyBadge")}
                      </span>
                    )}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {connected && syncState && (
                      <span
                        data-testid={`account-sync-status-${store}`}
                        data-sync-status={syncState.status}
                        className={`rounded-sm border px-2 py-0.5 font-mono text-[11px] ${syncStatusBadgeClass(syncState.tone)}`}
                      >
                        {t(`views.settings.accounts.syncStatuses.${syncState.status}`)}
                      </span>
                    )}
                    <span
                      className={`rounded-sm border px-2 py-0.5 font-mono text-[11px] ${
                        connected
                          ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                          : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-400"
                      }`}
                    >
                      {connected
                        ? t("views.settings.accounts.linkedBadge", {
                            count: info!.ownedCount,
                          })
                        : t("views.settings.accounts.notLinkedBadge")}
                    </span>
                  </div>
                </div>

                {connected && info ? (
                  <div className="space-y-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3 py-2 font-mono text-[11px] text-zinc-300">
                    <div>
                      {t("views.settings.accounts.accountNameLabel", {
                        name: localizeAccountLabel(t, store, info.accountLabel),
                      })}
                    </div>
                    <div className="text-zinc-400">
                      {t("views.settings.accounts.lastCompleteSyncLabel", {
                        time: formatSyncTimestamp(info.lastSyncedAt),
                      })}
                    </div>
                    {syncState?.showLastAttempt && info.lastSyncAttemptAt && (
                      <div className="text-zinc-500">
                        {t("views.settings.accounts.lastAttemptLabel", {
                          time: formatSyncTimestamp(info.lastSyncAttemptAt),
                        })}
                      </div>
                    )}
                    {info.authMode && (
                      <div className="text-zinc-500">
                        {t("views.settings.accounts.authModeLabel", {
                          mode: localizeAuthMode(t, info.authMode),
                        })}
                      </div>
                    )}
                    {(syncState?.status === "partial" ||
                      syncState?.status === "failed" ||
                      syncState?.status === "expired") && (
                      <div className="text-zinc-300">
                        {t("views.settings.accounts.cachedLibraryRetained")}
                      </div>
                    )}
                    {info.statusNote && (
                      <div
                        className={
                          syncState?.tone === "rose" ? "text-rose-300" : "text-amber-300"
                        }
                      >
                        {info.statusNote}
                      </div>
                    )}
                  </div>
                ) : (
                  <p className="text-xs text-zinc-400">
                    {t("views.settings.accounts.webviewHint", { store: storeLabel })}
                  </p>
                )}

                <details className="rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)]/70 px-2.5 py-1.5 text-[11px] text-zinc-400">
                  <summary className="cursor-pointer select-none font-medium text-zinc-400 hover:text-zinc-200">
                    {t("views.settings.accounts.providerLimitationToggle")}
                  </summary>
                  <p className="mt-1.5 leading-relaxed text-zinc-400">
                    {t(getProviderLimitationKey(store))}
                  </p>
                </details>

                {store === "xbox" && connected && (
                  <p className="text-xs text-zinc-400">{t("views.library.gamePassNotice")}</p>
                )}

                {store === "playstation" && (
                  <p className="text-xs text-sky-200/90">
                    {t("views.settings.accounts.playstationBetaHint")}
                  </p>
                )}

                {authBanner?.tone === "error" && authBanner.store === store && (
                  <p role="alert" className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-2 text-xs text-rose-300">
                    {authBanner.text}
                  </p>
                )}

                {isSyncingNow && activeSync && (
                  <div className="space-y-1.5 rounded-sm border border-sky-400/35 bg-sky-500/10 p-2.5 font-mono text-[11px] text-sky-200">
                    <div className="flex items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5">
                        <RefreshCw className="h-3 w-3 animate-spin" aria-hidden="true" />
                        {t("views.settings.accounts.syncingProgress", {
                          count: activeSync.fetchedCount,
                        })}
                      </span>
                      {activeSync.currentPage && (
                        <span className="text-sky-300">
                          {t("views.settings.accounts.syncingPageBadge", {
                            page: activeSync.currentPage,
                          })}
                        </span>
                      )}
                    </div>
                    <div className="h-1 w-full overflow-hidden rounded-full bg-white/10">
                      <div
                        className="h-full bg-sky-400 transition-all"
                        style={{
                          width:
                            activeSync.totalEstimated && activeSync.totalEstimated > 0
                              ? `${Math.min(
                                  100,
                                  Math.round(
                                    (activeSync.fetchedCount / activeSync.totalEstimated) * 100,
                                  ),
                                )}%`
                              : "60%",
                        }}
                      />
                    </div>
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  disabled={accountBusy || isSigning || isUnlinking}
                  onClick={() =>
                    void runAccountAction(async () => {
                      unlinkedInSessionRef.current.delete(store);
                      setAuthBanner(null);
                      setPendingStore(store);
                      await startStoreWebviewLogin(store);
                    })
                  }
                  className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-2 text-xs font-bold text-zinc-950 transition-colors hover:bg-amber-400 disabled:opacity-50"
                >
                  <LogIn className="h-3.5 w-3.5" aria-hidden="true" />
                  {isSigning
                    ? t("views.settings.accounts.signingIn")
                    : syncState?.needsReconnect
                      ? t("views.settings.accounts.reconnectWithStore", { store: storeLabel })
                      : t("views.settings.accounts.signInWithStore", { store: storeLabel })}
                </button>

                {connected && (
                  <>
                    <button
                      type="button"
                      disabled={accountBusy || isUnlinking}
                      onClick={() =>
                        void runAccountAction(async () => {
                          unlinkedInSessionRef.current.delete(store);
                          setSyncingStore(store);
                          try {
                            const refreshed = await syncSingleAccount(store);
                            if (unlinkedInSessionRef.current.has(store)) {
                              const nextAccounts = await reconcileAccountsAfterUnlink(store);
                              latestRef.current.onSettingsSaved({
                                ...latestRef.current.settings,
                                linkedAccounts: nextAccounts,
                              });
                              return;
                            }
                            const { settings: curSettings, onSettingsSaved: saveUpdated, t: tr } =
                              latestRef.current;
                            saveUpdated({
                              ...curSettings,
                              linkedAccounts: [
                                ...curSettings.linkedAccounts.filter((a) => a.store !== store),
                                refreshed,
                              ],
                            });
                            const refreshedState = classifyLinkedAccountState(refreshed);
                            if (refreshedState.status === "expired") {
                              setAuthBanner({
                                tone: "error",
                                store,
                                text: tr("views.settings.accounts.syncBanners.expired", {
                                  store: storeLabel,
                                }),
                              });
                            } else if (refreshedState.status === "failed") {
                              setAuthBanner({
                                tone: "error",
                                store,
                                text: tr("views.settings.accounts.syncBanners.failed", {
                                  store: storeLabel,
                                }),
                              });
                            } else if (refreshedState.status === "partial") {
                              setAuthBanner({
                                tone: "warning",
                                store,
                                text: tr("views.settings.accounts.syncBanners.partial", {
                                  store: storeLabel,
                                }),
                              });
                            }
                          } catch (err) {
                            const msg = err instanceof Error ? err.message : String(err);
                            if (/cancelled by sign-out/i.test(msg) || unlinkedInSessionRef.current.has(store)) {
                              const nextAccounts = await reconcileAccountsAfterUnlink(store);
                              latestRef.current.onSettingsSaved({
                                ...latestRef.current.settings,
                                linkedAccounts: nextAccounts,
                              });
                              setAuthBanner({
                                tone: "warning",
                                store,
                                text: latestRef.current.t("views.settings.accounts.signOutCancelledSync", {
                                  store: storeLabel,
                                }),
                              });
                              return;
                            }
                            throw err;
                          } finally {
                            setSyncingStore(null);
                          }
                        })
                      }
                      className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20 disabled:opacity-50"
                    >
                      <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("views.settings.accounts.syncNow")}
                    </button>

                    <button
                      type="button"
                      disabled={isUnlinking}
                      onClick={() => void handleSignOutStore(store)}
                      className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-300 hover:border-rose-500/50 hover:text-rose-300 disabled:opacity-50"
                    >
                      <LogOut className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("views.settings.accounts.signOut")}
                    </button>
                  </>
                )}
              </div>
            </section>
          );
        })}

        {extraSlot}
      </div>

      {/* Collapsible Advanced / Manual Token fallback */}
      <details className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4">
        <summary className="flex cursor-pointer list-none items-center justify-between text-xs font-semibold text-zinc-400 hover:text-zinc-200">
          <span>{t("views.settings.accounts.advancedToggle")}</span>
          <ChevronDown className="h-4 w-4" aria-hidden="true" />
        </summary>

        <div className="mt-4 grid gap-4 @2xl:grid-cols-2 @4xl:grid-cols-3">
          {/* Manual Steam */}
          <div className="space-y-2 rounded-sm border border-white/[0.06] bg-[color:var(--surface-panel)] p-3">
            <h4 className="text-xs font-bold text-white">{t("stores.steam")}</h4>
            <input
              value={steamId64}
              onChange={(e) => setSteamId64(e.target.value)}
              placeholder={t("views.settings.accounts.steamIdLabel")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
            <input
              type="password"
              value={steamApiKey}
              onChange={(e) => setSteamApiKey(e.target.value)}
              placeholder={t("views.settings.accounts.steamKeyLabel")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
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
              className="w-full rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-300"
            >
              {t("views.settings.accounts.linkSteamButton")}
            </button>
          </div>

          {/* Manual Epic */}
          <div className="space-y-2 rounded-sm border border-white/[0.06] bg-[color:var(--surface-panel)] p-3">
            <h4 className="text-xs font-bold text-white">{t("stores.epic")}</h4>
            {oauthUrls && (
              <a
                href={oauthUrls.epicAuthUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 text-[11px] text-amber-400 hover:underline"
              >
                <ExternalLink className="h-3 w-3" aria-hidden="true" />
                {t("views.settings.accounts.openAuthPage")}
              </a>
            )}
            <input
              value={epicCode}
              onChange={(e) => setEpicCode(e.target.value)}
              placeholder={t("views.settings.accounts.authCodeLabel")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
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
              className="w-full rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-300"
            >
              {t("views.settings.accounts.linkEpicButton")}
            </button>
          </div>

          {/* Manual PlayStation NPSSO (Beta) */}
          <div className="space-y-2 rounded-sm border border-[#0070d1]/25 bg-[color:var(--surface-panel)] p-3">
            <div className="flex items-center justify-between gap-2">
              <h4 className="text-xs font-bold text-white">{t("stores.playstation")}</h4>
              <span className="rounded-sm border border-amber-400/45 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[9px] font-bold uppercase text-amber-300">
                {t("views.settings.accounts.betaBadge")}
              </span>
            </div>
            <button
              type="button"
              onClick={() => void openExternalUrl("https://ca.account.sony.com/api/v1/ssocookie")}
              className="inline-flex items-center gap-1 text-[11px] text-[#7dd3fc] hover:underline"
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
              {t("views.settings.accounts.openPsnSsoPage")}
            </button>
            <input
              type="password"
              value={psnNpsso}
              onChange={(e) => setPsnNpsso(e.target.value)}
              placeholder={t("views.settings.accounts.psnNpssoLabel")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
            <button
              type="button"
              disabled={accountBusy || !psnNpsso.trim()}
              onClick={() =>
                void runAccountAction(async () => {
                  const info = await linkPlaystationNpsso(psnNpsso);
                  if (info) {
                    onSettingsSaved({
                      ...settings,
                      linkedAccounts: [
                        ...settings.linkedAccounts.filter((a) => a && a.store !== "playstation"),
                        info,
                      ],
                    });
                    onLibraryChanged();
                  }
                  setPsnNpsso("");
                })
              }
              className="w-full rounded-sm border border-[#38bdf8]/45 bg-[#003791] px-3 py-1.5 text-xs font-semibold text-white hover:bg-[#0070d1] disabled:opacity-50"
            >
              {t("views.settings.accounts.linkPlaystationButton")}
            </button>
          </div>
        </div>
      </details>
    </div>
  );
}
