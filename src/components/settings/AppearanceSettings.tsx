import { Check, Download, Palette, RotateCcw, Trash2, Upload } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  exportTheme,
  pickThemeImport,
  saveSettings,
  uninstallThemePackage,
  type AppearanceSettings as AppearanceValue,
  type AppSettings,
  type ThemeDensity,
  type ThemeImportPreview,
  type ThemeMotion,
  type ThemeRadius,
  type ThemeTextScale,
  type ThemeUiScale,
} from "../../types/ipc";
import {
  addCustomTheme,
  effectiveTarget,
  listThemeOptions,
  normalizeAppearance,
  removeCustomTheme,
  resetAppearance,
  setConsoleFollowsDesktop,
  updateSelection,
  type AppearanceTarget,
} from "../../theme/appearanceState";
import { ACCENT_OPTIONS, PALETTES, resolveTheme } from "../../theme/presets";
import { ThemePackageSection } from "./ThemePackageSection";

const DENSITIES: ThemeDensity[] = ["compact", "normal", "comfortable"];
const RADII: ThemeRadius[] = ["sharp", "normal", "round"];
const UI_SCALES: ThemeUiScale[] = ["small", "default", "large", "extra_large"];
const TEXT_SCALES: ThemeTextScale[] = ["small", "default", "large", "extra_large"];
const MOTIONS: ThemeMotion[] = ["full", "reduced", "off"];

interface AppearanceSettingsProps {
  settings: AppSettings;
  onSettingsSaved: (updated: AppSettings) => void;
}

function Segmented<T extends string>({
  label,
  options,
  value,
  labelFor,
  onChange,
}: {
  label: string;
  options: readonly T[];
  value: T;
  labelFor: (option: T) => string;
  onChange: (option: T) => void;
}) {
  return (
    <div className="space-y-1.5">
      <p className="text-xs font-medium text-zinc-300">{label}</p>
      <div role="radiogroup" aria-label={label} className="flex flex-wrap gap-1.5">
        {options.map((option) => (
          <button
            key={option}
            type="button"
            role="radio"
            aria-checked={value === option}
            onClick={() => onChange(option)}
            className={`rounded-sm px-3 py-1.5 text-xs font-medium ${
              value === option
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
            }`}
          >
            {labelFor(option)}
          </button>
        ))}
      </div>
    </div>
  );
}

