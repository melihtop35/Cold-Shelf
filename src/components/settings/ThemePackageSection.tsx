import {
  FileCode2,
  FolderPlus,
  KeyRound,
  Package,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  exportThemeSdkStarter,
  formatBytes,
  installThemePackage,
  pickThemePackageImport,
  removeTrustedThemeKey,
  type AppearanceSettings,
  type AppSettings,
  type ThemePackageImportPreview,
  type ThemePermissions,
  type ThemeTrustState,
} from "../../types/ipc";
import { setCodeThemesEnabled, setThemeSafeMode, type AppearanceTarget } from "../../theme/appearanceState";

interface ThemePackageSectionProps {
  settings: AppSettings;
  appearance: AppearanceSettings;
  editingTarget: AppearanceTarget;
  busy: boolean;
  onPersistAppearance: (next: AppearanceSettings, message?: string | null) => Promise<void>;
  onSettingsSaved: (updated: AppSettings) => void;
  onSetNotice: (message: string | null) => void;
  onSetError: (message: string | null) => void;
}

const PERMISSION_KEYS: Array<keyof ThemePermissions> = [
  "customCss",
  "customFonts",
  "customImages",
  "customVideo",
  "sandboxComponents",
];

function TrustBadge({ trustState, keyId }: { trustState: ThemeTrustState; keyId?: string | null }) {
  const { t } = useTranslation();
  if (trustState === "signed_trusted") {
    return (
      <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2 py-0.5 text-[11px] font-semibold text-emerald-200">
        <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
        {t("appearance.packages.trust.signed_trusted", { keyId: keyId ?? "" })}
      </span>
    );
  }
  if (trustState === "signed_untrusted_key") {
    return (
      <span className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
        <ShieldQuestion className="h-3.5 w-3.5" aria-hidden="true" />
        {t("appearance.packages.trust.signed_untrusted_key", { keyId: keyId ?? "" })}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1 rounded-sm border border-rose-500/40 bg-rose-500/15 px-2 py-0.5 text-[11px] font-semibold text-rose-200">
      <ShieldAlert className="h-3.5 w-3.5" aria-hidden="true" />
      {t("appearance.packages.trust.unsigned_integrity_only")}
    </span>
  );
}

/** Opt-in code-based theme package (`.cstheme` v2), Safe Mode, trust keys, and SDK starter controls. */
export function ThemePackageSection({
  appearance,
  editingTarget,
  busy,
  onPersistAppearance,
  onSettingsSaved,
  onSetNotice,
  onSetError,
}: ThemePackageSectionProps) {
  const { t } = useTranslation();
  const [pkgPreview, setPkgPreview] = useState<ThemePackageImportPreview | null>(null);
  const [installing, setInstalling] = useState(false);
  const [enableOnInstall, setEnableOnInstall] = useState(true);
  const [trustKeyOnInstall, setTrustKeyOnInstall] = useState(false);

  const isWorking = busy || installing;

  async function handlePickPackage() {
    onSetError(null);
    onSetNotice(null);
    try {
      const picked = await pickThemePackageImport();
      if (picked) {
        setEnableOnInstall(!appearance.codeThemesEnabled || true);
        setTrustKeyOnInstall(false);
        setPkgPreview(picked);
      }
    } catch (reason) {
      onSetError(String(reason));
    }
  }

  async function handleInstall() {
    if (!pkgPreview) return;
    setInstalling(true);
    onSetError(null);
    try {
      const saved = await installThemePackage(
        pkgPreview.sourcePath,
        enableOnInstall,
        trustKeyOnInstall && pkgPreview.trustState === "signed_untrusted_key",
        pkgPreview.theme.author ?? null,
        editingTarget,
      );
      onSettingsSaved(saved);
      onSetNotice(t("appearance.packages.installed", { name: pkgPreview.theme.name }));
      setPkgPreview(null);
    } catch (reason) {
      onSetError(String(reason));
    } finally {
      setInstalling(false);
    }
  }

  async function handleCreateStarter() {
    onSetError(null);
    onSetNotice(null);
    try {
      const dest = await exportThemeSdkStarter("My ColdShelf Theme", null, true);
      if (dest) {
        onSetNotice(t("appearance.packages.starterCreated", { path: dest }));
      }
    } catch (reason) {
      onSetError(String(reason));
    }
  }

  async function handleRemoveTrustedKey(keyId: string) {
    onSetError(null);
    try {
      const saved = await removeTrustedThemeKey(keyId);
      onSettingsSaved(saved);
      onSetNotice(t("appearance.packages.keyRemoved", { keyId }));
    } catch (reason) {
      onSetError(String(reason));
    }
  }

  return (
    <div
      data-coldshelf-protected="true"
      className="space-y-4 border-t border-white/[0.08] pt-4"
    >
      <div className="flex items-start gap-2.5">
        <Package className="mt-0.5 h-4 w-4 text-amber-400" aria-hidden="true" />
        <div>
          <h4 className="text-xs font-semibold text-white">
            {t("appearance.packages.title")}
          </h4>
          <p className="text-xs text-zinc-400">{t("appearance.packages.hint")}</p>
        </div>
      </div>

      <div className="space-y-2.5 rounded-sm border border-white/[0.08] bg-[color:var(--surface-plate)] p-3">
        <label className="flex items-start justify-between gap-4">
          <span>
            <span className="block text-xs font-medium text-zinc-200">
              {t("appearance.packages.enableCodeThemes")}
            </span>
            <span className="block text-[11px] text-zinc-400">
              {t("appearance.packages.enableCodeThemesHint")}
            </span>
          </span>
          <input
            type="checkbox"
            role="switch"
            checked={appearance.codeThemesEnabled}
            disabled={isWorking}
            onChange={(event) =>
              void onPersistAppearance(setCodeThemesEnabled(appearance, event.target.checked))
            }
            className="mt-0.5 h-4 w-4 shrink-0 accent-amber-500 disabled:opacity-50"
          />
        </label>

        <label className="flex items-start justify-between gap-4 border-t border-white/[0.06] pt-2.5">
          <span>
            <span className="block text-xs font-medium text-zinc-200">
              {t("appearance.packages.safeMode")}
            </span>
            <span className="block text-[11px] text-zinc-400">
              {t("appearance.packages.safeModeHint")}
            </span>
          </span>
          <input
            type="checkbox"
            role="switch"
            checked={appearance.themeSafeMode}
            disabled={isWorking}
            onChange={(event) =>
              void onPersistAppearance(setThemeSafeMode(appearance, event.target.checked))
            }
            className="mt-0.5 h-4 w-4 shrink-0 accent-amber-500 disabled:opacity-50"
          />
        </label>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={isWorking}
          onClick={() => void handlePickPackage()}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 hover:border-amber-400 disabled:opacity-50"
        >
          <FileCode2 className="h-3.5 w-3.5" aria-hidden="true" />
          {t("appearance.packages.importPackage")}
        </button>
        <button
          type="button"
          disabled={isWorking}
          onClick={() => void handleCreateStarter()}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 hover:border-amber-400 disabled:opacity-50"
        >
          <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
          {t("appearance.packages.createStarter")}
        </button>
      </div>

      {pkgPreview && (
        <div
          role="dialog"
          aria-label={t("appearance.packages.previewTitle", { name: pkgPreview.theme.name })}
          className="space-y-3 rounded-sm border border-amber-500/45 bg-[color:var(--surface-plate)] p-3.5"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <p className="text-sm font-semibold text-white">
                {t("appearance.packages.previewTitle", { name: pkgPreview.theme.name })}
              </p>
              <p className="text-xs text-zinc-400">
                {t("appearance.packages.previewMeta", {
                  version: pkgPreview.theme.package?.version ?? "1.0.0",
                  size: formatBytes(pkgPreview.theme.package?.totalSizeBytes ?? 0),
                })}
                {pkgPreview.theme.author ? ` · ${t("appearance.importBy", { author: pkgPreview.theme.author })}` : ""}
              </p>
            </div>
            <TrustBadge trustState={pkgPreview.trustState} keyId={pkgPreview.signerKeyId} />
          </div>

          {pkgPreview.theme.package?.permissions && (
            <div className="space-y-1">
              <p className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
                {t("appearance.packages.permissionsTitle")}
              </p>
              <div className="flex flex-wrap gap-1.5">
                {PERMISSION_KEYS.filter((key) => pkgPreview.theme.package?.permissions[key]).map(
                  (key) => (
                    <span
                      key={key}
                      className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-0.5 text-[11px] text-zinc-200"
                    >
                      {t(`appearance.packages.permissions.${key}`)}
                    </span>
                  ),
                )}
              </div>
            </div>
          )}

          <p className="text-xs text-zinc-300">
            {t("appearance.packages.contentsSummary", {
              rules: pkgPreview.cssRuleCount,
              assets: pkgPreview.assets.length,
              components: pkgPreview.components.length,
            })}
          </p>

          {pkgPreview.components.length > 0 && (
            <ul className="space-y-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-2 text-[11px] text-zinc-300">
              {pkgPreview.components.map((comp) => (
                <li key={comp.id} className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-medium text-zinc-100">{comp.name}</span>
                  <span className="font-mono text-zinc-400">
                    {comp.mode} · {comp.slot}
                  </span>
                </li>
              ))}
            </ul>
          )}

          {pkgPreview.cssWarnings.length > 0 && (
            <ul className="space-y-0.5 rounded-sm border border-amber-500/30 bg-amber-500/10 p-2 text-[11px] text-amber-200">
              {pkgPreview.cssWarnings.map((warning, idx) => (
                <li key={idx}>{warning}</li>
              ))}
            </ul>
          )}

          <dl className="grid grid-cols-1 gap-x-4 gap-y-1 text-xs @md:grid-cols-2 @2xl:grid-cols-3">
            {(
              [
                ["text", pkgPreview.contrast.textOnSurface],
                ["muted", pkgPreview.contrast.mutedOnSurface],
                ["focus", pkgPreview.contrast.focusOnSurface],
                ["consoleFocus", pkgPreview.contrast.consoleFocusOnSurface],
                ["accent", pkgPreview.contrast.accentOnSurface],
              ] as const
            ).map(([key, ratio]) => (
              <div key={key} className="flex justify-between gap-2">
                <dt className="text-zinc-400">{t(`appearance.contrast.${key}`)}</dt>
                <dd className="font-mono text-zinc-200">{ratio.toFixed(2)}:1</dd>
              </div>
            ))}
          </dl>

          {pkgPreview.replacesExisting && (
            <p className="text-xs text-amber-300">{t("appearance.importReplaces")}</p>
          )}

          <div className="space-y-1.5">
            {pkgPreview.trustState === "signed_untrusted_key" && pkgPreview.signerKeyId && (
              <label className="flex items-center gap-2 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={trustKeyOnInstall}
                  onChange={(event) => setTrustKeyOnInstall(event.target.checked)}
                  className="h-3.5 w-3.5 accent-amber-500"
                />
                {t("appearance.packages.trustKeyCheckbox", { keyId: pkgPreview.signerKeyId })}
              </label>
            )}
            {!appearance.codeThemesEnabled && (
              <label className="flex items-center gap-2 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={enableOnInstall}
                  onChange={(event) => setEnableOnInstall(event.target.checked)}
                  className="h-3.5 w-3.5 accent-amber-500"
                />
                {t("appearance.packages.enableOnInstall")}
              </label>
            )}
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              disabled={installing}
              onClick={() => void handleInstall()}
              className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              {t("appearance.packages.installConfirm")}
            </button>
            <button
              type="button"
              disabled={installing}
              onClick={() => setPkgPreview(null)}
              className="rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300 hover:text-white"
            >
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}

      {appearance.trustedThemeKeys.length > 0 && (
        <div className="space-y-1.5">
          <p className="flex items-center gap-1.5 text-xs font-medium text-zinc-300">
            <KeyRound className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("appearance.packages.trustedKeysTitle")}
          </p>
          <ul className="space-y-1">
            {appearance.trustedThemeKeys.map((key) => (
              <li
                key={key.keyId}
                className="flex items-center justify-between gap-2 rounded-sm border border-white/[0.08] bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs"
              >
                <div className="min-w-0">
                  <span className="font-medium text-zinc-100">{key.label}</span>{" "}
                  <span className="font-mono text-[11px] text-zinc-400">{key.keyId}</span>
                </div>
                <button
                  type="button"
                  disabled={isWorking}
                  onClick={() => void handleRemoveTrustedKey(key.keyId)}
                  aria-label={t("appearance.packages.removeKey", { keyId: key.keyId })}
                  className="rounded-sm p-1 text-zinc-400 hover:text-white disabled:opacity-50"
                >
                  <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
