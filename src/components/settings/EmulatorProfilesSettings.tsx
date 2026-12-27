import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  Pencil,
  PlayCircle,
  Plus,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  listEmulatorPresets,
  pickArchiveOutputDir,
  pickEmulatorCore,
  pickEmulatorExecutable,
  previewEmulatorProfileScan,
  saveSettings,
  type AppSettings,
  type EmulatorPreset,
  type EmulatorPresetId,
  type EmulatorProfile,
  type EmulatorProfileScanPreview,
  type Platform,
} from "../../types/ipc";

interface EmulatorProfilesSettingsProps {
  settings: AppSettings;
  platform?: Platform;
  onSettingsSaved: (updated: AppSettings) => void;
  onLibraryChanged: () => void;
}

function makeProfileId(presetId: EmulatorPresetId, existing: EmulatorProfile[]): string {
  const used = new Set(existing.map((p) => p.id.toLowerCase()));
  let idx = 1;
  while (used.has(`${presetId}-${idx}`)) {
    idx += 1;
  }
  return `${presetId}-${idx}`;
}

function parseExtensionsText(raw: string): string[] {
  return Array.from(
    new Set(
      raw
        .split(/[\s,;]+/)
        .map((s) => s.trim().replace(/^\.+/, "").toLowerCase())
        .filter(Boolean),
    ),
  );
}