export function AppearanceSettings({ settings, onSettingsSaved }: AppearanceSettingsProps) {
  const { t } = useTranslation();
  const appearance = normalizeAppearance(settings.appearance);
  const [target, setTarget] = useState<AppearanceTarget>("desktop");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [preview, setPreview] = useState<ThemeImportPreview | null>(null);

  const editing = effectiveTarget(appearance, target);
  const selection = appearance[editing];
  const options = listThemeOptions(appearance.customThemes);

  async function persist(next: AppearanceValue, message: string | null = null) {
    setBusy(true);
    setError(null);
    try {
      onSettingsSaved(await saveSettings({ ...settings, appearance: next }));
      setNotice(message);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function handleImport() {
    setError(null);
    setNotice(null);
    try {
      setPreview(await pickThemeImport());
    } catch (reason) {
      setError(String(reason));
    }
  }

  async function handleExport() {
    setError(null);
    setNotice(null);
    const resolved = resolveTheme(selection, appearance.customThemes);
    const option = options.find((candidate) => candidate.id === resolved.themeId);
    const name = option ? (option.builtin ? t(option.label) : option.label) : "ColdShelf";
    try {
      const path = await exportTheme(name, null, resolved.tokens);
      if (path) setNotice(t("appearance.exported", { path }));
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <section
      aria-labelledby="appearance-settings-title"
      className="@container space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
    >
      <div className="flex items-start gap-3">
        <Palette className="mt-0.5 h-4 w-4 text-amber-400" aria-hidden="true" />
        <div>
          <h3 id="appearance-settings-title" className="text-sm font-semibold text-white">
            {t("appearance.title")}
          </h3>
          <p className="text-xs text-zinc-400">{t("appearance.hint")}</p>
        </div>
      </div>

      <label className="flex items-start justify-between gap-4">
        <span className="text-xs text-zinc-300">{t("appearance.consoleFollowsDesktop")}</span>
        <input
          type="checkbox"
          role="switch"
          checked={appearance.consoleFollowsDesktop}
          disabled={busy}
          onChange={(event) => {
            const follows = event.target.checked;
            if (follows) setTarget("desktop");
            void persist(setConsoleFollowsDesktop(appearance, follows));
          }}
          className="mt-0.5 h-4 w-4 accent-amber-500 disabled:opacity-50"
        />
      </label>

      {!appearance.consoleFollowsDesktop && (
        <Segmented
          label={t("appearance.editing")}
          options={["desktop", "console"] as const}
          value={target}
          labelFor={(option) => t(`appearance.editTargets.${option}`)}
          onChange={setTarget}
        />
      )}

      <div className="space-y-1.5">
        <p className="text-xs font-medium text-zinc-300">{t("appearance.themes")}</p>
        <div role="radiogroup" aria-label={t("appearance.themes")} className="grid grid-cols-2 gap-2.5 @lg:grid-cols-3 @3xl:grid-cols-4">
          {options.map((option) => {
            const label = option.builtin ? t(option.label) : option.label;
            const selected = selection.themeId === option.id;
            return (
              <div key={option.id} className="relative">
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  disabled={busy}
                  onClick={() => void persist(updateSelection(appearance, editing, { themeId: option.id }))}
                  className={`flex w-full flex-col gap-2 rounded-sm border p-2 text-left ${
                    selected ? "border-amber-400" : "border-white/10 hover:border-white/25"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className="flex h-10 w-full items-end gap-1 rounded-sm p-1.5"
                    style={{ backgroundColor: option.swatch.base }}
                  >
                    <span className="h-full flex-1 rounded-sm" style={{ backgroundColor: option.swatch.panel }} />
                    <span className="h-3 w-3 rounded-full" style={{ backgroundColor: option.swatch.accent }} />
                    <span className="h-3 w-3 rounded-full" style={{ backgroundColor: option.swatch.text }} />
                  </span>
                  <span className="flex items-center gap-1 truncate text-xs text-zinc-200">
                    {selected && <Check className="h-3 w-3 shrink-0 text-amber-400" aria-hidden="true" />}
                    <span className="truncate">{label}</span>
                    {option.isPackage && (
                      <span className="ml-auto shrink-0 rounded-xs border border-amber-500/40 bg-amber-500/15 px-1 font-mono text-[9px] font-semibold uppercase text-amber-300">
                        PKG
                      </span>
                    )}
                  </span>
                </button>
                {!option.builtin && (
                  <button
                    type="button"
                    disabled={busy}
                    aria-label={t("appearance.delete", { name: label })}
                    onClick={() => {
                      if (option.isPackage) {
                        setBusy(true);
                        setError(null);
                        void uninstallThemePackage(option.id)
                          .then((saved) => {
                            onSettingsSaved(saved);
                            setNotice(t("appearance.deleted", { name: label }));
                          })
                          .catch((reason) => setError(String(reason)))
                          .finally(() => setBusy(false));
                      } else {
                        void persist(
                          removeCustomTheme(appearance, option.id),
                          t("appearance.deleted", { name: label }),
                        );
                      }
                    }}
                    className="absolute right-1 top-1 rounded-sm bg-black/60 p-1 text-zinc-300 hover:text-white"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </div>

      <div className="space-y-1.5">
        <p className="text-xs font-medium text-zinc-300">{t("appearance.accent")}</p>
        <div role="radiogroup" aria-label={t("appearance.accent")} className="flex flex-wrap gap-2">
          {ACCENT_OPTIONS.map((accent) => {
            const color =
              accent === "theme_default"
                ? resolveTheme({ ...selection, accent: "theme_default" }, appearance.customThemes).tokens.accent
                : PALETTES[accent][500];
            return (
              <button
                key={accent}
                type="button"
                role="radio"
                aria-checked={selection.accent === accent}
                aria-label={t(`appearance.accents.${accent}`)}
                title={t(`appearance.accents.${accent}`)}
                disabled={busy}
                onClick={() => void persist(updateSelection(appearance, editing, { accent }))}
                className={`flex h-7 w-7 items-center justify-center rounded-full border-2 ${
                  selection.accent === accent ? "border-white" : "border-transparent"
                }`}
                style={{ backgroundColor: color }}
              >
                {accent === "theme_default" && (
                  <span className="text-[9px] font-bold text-black/80" aria-hidden="true">A</span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      <div className="grid gap-4 @2xl:grid-cols-2">
        <Segmented
          label={t("appearance.density")}
          options={DENSITIES}
          value={selection.density}
          labelFor={(option) => t(`appearance.densities.${option}`)}
          onChange={(density) => void persist(updateSelection(appearance, editing, { density }))}
        />
        <Segmented
          label={t("appearance.radius")}
          options={RADII}
          value={selection.radius}
          labelFor={(option) => t(`appearance.radii.${option}`)}
          onChange={(radius) => void persist(updateSelection(appearance, editing, { radius }))}
        />
        <Segmented
          label={t("appearance.uiScale")}
          options={UI_SCALES}
          value={selection.uiScale}
          labelFor={(option) => t(`appearance.scales.${option}`)}
          onChange={(uiScale) => void persist(updateSelection(appearance, editing, { uiScale }))}
        />
        <Segmented
          label={t("appearance.textScale")}
          options={TEXT_SCALES}
          value={selection.textScale ?? "default"}
          labelFor={(option) => t(`appearance.scales.${option}`)}
          onChange={(textScale) => void persist(updateSelection(appearance, editing, { textScale }))}
        />
        <Segmented
          label={t("appearance.motion")}
          options={MOTIONS}
          value={selection.motion}
          labelFor={(option) => t(`appearance.motions.${option}`)}
          onChange={(motion) => void persist(updateSelection(appearance, editing, { motion }))}
        />
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleImport()}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 hover:border-amber-400 disabled:opacity-50"
        >
          <Upload className="h-3.5 w-3.5" aria-hidden="true" />
          {t("appearance.import")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleExport()}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 hover:border-amber-400 disabled:opacity-50"
        >
          <Download className="h-3.5 w-3.5" aria-hidden="true" />
          {t("appearance.export")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setTarget("desktop");
            void persist(resetAppearance(appearance));
          }}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 hover:border-amber-400 disabled:opacity-50"
        >
          <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
          {t("appearance.reset")}
        </button>
      </div>

      {preview && (
        <div
          role="dialog"
          aria-label={t("appearance.importPreviewTitle", { name: preview.theme.name })}
          className="space-y-3 rounded-sm border border-amber-500/40 bg-[color:var(--surface-plate)] p-3"
        >
          <div>
            <p className="text-sm font-semibold text-white">
              {t("appearance.importPreviewTitle", { name: preview.theme.name })}
            </p>
            {preview.theme.author && (
              <p className="text-xs text-zinc-400">{t("appearance.importBy", { author: preview.theme.author })}</p>
            )}
          </div>
          <div aria-hidden="true" className="flex h-8 gap-1">
            {Object.values(preview.theme.tokens).map((color, index) => (
              <span key={index} className="flex-1 rounded-sm border border-white/10" style={{ backgroundColor: color }} />
            ))}
          </div>
          <dl className="grid grid-cols-1 gap-x-4 gap-y-1 text-xs @md:grid-cols-2 @2xl:grid-cols-3">
            {(
              [
                ["text", preview.contrast.textOnSurface],
                ["muted", preview.contrast.mutedOnSurface],
                ["focus", preview.contrast.focusOnSurface],
                ["consoleFocus", preview.contrast.consoleFocusOnSurface],
                ["accent", preview.contrast.accentOnSurface],
              ] as const
            ).map(([key, ratio]) => (
              <div key={key} className="flex justify-between gap-2">
                <dt className="text-zinc-400">{t(`appearance.contrast.${key}`)}</dt>
                <dd className="font-mono text-zinc-200">{ratio.toFixed(2)}:1</dd>
              </div>
            ))}
          </dl>
          {preview.replacesExisting && (
            <p className="text-xs text-amber-300">{t("appearance.importReplaces")}</p>
          )}
          <div className="flex gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                const theme = preview.theme;
                setPreview(null);
                void persist(
                  addCustomTheme(appearance, theme, editing),
                  t("appearance.imported", { name: theme.name }),
                );
              }}
              className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              {t("appearance.importConfirm")}
            </button>
            <button
              type="button"
              onClick={() => setPreview(null)}
              className="rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-300 hover:text-white"
            >
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}

      <ThemePackageSection
        settings={settings}
        appearance={appearance}
        editingTarget={editing}
        busy={busy}
        onPersistAppearance={persist}
        onSettingsSaved={onSettingsSaved}
        onSetNotice={setNotice}
        onSetError={setError}
      />

      {notice && <p role="status" className="break-words text-xs text-emerald-300">{notice}</p>}
      {error && (
        <p role="alert" className="break-words text-xs text-amber-300">
          {t("common.errorPrefix")}: {error}
        </p>
      )}
    </section>
  );
}
