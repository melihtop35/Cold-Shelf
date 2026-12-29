import { Palette } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { AppearanceSettings, ThemeTextScale, ThemeUiScale } from "../../types/ipc";
import {
  effectiveTarget,
  listThemeOptions,
  setConsoleFollowsDesktop,
  setThemeSafeMode,
  updateSelection,
} from "../../theme/appearanceState";

const UI_SCALES: readonly ThemeUiScale[] = ["small", "default", "large", "extra_large"];
const TEXT_SCALES: readonly ThemeTextScale[] = ["small", "default", "large", "extra_large"];

function ConsoleScaleRow<T extends string>({
  label,
  options,
  value,
  labelFor,
  onSelect,
}: {
  label: string;
  options: readonly T[];
  value: T;
  labelFor: (option: T) => string;
  onSelect: (option: T) => void;
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
      <span className="text-sm font-semibold text-white">{label}</span>
      <div role="radiogroup" aria-label={label} className="flex flex-wrap gap-1.5">
        {options.map((option) => (
          <button
            key={option}
            type="button"
            role="radio"
            aria-checked={value === option}
            onClick={() => onSelect(option)}
            className={`rounded-sm px-3 py-1.5 text-xs font-bold uppercase ${
              value === option
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#151822] text-zinc-300 hover:text-white"
            }`}
          >
            {labelFor(option)}
          </button>
        ))}
      </div>
    </div>
  );
}

interface ConsoleThemeSectionProps {
  appearance: AppearanceSettings;
  onChange: (appearance: AppearanceSettings) => void;
}

/** Controller-friendly theme picker; edits the console theme once it is independent. */
export function ConsoleThemeSection({ appearance, onChange }: ConsoleThemeSectionProps) {
  const { t } = useTranslation();
  const editing = effectiveTarget(appearance, "console");
  const selection = appearance[editing];
  const options = listThemeOptions(appearance.customThemes);

  return (
    <section
      aria-labelledby="console-theme-title"
      className="space-y-3 rounded-md border border-white/[0.08] bg-[#0E1017]/95 p-5"
    >
      <h3
        id="console-theme-title"
        className="flex items-center gap-2 font-mono text-xs font-bold uppercase tracking-wider text-amber-400"
      >
        <Palette className="h-4 w-4" aria-hidden="true" />
        {t("appearance.title")}
      </h3>

      <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
        <span className="text-sm font-semibold text-white">{t("appearance.consoleFollowsDesktop")}</span>
        <button
          type="button"
          role="switch"
          aria-checked={appearance.consoleFollowsDesktop}
          onClick={() => onChange(setConsoleFollowsDesktop(appearance, !appearance.consoleFollowsDesktop))}
          className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase ${
            appearance.consoleFollowsDesktop
              ? "bg-emerald-500 text-zinc-950"
              : "border border-white/15 bg-[#151822] text-zinc-300"
          }`}
        >
          {appearance.consoleFollowsDesktop ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
        </button>
      </div>

      <div role="radiogroup" aria-label={t("appearance.themes")} className="grid grid-cols-2 gap-2 sm:grid-cols-3">
        {options.map((option) => {
          const selected = selection.themeId === option.id;
          return (
            <button
              key={option.id}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => onChange(updateSelection(appearance, editing, { themeId: option.id }))}
              className={`console-chamfer-sm flex items-center gap-3 border px-3 py-2.5 text-left ${
                selected ? "border-amber-400 bg-amber-500/10" : "border-white/10 hover:border-white/30"
              }`}
            >
              <span
                aria-hidden="true"
                className="flex h-8 w-10 shrink-0 items-center justify-center gap-0.5 rounded-sm"
                style={{ backgroundColor: option.swatch.base }}
              >
                <span className="h-3 w-3 rounded-full" style={{ backgroundColor: option.swatch.accent }} />
                <span className="h-3 w-3 rounded-full" style={{ backgroundColor: option.swatch.text }} />
              </span>
              <span className="truncate text-sm font-semibold text-zinc-100">
                {option.builtin ? t(option.label) : option.label}
              </span>
            </button>
          );
        })}
      </div>

      <ConsoleScaleRow
        label={t("appearance.uiScale")}
        options={UI_SCALES}
        value={selection.uiScale}
        labelFor={(option) => t(`appearance.scales.${option}`)}
        onSelect={(uiScale) => onChange(updateSelection(appearance, editing, { uiScale }))}
      />
      <ConsoleScaleRow
        label={t("appearance.textScale")}
        options={TEXT_SCALES}
        value={selection.textScale ?? "default"}
        labelFor={(option) => t(`appearance.scales.${option}`)}
        onSelect={(textScale) => onChange(updateSelection(appearance, editing, { textScale }))}
      />

      {(appearance.codeThemesEnabled || appearance.themeSafeMode) && (
        <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
          <span className="text-sm font-semibold text-white">{t("appearance.packages.safeMode")}</span>
          <button
            type="button"
            role="switch"
            aria-checked={appearance.themeSafeMode}
            onClick={() => onChange(setThemeSafeMode(appearance, !appearance.themeSafeMode))}
            className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase ${
              appearance.themeSafeMode
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/15 bg-[#151822] text-zinc-300"
            }`}
          >
            {appearance.themeSafeMode ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
          </button>
        </div>
      )}
    </section>
  );
}
