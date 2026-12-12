import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocalActivity } from "../hooks/useLocalActivity";
import {
  clearActivityExecutable,
  clearActivityTrackingConfig,
  getActivityExecutable,
  getActivityTrackingConfig,
  pickActivityExecutable,
  pickActivityRelativeExecutable,
  saveActivityTrackingConfig,
  type LocalActivityTrackingConfig,
  type LocalActivityTrackingStatus,
  type ProcessTrackingMode,
} from "../types/ipc";

function defaultConfig(gameKey: string, primaryExecutable: string | null): LocalActivityTrackingConfig {
  return {
    gameKey,
    trackingMode: "automatic",
    primaryExecutable,
    additionalExecutables: [],
    launcherExecutable: null,
    ignoredExecutables: [],
    allowExternalChildren: false,
  };
}

export function LocalActivity({ gameKey, installed }: { gameKey: string; installed: boolean }) {
  const { t, i18n } = useTranslation();
  const { snapshot, error } = useLocalActivity();
  const [selected, setSelected] = useState<string | null>(null);
  const [selectionLoaded, setSelectionLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selectionError, setSelectionError] = useState<string | null>(null);

  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [status, setStatus] = useState<LocalActivityTrackingStatus | null>(null);
  const [draftConfig, setDraftConfig] = useState<LocalActivityTrackingConfig>(() =>
    defaultConfig(gameKey, null),
  );
  const [ignoredInput, setIgnoredInput] = useState("");
  const [advancedNotice, setAdvancedNotice] = useState<string | null>(null);
  const [advancedError, setAdvancedError] = useState<string | null>(null);

  useEffect(() => {
    if (!installed) return;
    let active = true;
    void getActivityExecutable(gameKey)
      .then(([path, err]) => {
        if (active) {
          setSelected(path);
          setSelectionError(err);
          setSelectionLoaded(true);
        }
      })
      .catch((reason: unknown) => {
        if (active) setSelectionError(String(reason));
      });
    return () => {
      active = false;
    };
  }, [gameKey, installed]);

  useEffect(() => {
    if (!installed || !advancedOpen) return;
    if (typeof getActivityTrackingConfig !== "function") return;
    let active = true;
    setAdvancedError(null);
    void getActivityTrackingConfig(gameKey)
      .then((res) => {
        if (!active || !res || typeof res !== "object" || !res.config) return;
        setStatus(res);
        setDraftConfig(res.config);
      })
      .catch((reason: unknown) => {
        if (active) setAdvancedError(String(reason));
      });
    return () => {
      active = false;
    };
  }, [advancedOpen, gameKey, installed]);

  async function choose() {
    setBusy(true);
    try {
      const path = await pickActivityExecutable(gameKey);
      if (path !== null) {
        setSelected(path);
        setSelectionError(null);
        setDraftConfig((prev) => ({ ...prev, primaryExecutable: path }));
      }
    } catch (reason) {
      setSelectionError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function clear() {
    setBusy(true);
    setSelectionError(null);
    try {
      await clearActivityExecutable(gameKey);
      setSelected(null);
      setDraftConfig((prev) => ({ ...prev, primaryExecutable: null }));
    } catch (reason) {
      setSelectionError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function pickLauncher() {
    if (typeof pickActivityRelativeExecutable !== "function") return;
    setBusy(true);
    setAdvancedError(null);
    try {
      const path = await pickActivityRelativeExecutable(gameKey, true);
      if (path) {
        setDraftConfig((prev) => ({ ...prev, launcherExecutable: path }));
      }
    } catch (reason) {
      setAdvancedError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function addAdditionalExecutable() {
    if (typeof pickActivityRelativeExecutable !== "function") return;
    setBusy(true);
    setAdvancedError(null);
    try {
      const path = await pickActivityRelativeExecutable(gameKey, false);
      if (path) {
        setDraftConfig((prev) => ({
          ...prev,
          additionalExecutables: prev.additionalExecutables.includes(path)
            ? prev.additionalExecutables
            : [...prev.additionalExecutables, path],
        }));
      }
    } catch (reason) {
      setAdvancedError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function pickIgnoredExecutable() {
    if (typeof pickActivityRelativeExecutable !== "function") return;
    setBusy(true);
    setAdvancedError(null);
    try {
      const path = await pickActivityRelativeExecutable(gameKey, true);
      if (path) {
        setDraftConfig((prev) => ({
          ...prev,
          ignoredExecutables: prev.ignoredExecutables.includes(path)
            ? prev.ignoredExecutables
            : [...prev.ignoredExecutables, path],
        }));
      }
    } catch (reason) {
      setAdvancedError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  function addIgnoredManual() {
    const trimmed = ignoredInput.trim();
    if (!trimmed) return;
    setDraftConfig((prev) => ({
      ...prev,
      ignoredExecutables: prev.ignoredExecutables.includes(trimmed)
        ? prev.ignoredExecutables
        : [...prev.ignoredExecutables, trimmed],
    }));
    setIgnoredInput("");
  }

  async function saveAdvancedConfig() {
    if (typeof saveActivityTrackingConfig !== "function") return;
    setBusy(true);
    setAdvancedError(null);
    setAdvancedNotice(null);
    try {
      const next = await saveActivityTrackingConfig({
        ...draftConfig,
        gameKey,
        primaryExecutable: draftConfig.primaryExecutable ?? selected,
      });
      setStatus(next);
      setDraftConfig(next.config);
      setSelected(next.config.primaryExecutable ?? null);
      setAdvancedNotice(t("activitySetup.advancedSaved"));
    } catch (reason) {
      setAdvancedError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function resetAdvancedConfig() {
    if (typeof clearActivityTrackingConfig !== "function") return;
    setBusy(true);
    setAdvancedError(null);
    setAdvancedNotice(null);
    try {
      const next = await clearActivityTrackingConfig(gameKey);
      setStatus(next);
      setDraftConfig(next.config);
      setSelected(next.config.primaryExecutable ?? null);
      setSelectionError(null);
      setAdvancedNotice(t("activitySetup.advancedResetNotice"));
    } catch (reason) {
      setAdvancedError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  const activity = snapshot?.games[gameKey];
  const minutes = activity ? Math.floor(activity.elapsedMillis / 60000) : 0;

  return (
    <section className="space-y-2 rounded-md border border-white/10 bg-[#0c0f15] p-4">
      <h3 className="text-sm font-bold text-white">{t("localActivity.title")}</h3>
      <p className="text-xs text-zinc-400">{t("localActivity.hint")}</p>
      <p className="text-[11px] leading-relaxed text-zinc-500">
        {t("localActivity.storeSeparationNote")}
      </p>
      {error && (
        <p role="alert" className="text-xs text-amber-300">
          {t("localActivity.error")}: {error}
        </p>
      )}
      {!snapshot && !error && <p className="text-xs text-zinc-400">{t("common.loading")}</p>}
      {snapshot && !activity && <p className="text-xs text-zinc-400">{t("localActivity.unknown")}</p>}
      {activity && (
        <dl className="grid gap-2 text-sm sm:grid-cols-2">
          <div>
            <dt className="text-zinc-400">{t("localActivity.playtime")}</dt>
            <dd>
              {t("gameDetail.storeActivity.duration", {
                hours: Math.floor(minutes / 60),
                minutes: minutes % 60,
              })}
            </dd>
          </div>
          <div>
            <dt className="text-zinc-400">{t("localActivity.lastPlayed")}</dt>
            <dd>{new Date(activity.lastPlayed * 1000).toLocaleString(i18n.resolvedLanguage)}</dd>
          </div>
        </dl>
      )}
      {installed && (
        <div className="space-y-2 border-t border-white/10 pt-3">
          <p className="text-xs text-zinc-400">{t("activitySetup.hint")}</p>
          {selected && (
            <p className="break-all text-xs text-zinc-300">
              {t("activitySetup.selected")}: {selected}
            </p>
          )}
          {selectionError && (
            <p role="alert" className="break-words text-xs text-amber-300">
              {t("common.errorPrefix")}: {selectionError}
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy || !selectionLoaded}
              onClick={() => void choose()}
              className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50"
            >
              {t("activitySetup.choose")}
            </button>
            {selected && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void clear()}
                className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50"
              >
                {t("activitySetup.reset")}
              </button>
            )}
            <button
              type="button"
              aria-expanded={advancedOpen}
              onClick={() => setAdvancedOpen((prev) => !prev)}
              className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-300 hover:border-white/30"
            >
              {t("activitySetup.advancedToggle")}
            </button>
          </div>

          {advancedOpen && (
            <div className="mt-2 space-y-3 rounded-sm border border-white/10 bg-[#12151E] p-3">
              <label className="block text-xs text-zinc-300">
                <span>{t("activitySetup.trackingModeLabel")}</span>
                <select
                  value={draftConfig.trackingMode}
                  onChange={(e) =>
                    setDraftConfig((prev) => ({
                      ...prev,
                      trackingMode: e.target.value as ProcessTrackingMode,
                    }))
                  }
                  className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
                >
                  <option value="automatic">{t("activitySetup.modes.automatic")}</option>
                  <option value="direct_only">{t("activitySetup.modes.directOnly")}</option>
                  <option value="launcher_to_child">
                    {t("activitySetup.modes.launcherToChild")}
                  </option>
                </select>
              </label>

              {draftConfig.trackingMode === "launcher_to_child" && (
                <div className="space-y-1.5">
                  <p className="text-xs font-medium text-zinc-300">
                    {t("activitySetup.launcherExecutableLabel")}
                  </p>
                  <p className="text-[11px] text-zinc-400">
                    {t("activitySetup.launcherExecutableHint")}
                  </p>
                  {draftConfig.launcherExecutable && (
                    <p className="break-all font-mono text-[11px] text-sky-200">
                      {draftConfig.launcherExecutable}
                    </p>
                  )}
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void pickLauncher()}
                      className="rounded-sm border border-sky-400/35 bg-sky-500/10 px-2.5 py-1 text-xs text-sky-100 hover:bg-sky-500/20 disabled:opacity-50"
                    >
                      {t("activitySetup.chooseLauncher")}
                    </button>
                    {draftConfig.launcherExecutable && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() =>
                          setDraftConfig((prev) => ({ ...prev, launcherExecutable: null }))
                        }
                        className="rounded-sm border border-white/15 px-2.5 py-1 text-xs text-zinc-300"
                      >
                        {t("activitySetup.clearLauncher")}
                      </button>
                    )}
                  </div>
                </div>
              )}

              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-zinc-300">
                    {t("activitySetup.additionalExecutablesLabel")}
                  </span>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void addAdditionalExecutable()}
                    className="rounded-sm border border-white/15 px-2 py-1 text-[11px] text-zinc-200 hover:border-white/30 disabled:opacity-50"
                  >
                    {t("activitySetup.addExecutable")}
                  </button>
                </div>
                {draftConfig.additionalExecutables.length > 0 && (
                  <ul className="space-y-1">
                    {draftConfig.additionalExecutables.map((exe) => (
                      <li
                        key={exe}
                        className="flex items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1 font-mono text-[11px] text-zinc-200"
                      >
                        <span className="break-all">{exe}</span>
                        <button
                          type="button"
                          onClick={() =>
                            setDraftConfig((prev) => ({
                              ...prev,
                              additionalExecutables: prev.additionalExecutables.filter(
                                (item) => item !== exe,
                              ),
                            }))
                          }
                          className="shrink-0 text-rose-300 hover:text-rose-200"
                        >
                          {t("saveProtection.remove")}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>

              <div className="space-y-1.5">
                <span className="block text-xs font-medium text-zinc-300">
                  {t("activitySetup.ignoredExecutablesLabel")}
                </span>
                <div className="flex flex-wrap gap-2">
                  <input
                    type="text"
                    value={ignoredInput}
                    onChange={(e) => setIgnoredInput(e.target.value)}
                    placeholder={t("activitySetup.ignoredPlaceholder")}
                    className="min-w-0 flex-1 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2 py-1 font-mono text-xs text-white"
                  />
                  <button
                    type="button"
                    onClick={addIgnoredManual}
                    className="rounded-sm border border-white/15 px-2.5 py-1 text-xs text-zinc-200"
                  >
                    {t("saveProtection.add")}
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void pickIgnoredExecutable()}
                    className="rounded-sm border border-white/15 px-2.5 py-1 text-xs text-zinc-200"
                  >
                    {t("gameActions.browse")}
                  </button>
                </div>
                {draftConfig.ignoredExecutables.length > 0 && (
                  <ul className="space-y-1">
                    {draftConfig.ignoredExecutables.map((exe) => (
                      <li
                        key={exe}
                        className="flex items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1 font-mono text-[11px] text-zinc-300"
                      >
                        <span className="break-all">{exe}</span>
                        <button
                          type="button"
                          onClick={() =>
                            setDraftConfig((prev) => ({
                              ...prev,
                              ignoredExecutables: prev.ignoredExecutables.filter(
                                (item) => item !== exe,
                              ),
                            }))
                          }
                          className="shrink-0 text-rose-300 hover:text-rose-200"
                        >
                          {t("saveProtection.remove")}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>

              <label className="flex items-start gap-2 text-xs text-zinc-300">
                <input
                  type="checkbox"
                  checked={draftConfig.allowExternalChildren}
                  onChange={(e) =>
                    setDraftConfig((prev) => ({
                      ...prev,
                      allowExternalChildren: e.target.checked,
                    }))
                  }
                  className="mt-0.5"
                />
                <span>
                  <span className="block font-medium">
                    {t("activitySetup.allowExternalChildrenLabel")}
                  </span>
                  <span className="block text-[11px] text-zinc-400">
                    {t("activitySetup.allowExternalChildrenHint")}
                  </span>
                </span>
              </label>

              {status && (
                <p className="text-[11px] text-zinc-400">
                  {t("activitySetup.telemetrySummary", {
                    pollSeconds: status.pollIntervalSeconds,
                    maxGapSeconds: status.maxGapSeconds,
                  })}
                </p>
              )}

              {status?.validationWarnings.map((warning) => (
                <p key={warning} role="alert" className="text-xs text-amber-300">
                  {warning}
                </p>
              ))}
              {advancedError && (
                <p role="alert" className="text-xs text-rose-300">
                  {t("common.errorPrefix")}: {advancedError}
                </p>
              )}
              {advancedNotice && (
                <p role="status" className="text-xs text-emerald-300">
                  {advancedNotice}
                </p>
              )}

              <div className="flex flex-wrap gap-2 pt-1">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void saveAdvancedConfig()}
                  className="rounded-sm bg-emerald-500 px-3 py-1.5 text-xs font-bold text-zinc-950 hover:bg-emerald-400 disabled:opacity-50"
                >
                  {t("activitySetup.saveAdvanced")}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void resetAdvancedConfig()}
                  className="rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-200 disabled:opacity-50"
                >
                  {t("activitySetup.resetAdvanced")}
                </button>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