function parseArgsLines(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

export function EmulatorProfilesSettings({
  settings,
  platform,
  onSettingsSaved,
  onLibraryChanged,
}: EmulatorProfilesSettingsProps) {
  const { t } = useTranslation();
  const hostPlatform: Platform = platform ?? "windows";
  const profiles = Array.isArray(settings.emulatorProfiles) ? settings.emulatorProfiles : [];

  const [presets, setPresets] = useState<EmulatorPreset[]>([]);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);

  const [presetId, setPresetId] = useState<EmulatorPresetId>("dolphin");
  const [name, setName] = useState("");
  const [platformLabel, setPlatformLabel] = useState("");
  const [executablePath, setExecutablePath] = useState("");
  const [corePath, setCorePath] = useState("");
  const [workingDir, setWorkingDir] = useState("");
  const [romFolders, setRomFolders] = useState<string[]>([]);
  const [extensionsText, setExtensionsText] = useState("");
  const [launchArgsText, setLaunchArgsText] = useState("{rom}");
  const [recursiveScan, setRecursiveScan] = useState(true);
  const [enabled, setEnabled] = useState(true);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<EmulatorProfileScanPreview | null>(null);
  const [previewBusy, setPreviewBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void listEmulatorPresets()
      .then((list) => {
        if (active && Array.isArray(list)) setPresets(list);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const safePresets = Array.isArray(presets) ? presets : [];
  const activePreset = safePresets.find((p) => p.id === presetId) ?? null;

  function applyPresetDefaults(nextPresetId: EmulatorPresetId, presetList = safePresets) {
    setPresetId(nextPresetId);
    const found = presetList.find((p) => p.id === nextPresetId);
    if (!found) return;
    setName(found.name);
    setPlatformLabel(found.defaultPlatformLabel);
    setExtensionsText(found.defaultExtensions.join(", "));
    setLaunchArgsText(found.defaultArgs.join("\n"));
    if (!found.requiresCore) {
      setCorePath("");
    }
  }

  function openNewProfileForm() {
    setError(null);
    setPreview(null);
    setEditingId(null);
    const initialPreset: EmulatorPresetId = safePresets[0]?.id ?? "dolphin";
    applyPresetDefaults(initialPreset);
    setExecutablePath("");
    setCorePath("");
    setWorkingDir("");
    setRomFolders([]);
    setRecursiveScan(true);
    setEnabled(true);
    setFormOpen(true);
  }

  function openEditProfileForm(profile: EmulatorProfile) {
    setError(null);
    setPreview(null);
    setEditingId(profile.id);
    setPresetId(profile.preset);
    setName(profile.name);
    setPlatformLabel(profile.platformLabel);
    setExecutablePath(profile.executablePath);
    setCorePath(profile.corePath ?? "");
    setWorkingDir(profile.workingDir ?? "");
    setRomFolders(profile.romFolders);
    setExtensionsText(profile.fileExtensions.join(", "));
    setLaunchArgsText(profile.launchArgs.join("\n"));
    setRecursiveScan(profile.recursiveScan);
    setEnabled(profile.enabled);
    setFormOpen(true);
  }

  function buildDraftProfile(): EmulatorProfile {
    const id = editingId ?? makeProfileId(presetId, profiles);
    return {
      id,
      name: name.trim(),
      preset: presetId,
      platformLabel: platformLabel.trim(),
      executablePath: executablePath.trim(),
      corePath: corePath.trim() ? corePath.trim() : null,
      workingDir: workingDir.trim() ? workingDir.trim() : null,
      romFolders,
      fileExtensions: parseExtensionsText(extensionsText),
      launchArgs: parseArgsLines(launchArgsText),
      recursiveScan,
      enabled,
    };
  }

  async function handleSaveProfile(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      const draft = buildDraftProfile();
      const nextProfiles = editingId
        ? profiles.map((p) => (p.id === editingId ? draft : p))
        : [...profiles, draft];
      const updated = await saveSettings({
        ...settings,
        emulatorProfiles: nextProfiles,
      });
      onSettingsSaved(updated);
      onLibraryChanged();
      setFormOpen(false);
      setEditingId(null);
      setPreview(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleToggleProfileEnabled(profile: EmulatorProfile) {
    setError(null);
    setBusy(true);
    try {
      const nextProfiles = profiles.map((p) =>
        p.id === profile.id ? { ...p, enabled: !p.enabled } : p,
      );
      const updated = await saveSettings({
        ...settings,
        emulatorProfiles: nextProfiles,
      });
      onSettingsSaved(updated);
      onLibraryChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleDeleteProfile(profileId: string) {
    setError(null);
    setBusy(true);
    try {
      const nextProfiles = profiles.filter((p) => p.id !== profileId);
      const updated = await saveSettings({
        ...settings,
        emulatorProfiles: nextProfiles,
      });
      onSettingsSaved(updated);
      onLibraryChanged();
      if (editingId === profileId) {
        setFormOpen(false);
        setEditingId(null);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleTestScan(profile: EmulatorProfile) {
    setError(null);
    setPreviewBusy(true);
    try {
      const res = await previewEmulatorProfileScan(profile);
      setPreview(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setPreviewBusy(false);
    }
  }

  async function handleAddRomFolder() {
    const picked = await pickArchiveOutputDir(romFolders[romFolders.length - 1] ?? null);
    if (!picked) return;
    if (!romFolders.includes(picked)) {
      setRomFolders([...romFolders, picked]);
    }
  }

  const presetUnsupportedOnHost =
    activePreset != null && !activePreset.supportedHostPlatforms.includes(hostPlatform);

  return (
    <section
      data-testid="emulator-profiles-section"
      className="@container space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h3 className="flex items-center gap-2 text-sm font-semibold text-white">
            <Gamepad2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
            {t("emulatorProfiles.sectionTitle")}
          </h3>
          <p className="mt-1 text-xs text-zinc-400">{t("emulatorProfiles.sectionHint")}</p>
        </div>
        <button
          type="button"
          onClick={openNewProfileForm}
          className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/50 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500/25"
        >
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          {t("emulatorProfiles.addProfileButton")}
        </button>
      </div>

      {/* Explicit Legal-Use & Non-Distribution Notice */}
      <div
        role="note"
        data-testid="emulator-legal-notice"
        className="space-y-1 rounded-sm border border-amber-500/35 bg-amber-500/10 p-3 text-xs text-amber-100"
      >
        <p className="flex items-center gap-1.5 font-semibold text-amber-300">
          <ShieldAlert className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          {t("emulatorProfiles.legalNoticeTitle")}
        </p>
        <p className="leading-relaxed text-amber-100/90">{t("emulatorProfiles.legalNoticeBody")}</p>
      </div>

      {profiles.length === 0 && !formOpen && (
        <p className="text-xs text-zinc-400">{t("emulatorProfiles.emptyList")}</p>
      )}

      {profiles.length > 0 && (
        <div className="space-y-2.5">
          {profiles.map((profile) => {
            const presetMeta = safePresets.find((p) => p.id === profile.preset);
            const unsupportedHost =
              presetMeta != null && !presetMeta.supportedHostPlatforms.includes(hostPlatform);
            return (
              <div
                key={profile.id}
                data-testid={`emulator-profile-card-${profile.id}`}
                className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-semibold text-white">{profile.name}</span>
                    <span className="rounded-sm border border-amber-500/35 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[10px] uppercase text-amber-300">
                      {profile.platformLabel}
                    </span>
                    {presetMeta?.requiresUserFirmware && (
                      <span className="rounded-sm border border-sky-400/35 bg-sky-500/10 px-1.5 py-0.5 font-mono text-[10px] text-sky-200">
                        {t("emulatorProfiles.firmwareBadge")}
                      </span>
                    )}
                    {unsupportedHost && (
                      <span className="rounded-sm border border-rose-500/40 bg-rose-500/10 px-1.5 py-0.5 font-mono text-[10px] text-rose-300">
                        {t("emulatorProfiles.unsupportedOsBadge")}
                      </span>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5">
                    <label className="inline-flex items-center gap-1 text-[11px] text-zinc-300">
                      <input
                        type="checkbox"
                        checked={profile.enabled}
                        disabled={busy}
                        onChange={() => void handleToggleProfileEnabled(profile)}
                        className="accent-amber-500"
                      />
                      {t("emulatorProfiles.enabledLabel")}
                    </label>
                    <button
                      type="button"
                      disabled={previewBusy}
                      onClick={() => void handleTestScan(profile)}
                      className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-2 py-1 text-[11px] font-medium text-emerald-300 hover:bg-emerald-500/20"
                    >
                      <PlayCircle className="h-3 w-3" aria-hidden="true" />
                      {t("emulatorProfiles.testScanButton")}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => openEditProfileForm(profile)}
                      className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1 text-[11px] text-zinc-200 hover:border-amber-400"
                    >
                      <Pencil className="h-3 w-3" aria-hidden="true" />
                      {t("emulatorProfiles.editButton")}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleDeleteProfile(profile.id)}
                      className="inline-flex items-center gap-1 rounded-sm border border-rose-500/35 bg-rose-500/10 px-2 py-1 text-[11px] text-rose-300 hover:bg-rose-500/20"
                    >
                      <Trash2 className="h-3 w-3" aria-hidden="true" />
                      {t("emulatorProfiles.deleteButton")}
                    </button>
                  </div>
                </div>

                <div className="space-y-0.5 font-mono text-[11px] text-zinc-400">
                  <p className="break-all">
                    {t("emulatorProfiles.executableSummary", { path: profile.executablePath })}
                  </p>
                  <p>
                    {t("emulatorProfiles.foldersSummary", {
                      count: profile.romFolders.length,
                      extensions: profile.fileExtensions.join(", ") || "folder",
                    })}
                  </p>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {formOpen && (
        <form
          onSubmit={(e) => void handleSaveProfile(e)}
          className="space-y-3 rounded-sm border border-amber-500/30 bg-[color:var(--surface-base)] p-4 text-xs"
        >
          <h3 className="font-semibold text-white">
            {editingId
              ? t("emulatorProfiles.editFormTitle")
              : t("emulatorProfiles.createFormTitle")}
          </h3>

          <div className="grid gap-3 @xl:grid-cols-2">
            <label className="block space-y-1 text-zinc-300">
              <span>{t("emulatorProfiles.presetLabel")}</span>
              <select
                aria-label={t("emulatorProfiles.presetLabel")}
                value={presetId}
                onChange={(e) => applyPresetDefaults(e.target.value as EmulatorPresetId)}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 text-xs text-white"
              >
                {safePresets.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.defaultPlatformLabel})
                  </option>
                ))}
              </select>
            </label>

            <label className="block space-y-1 text-zinc-300">
              <span>{t("emulatorProfiles.nameLabel")}</span>
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 text-xs text-white"
              />
            </label>
          </div>

          {presetUnsupportedOnHost && (
            <p
              role="alert"
              className="flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 p-2 text-rose-200"
            >
              <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              {t("emulatorProfiles.presetUnsupportedOnOsWarning", {
                preset: activePreset?.name ?? presetId,
                os: hostPlatform,
              })}
            </p>
          )}

          {activePreset?.requiresUserFirmware && (
            <p className="rounded-sm border border-sky-500/30 bg-sky-500/10 p-2 text-sky-200">
              {t("emulatorProfiles.presetFirmwareNote", { preset: activePreset.name })}
            </p>
          )}

          <label className="block space-y-1 text-zinc-300">
            <span>{t("emulatorProfiles.platformLabelField")}</span>
            <input
              required
              value={platformLabel}
              onChange={(e) => setPlatformLabel(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 text-xs text-white"
            />
          </label>

          <div className="space-y-1 text-zinc-300">
            <label className="block space-y-1">
              <span>{t("emulatorProfiles.executableLabel")}</span>
              <div className="flex flex-col gap-2 @md:flex-row">
                <input
                  required
                  value={executablePath}
                  onChange={(e) => setExecutablePath(e.target.value)}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 font-mono text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => {
                    void pickEmulatorExecutable(executablePath || null).then((picked) => {
                      if (picked) setExecutablePath(picked);
                    });
                  }}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-2 text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  {t("emulatorProfiles.browseButton")}
                </button>
              </div>
            </label>
          </div>

          {(activePreset?.requiresCore || launchArgsText.includes("{core}") || corePath) && (
            <div className="space-y-1 text-zinc-300">
              <label className="block space-y-1">
                <span>{t("emulatorProfiles.corePathLabel")}</span>
                <div className="flex flex-col gap-2 @md:flex-row">
                  <input
                    required={Boolean(activePreset?.requiresCore || launchArgsText.includes("{core}"))}
                    value={corePath}
                    onChange={(e) => setCorePath(e.target.value)}
                    className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 font-mono text-xs text-white"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      void pickEmulatorCore(corePath || executablePath || null).then((picked) => {
                        if (picked) setCorePath(picked);
                      });
                    }}
                    className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-2 text-zinc-200 hover:border-amber-400"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    {t("emulatorProfiles.browseButton")}
                  </button>
                </div>
              </label>
            </div>
          )}

          <div className="space-y-1 text-zinc-300">
            <label className="block space-y-1">
              <span>{t("emulatorProfiles.workingDirLabel")}</span>
              <div className="flex flex-col gap-2 @md:flex-row">
                <input
                  value={workingDir}
                  onChange={(e) => setWorkingDir(e.target.value)}
                  placeholder={t("emulatorProfiles.workingDirPlaceholder")}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 font-mono text-xs text-white placeholder:text-zinc-500"
                />
                <button
                  type="button"
                  onClick={() => {
                    void pickArchiveOutputDir(workingDir || null).then((picked) => {
                      if (picked) setWorkingDir(picked);
                    });
                  }}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-2 text-zinc-200 hover:border-amber-400"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  {t("emulatorProfiles.browseButton")}
                </button>
              </div>
            </label>
          </div>

          <div className="space-y-2 text-zinc-300">
            <div className="flex items-center justify-between gap-2">
              <span>{t("emulatorProfiles.romFoldersLabel")}</span>
              <button
                type="button"
                onClick={() => void handleAddRomFolder()}
                className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[11px] text-amber-200 hover:bg-amber-500/20"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("emulatorProfiles.addRomFolderButton")}
              </button>
            </div>
            {romFolders.length === 0 ? (
              <p className="text-[11px] text-zinc-500">{t("emulatorProfiles.noRomFolders")}</p>
            ) : (
              <div className="space-y-1">
                {romFolders.map((folder) => (
                  <div
                    key={folder}
                    className="flex items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-1.5 font-mono text-[11px]"
                  >
                    <span className="break-all text-zinc-200">{folder}</span>
                    <button
                      type="button"
                      onClick={() => setRomFolders(romFolders.filter((f) => f !== folder))}
                      className="text-rose-300 hover:text-rose-200"
                    >
                      {t("emulatorProfiles.removeFolderButton")}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="grid gap-3 @xl:grid-cols-2">
            <label className="block space-y-1 text-zinc-300">
              <span>{t("emulatorProfiles.extensionsLabel")}</span>
              <input
                value={extensionsText}
                onChange={(e) => setExtensionsText(e.target.value)}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-2 font-mono text-xs text-white"
              />
            </label>

            <label className="flex items-center gap-2 pt-5 text-zinc-200">
              <input
                type="checkbox"
                checked={recursiveScan}
                onChange={(e) => setRecursiveScan(e.target.checked)}
                className="accent-amber-500"
              />
              <span>{t("emulatorProfiles.recursiveScanLabel")}</span>
            </label>
          </div>

          <label className="block space-y-1 text-zinc-300">
            <span>{t("emulatorProfiles.launchArgsLabel")}</span>
            <textarea
              rows={3}
              value={launchArgsText}
              onChange={(e) => setLaunchArgsText(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2 font-mono text-xs text-white"
            />
            <span className="block text-[11px] text-zinc-500">
              {t("emulatorProfiles.launchArgsHint")}
            </span>
          </label>

          <div className="flex flex-wrap items-center gap-2 pt-1">
            <button
              type="submit"
              disabled={busy}
              className="rounded-sm bg-amber-500 px-3 py-1.5 font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              {t("emulatorProfiles.saveProfileButton")}
            </button>
            <button
              type="button"
              disabled={previewBusy}
              onClick={() => void handleTestScan(buildDraftProfile())}
              className="rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-1.5 font-medium text-emerald-300 hover:bg-emerald-500/20"
            >
              {t("emulatorProfiles.previewDiscoveryButton")}
            </button>
            <button
              type="button"
              onClick={() => {
                setFormOpen(false);
                setEditingId(null);
                setError(null);
              }}
              className="rounded-sm border border-white/15 px-3 py-1.5 text-zinc-300 hover:text-white"
            >
              {t("emulatorProfiles.cancelButton")}
            </button>
          </div>
        </form>
      )}

      {preview && (
        <div
          data-testid="emulator-scan-preview"
          className="space-y-2 rounded-sm border border-emerald-500/35 bg-emerald-500/10 p-3 text-xs text-emerald-100"
        >
          <p className="flex items-center gap-1.5 font-semibold text-emerald-300">
            <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            {t("emulatorProfiles.previewResultTitle", { count: preview.discoveredCount })}
          </p>
          <p className="font-mono text-[11px] text-zinc-200">
            {t("emulatorProfiles.previewStatusLine", {
              executable: preview.executableExists
                ? t("emulatorProfiles.statusOk")
                : t("emulatorProfiles.statusMissing"),
              platform: preview.platformSupported
                ? t("emulatorProfiles.statusOk")
                : t("emulatorProfiles.statusUnsupported"),
            })}
          </p>
          {preview.sampleTitles.length > 0 && (
            <p className="text-[11px] text-zinc-200">
              {t("emulatorProfiles.previewSamples", {
                titles: preview.sampleTitles.join(", "),
              })}
            </p>
          )}
          {preview.warnings.length > 0 && (
            <ul className="list-disc space-y-0.5 pl-4 text-[11px] text-amber-200">
              {preview.warnings.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
          )}
        </div>
      )}

      {error && (
        <p role="alert" className="text-xs text-rose-400">
          {error}
        </p>
      )}
    </section>
  );
}
