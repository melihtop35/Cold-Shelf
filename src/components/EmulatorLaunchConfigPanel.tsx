import { FolderOpen, RotateCcw, Save, SlidersHorizontal, Terminal } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  clearEmulatorGameConfig,
  getEmulatorGameConfig,
  getSettings,
  pickArchiveOutputDir,
  pickEmulatorCore,
  pickEmulatorRomFile,
  previewEmulatorLaunch,
  saveEmulatorGameConfig,
  type EmulatorGameLaunchOverride,
  type EmulatorProfile,
  type ResolvedEmulatorLaunch,
  type UnifiedGameEntry,
} from "../types/ipc";

interface EmulatorLaunchConfigPanelProps {
  game: UnifiedGameEntry;
}

export function EmulatorLaunchConfigPanel({ game }: EmulatorLaunchConfigPanelProps) {
  const { t } = useTranslation();
  const gameKey = `${game.store}:${game.storeAppId}`;
  const emu = game.emulatorGame;

  const [open, setOpen] = useState(false);
  const [profiles, setProfiles] = useState<EmulatorProfile[]>([]);
  const [profileId, setProfileId] = useState<string>("");
  const [customArgsText, setCustomArgsText] = useState<string>("");
  const [coreOverride, setCoreOverride] = useState<string>("");
  const [workingDirOverride, setWorkingDirOverride] = useState<string>("");
  const [romOverride, setRomOverride] = useState<string>("");
  const [resolvedPreview, setResolvedPreview] = useState<ResolvedEmulatorLaunch | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setError(null);
    setNotice(null);
    void Promise.all([getSettings(), getEmulatorGameConfig(gameKey)])
      .then(([settings, cfg]) => {
        if (!active) return;
        setProfiles(Array.isArray(settings?.emulatorProfiles) ? settings.emulatorProfiles : []);
        setProfileId(cfg?.profileId ?? "");
        setCustomArgsText(cfg?.customArgs?.join("\n") ?? "");
        setCoreOverride(cfg?.corePathOverride ?? "");
        setWorkingDirOverride(cfg?.workingDirOverride ?? "");
        setRomOverride(cfg?.romPathOverride ?? "");
      })
      .catch((err) => {
        if (active) setError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      active = false;
    };
  }, [open, gameKey]);

  if (!emu) return null;

  function buildOverride(): EmulatorGameLaunchOverride {
    const args = customArgsText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    return {
      gameKey,
      profileId: profileId.trim() || null,
      customArgs: args.length > 0 ? args : null,
      corePathOverride: coreOverride.trim() || null,
      workingDirOverride: workingDirOverride.trim() || null,
      romPathOverride: romOverride.trim() || null,
    };
  }

  async function handleSave() {
    setError(null);
    setNotice(null);
    setBusy(true);
    try {
      await saveEmulatorGameConfig(buildOverride());
      setNotice(t("emulatorLaunch.savedNotice"));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleReset() {
    setError(null);
    setNotice(null);
    setBusy(true);
    try {
      await clearEmulatorGameConfig(gameKey);
      setProfileId("");
      setCustomArgsText("");
      setCoreOverride("");
      setWorkingDirOverride("");
      setRomOverride("");
      setResolvedPreview(null);
      setNotice(t("emulatorLaunch.resetNotice"));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handlePreview() {
    setError(null);
    setNotice(null);
    setBusy(true);
    try {
      const resolved = await previewEmulatorLaunch(
        gameKey,
        game.installPath,
        buildOverride(),
      );
      setResolvedPreview(resolved);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="space-y-0.5">
          <p className="font-semibold text-zinc-100">
            {t("emulatorLaunch.panelTitle", {
              profile: emu.profileName,
              platform: emu.platformLabel,
            })}
          </p>
          {emu.requiresUserFirmware && (
            <p className="text-[11px] text-sky-300">{t("emulatorLaunch.firmwareReminder")}</p>
          )}
        </div>
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
          className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 font-medium text-amber-200 hover:bg-amber-500/20"
        >
          <SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
          {open ? t("emulatorLaunch.hideConfigButton") : t("emulatorLaunch.openConfigButton")}
        </button>
      </div>

      {open && (
        <div className="space-y-3 border-t border-white/10 pt-3">
          <label className="block space-y-1 text-zinc-300">
            <span>{t("emulatorLaunch.profileOverrideLabel")}</span>
            <select
              aria-label={t("emulatorLaunch.profileOverrideLabel")}
              value={profileId}
              onChange={(e) => setProfileId(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-2 text-xs text-white"
            >
              <option value="">
                {t("emulatorLaunch.defaultProfileOption", { profile: emu.profileName })}
              </option>
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name} ({p.platformLabel})
                </option>
              ))}
            </select>
          </label>

          <label className="block space-y-1 text-zinc-300">
            <span>{t("emulatorLaunch.customArgsLabel")}</span>
            <textarea
              rows={2}
              value={customArgsText}
              onChange={(e) => setCustomArgsText(e.target.value)}
              placeholder={t("emulatorLaunch.customArgsPlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2 font-mono text-xs text-white placeholder:text-zinc-500"
            />
          </label>

          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block space-y-1 text-zinc-300">
              <span>{t("emulatorLaunch.coreOverrideLabel")}</span>
              <div className="flex gap-1.5">
                <input
                  value={coreOverride}
                  onChange={(e) => setCoreOverride(e.target.value)}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 font-mono text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => {
                    void pickEmulatorCore(coreOverride || null).then((picked) => {
                      if (picked) setCoreOverride(picked);
                    });
                  }}
                  className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1.5 text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                </button>
              </div>
            </label>

            <label className="block space-y-1 text-zinc-300">
              <span>{t("emulatorLaunch.workingDirOverrideLabel")}</span>
              <div className="flex gap-1.5">
                <input
                  value={workingDirOverride}
                  onChange={(e) => setWorkingDirOverride(e.target.value)}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 font-mono text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => {
                    void pickArchiveOutputDir(workingDirOverride || null).then((picked) => {
                      if (picked) setWorkingDirOverride(picked);
                    });
                  }}
                  className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1.5 text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                </button>
              </div>
            </label>
          </div>

          <label className="block space-y-1 text-zinc-300">
            <span>{t("emulatorLaunch.romOverrideLabel")}</span>
            <div className="flex gap-1.5">
              <input
                value={romOverride}
                onChange={(e) => setRomOverride(e.target.value)}
                placeholder={emu.romPath}
                className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500"
              />
              <button
                type="button"
                onClick={() => {
                  void pickEmulatorRomFile(romOverride || emu.romPath).then((picked) => {
                    if (picked) setRomOverride(picked);
                  });
                }}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1.5 text-zinc-200 hover:border-amber-400"
              >
                <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              </button>
            </div>
          </label>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleSave()}
              className="inline-flex items-center gap-1 rounded-sm bg-amber-500 px-3 py-1.5 font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              <Save className="h-3 w-3" aria-hidden="true" />
              {t("emulatorLaunch.saveButton")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handlePreview()}
              className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-1.5 font-medium text-emerald-300 hover:bg-emerald-500/20"
            >
              <Terminal className="h-3 w-3" aria-hidden="true" />
              {t("emulatorLaunch.previewButton")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleReset()}
              className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-3 py-1.5 text-zinc-300 hover:text-white"
            >
              <RotateCcw className="h-3 w-3" aria-hidden="true" />
              {t("emulatorLaunch.resetButton")}
            </button>
          </div>

          {resolvedPreview && (
            <div
              data-testid="emulator-launch-preview"
              className="space-y-1 rounded-sm border border-emerald-500/35 bg-[color:var(--surface-base)] p-2.5 font-mono text-[11px] text-emerald-200"
            >
              <p className="break-all">
                {t("emulatorLaunch.previewExecutable", { path: resolvedPreview.executable })}
              </p>
              <p className="break-all">
                {t("emulatorLaunch.previewArgs", { args: JSON.stringify(resolvedPreview.args) })}
              </p>
              <p className="break-all">
                {t("emulatorLaunch.previewWorkingDir", { dir: resolvedPreview.workingDir })}
              </p>
            </div>
          )}

          {notice && <p className="text-emerald-300">{notice}</p>}
          {error && (
            <p role="alert" className="text-rose-400">
              {error}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
