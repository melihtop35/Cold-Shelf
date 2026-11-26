import { Wand2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import type {
  BoxArtDesign,
  FrontCoverStyle,
  PaletteMode,
  SpineAlignment,
} from "../../types/ipc";
import { ALL_TEMPLATES, presetPaletteForMode } from "./templates";

interface CustomizationInspectorProps {
  design: BoxArtDesign;
  onChangeDesign: (patch: Partial<BoxArtDesign>) => void;
  onSelectPaletteMode: (mode: PaletteMode, customAccent?: string) => void;
  onAutoDesignReset: () => void;
}

export function CustomizationInspector({
  design,
  onChangeDesign,
  onSelectPaletteMode,
  onAutoDesignReset,
}: CustomizationInspectorProps) {
  const { t } = useTranslation();

  return (
    <aside className="flex flex-col gap-4 rounded-md border border-white/[0.08] bg-[#111318] p-4 lg:max-h-[780px] lg:overflow-y-auto lg:overscroll-contain">
      <button
        type="button"
        onClick={onAutoDesignReset}
        className="inline-flex items-center justify-center gap-2 rounded-sm border border-amber-500/50 bg-amber-500/15 px-3 py-2 text-xs font-bold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
      >
        <Wand2 className="h-3.5 w-3.5" aria-hidden="true" />
        {t("views.print.autoDesignReset")}
      </button>

      {/* Template Selector */}
      <label className="space-y-1 text-xs text-zinc-300">
        <span className="font-semibold text-white">{t("views.print.sections.template")}</span>
        <select
          value={design.template}
          onChange={(e) => onChangeDesign({ template: e.target.value as BoxArtDesign["template"] })}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-2 text-xs text-white"
        >
          {ALL_TEMPLATES.map((tpl) => (
            <option key={tpl} value={tpl}>
              {t(`views.print.templates.${tpl}`)}
            </option>
          ))}
        </select>
      </label>

      {/* Adaptive Palette */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">{t("views.print.sections.palette")}</div>
        <select
          value={design.paletteMode}
          onChange={(e) => onSelectPaletteMode(e.target.value as PaletteMode)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
        >
          {(["auto_artwork", "tactile_obsidian", "archival_paper", "custom"] as PaletteMode[]).map(
            (m) => (
              <option key={m} value={m}>
                {t(`views.print.paletteModes.${m}`)}
              </option>
            ),
          )}
        </select>
        <div className="flex items-center justify-between gap-2 text-[11px] text-zinc-400">
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-3.5 w-3.5 rounded-sm border border-white/20"
              style={{ backgroundColor: design.palette.surface }}
            />
            {t("views.print.paletteSwatches.surface")}
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-3.5 w-3.5 rounded-sm border border-white/20"
              style={{ backgroundColor: design.palette.accent }}
            />
            {t("views.print.paletteSwatches.accent")}
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-3.5 w-3.5 rounded-sm border border-white/20"
              style={{ backgroundColor: design.palette.textPrimary }}
            />
            {t("views.print.paletteSwatches.text")}
          </span>
        </div>
        <label className="flex items-center justify-between gap-2 text-xs text-zinc-300">
          <span>{t("views.print.fields.customAccent")}</span>
          <input
            type="color"
            value={design.palette.accent}
            onChange={(e) => {
              const p = presetPaletteForMode(design.paletteMode, e.target.value);
              onChangeDesign({
                paletteMode: "custom",
                palette: {
                  ...design.palette,
                  accent: e.target.value,
                  badgeBg: e.target.value,
                  badgeText: p.badgeText,
                },
              });
            }}
            className="h-7 w-12 cursor-pointer rounded-sm border border-white/15 bg-transparent"
          />
        </label>
      </div>

      {/* Front Cover & Framing */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">{t("views.print.sections.frontCover")}</div>
        <select
          value={design.frontStyle}
          onChange={(e) => onChangeDesign({ frontStyle: e.target.value as FrontCoverStyle })}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
        >
          <option value="full_bleed">{t("views.print.frontStyles.full_bleed")}</option>
          <option value="header_band">{t("views.print.frontStyles.header_band")}</option>
        </select>
        <label className="block space-y-1 text-xs text-zinc-300">
          <span>{t("views.print.fields.coverZoom", { val: design.coverZoom.toFixed(2) })}</span>
          <input
            type="range"
            min={0.8}
            max={2.4}
            step={0.05}
            value={design.coverZoom}
            onChange={(e) => onChangeDesign({ coverZoom: Number(e.target.value) })}
            className="w-full accent-amber-500"
          />
        </label>
      </div>

      {/* Spine & Print Marks */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">{t("views.print.sections.spine")}</div>
        <select
          value={design.spineAlignment}
          onChange={(e) => onChangeDesign({ spineAlignment: e.target.value as SpineAlignment })}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
        >
          <option value="center">{t("views.print.spineAlignments.center")}</option>
          <option value="top">{t("views.print.spineAlignments.top")}</option>
        </select>
        <div className="grid grid-cols-1 gap-1.5 text-xs text-zinc-300">
          {(
            [
              ["spineTitleBold", "spineBold"],
              ["showCatalogNumber", "showCatalogNumber"],
              ["showStoreBadge", "showStoreBadge"],
              ["showHeroStrip", "showHeroStrip"],
              ["showDescription", "showDescription"],
              ["showSpecsTable", "showSpecsTable"],
              ["showQrCode", "showQrCode"],
              ["showBleedAndCropMarks", "showBleedAndCropMarks"],
              ["showFoldGuides", "showFoldGuides"],
              ["showCalibrationRuler", "showCalibrationRuler"],
            ] as const
          ).map(([propKey, i18nKey]) => (
            <label key={propKey} className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={design[propKey]}
                onChange={(e) => onChangeDesign({ [propKey]: e.target.checked })}
                className="accent-amber-500"
              />
              <span>{t(`views.print.toggles.${i18nKey}`)}</span>
            </label>
          ))}
        </div>
      </div>

      {/* Text Overrides */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.textOverrides")}
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.title")}</span>
          <input
            value={design.title}
            onChange={(e) => onChangeDesign({ title: e.target.value })}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.catalogNumber")}</span>
            <input
              value={design.catalogNumber}
              onChange={(e) => onChangeDesign({ catalogNumber: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.releaseYear")}</span>
            <input
              value={design.releaseYear ?? ""}
              onChange={(e) => onChangeDesign({ releaseYear: e.target.value || null })}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.developer")}</span>
          <input
            value={design.developer ?? ""}
            onChange={(e) => onChangeDesign({ developer: e.target.value || null })}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.genres")}</span>
          <input
            value={design.genres.join(", ")}
            onChange={(e) =>
              onChangeDesign({
                genres: e.target.value
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean),
              })
            }
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.description")}</span>
          <textarea
            rows={3}
            value={design.description ?? ""}
            onChange={(e) => onChangeDesign({ description: e.target.value || null })}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.buildVersion")}</span>
            <input
              value={design.buildVersion}
              onChange={(e) => onChangeDesign({ buildVersion: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.mediaLabel")}</span>
            <input
              value={design.mediaLabel ?? ""}
              onChange={(e) => onChangeDesign({ mediaLabel: e.target.value || null })}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.coverPath")}</span>
          <input
            value={design.coverImagePath ?? ""}
            onChange={(e) => onChangeDesign({ coverImagePath: e.target.value || null })}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-xs text-white"
          />
        </label>
      </div>
    </aside>
  );
}
