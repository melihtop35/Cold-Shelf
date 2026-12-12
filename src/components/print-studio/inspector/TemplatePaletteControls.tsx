import { useTranslation } from "react-i18next";
import {
  PHYSICAL_SPECS,
  type BoxArtDesign,
  type FrontCoverStyle,
  type MediaHolderKind,
  type PaletteMode,
  type SpineAlignment,
  type UsbConnectorKind,
} from "../../../types/ipc";
import {
  ALL_TEMPLATES,
  DESIGN_STYLE_PRESETS,
  defaultCasePlasticColor,
  presetPaletteForMode,
} from "../templates";

const CASE_COLOR_SWATCHES = [
  { hex: "#0b3d91", labelKey: "blurayBlue" },
  { hex: "#14161c", labelKey: "obsidianBlack" },
  { hex: "#15803d", labelKey: "xboxGreen" },
  { hex: "#b91c1c", labelKey: "crimsonRed" },
  { hex: "#d97706", labelKey: "amberGold" },
  { hex: "#cbd5e1", labelKey: "crystalClear" },
] as const;

interface TemplatePaletteControlsProps {
  design: BoxArtDesign;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
  onSelectPaletteMode: (mode: PaletteMode, customAccent?: string) => void;
}

const MEDIA_HOLDERS: readonly MediaHolderKind[] = [
  "optical_disc",
  "micro_sd",
  "full_sd",
  "modular_usb",
];

export function TemplatePaletteControls({
  design,
  onChangeDesign,
  onSelectPaletteMode,
}: TemplatePaletteControlsProps) {
  const { t } = useTranslation();
  const mh = PHYSICAL_SPECS.mediaHolder;
  const supportsMediaHolder =
    design.template === "bluray_case" ||
    design.template === "dvd_case" ||
    design.template === "cd_jewel" ||
    design.template === "papercraft_insert";
  const usbThicknessLimit =
    design.template === "cd_jewel" ? 6.1
      : design.template === "bluray_case" || design.template === "dvd_case" ? 10.1
        : mh.usbThicknessMaxMm;

  return (
    <>
      <label className="block space-y-1 text-xs text-zinc-300">
        <span className="font-semibold text-white">
          {t("views.print.sections.template")}
        </span>
        <select
          value={design.template}
          onChange={(e) => {
            const tpl = e.target.value as BoxArtDesign["template"];
            onChangeDesign({
              template: tpl,
              casePlasticColor: defaultCasePlasticColor(tpl),
            });
          }}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-2 text-xs text-white"
        >
          {ALL_TEMPLATES.map((tpl) => (
            <option key={tpl} value={tpl}>
              {t(`views.print.templates.${tpl}`)}
            </option>
          ))}
        </select>
      </label>

      {design.template === "game_card" && (
        <p className="text-xs leading-relaxed text-zinc-400">
          {t("views.print.cardAssembly")}
        </p>
      )}

      {design.template === "papercraft_insert" && (
        <p role="alert" className="text-xs leading-relaxed text-amber-300">
          {t("views.print.papercraftWarning")}
        </p>
      )}

      {(design.template === "game_card" || design.template === "papercraft_insert") && (
        <label className="block space-y-1 text-xs text-zinc-300">
          <span>{t("views.print.cardstockThickness", { thickness: design.cardstockThicknessMm.toFixed(2) })}</span>
          <input
            type="range"
            min={0.1}
            max={1}
            step={0.05}
            value={design.cardstockThicknessMm}
            onChange={(e) => onChangeDesign({ cardstockThicknessMm: Number(e.target.value) })}
            className="w-full accent-amber-500"
          />
        </label>
      )}

      {supportsMediaHolder && (
        <div className="space-y-2 border-t border-white/[0.06] pt-3">
          <div className="text-xs font-semibold text-white">
            {t("views.print.sections.mediaHolder")}
          </div>
          <div className="grid grid-cols-2 gap-1.5">
            {MEDIA_HOLDERS.map((holder) => (
              <button
                key={holder}
                type="button"
                aria-pressed={design.mediaHolder === holder}
                onClick={() => onChangeDesign({ mediaHolder: holder })}
                className={`rounded-sm border px-2 py-1.5 text-left text-[10px] font-semibold transition-colors ${
                  design.mediaHolder === holder
                    ? "border-amber-400 bg-amber-500 text-zinc-950"
                    : "border-white/10 bg-[color:var(--surface-base)] text-zinc-300 hover:border-amber-400"
                }`}
              >
                {t(`views.print.mediaHolders.${holder}`)}
              </button>
            ))}
          </div>

          {design.mediaHolder === "micro_sd" && (
            <label className="flex items-center gap-2 text-[11px] text-zinc-300">
              <input
                type="checkbox"
                checked={design.microSdBackupSlot}
                onChange={(e) =>
                  onChangeDesign({ microSdBackupSlot: e.target.checked })
                }
                className="accent-amber-500"
              />
              <span>{t("views.print.fields.microSdBackupSlot")}</span>
            </label>
          )}

          {design.mediaHolder === "modular_usb" && (
            <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="text-zinc-300">
                  {t("views.print.fields.usbConnector")}
                </span>
                <div className="inline-flex rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-0.5">
                  {(["usb_a", "usb_c"] as const).map((conn: UsbConnectorKind) => (
                    <button
                      key={conn}
                      type="button"
                      aria-pressed={design.usbCradle.connector === conn}
                      onClick={() =>
                        onChangeDesign({
                          usbCradle: { ...design.usbCradle, connector: conn },
                        })
                      }
                      className={`rounded-sm px-2 py-0.5 font-mono text-[10px] font-bold ${
                        design.usbCradle.connector === conn
                          ? "bg-amber-500 text-zinc-950"
                          : "text-zinc-300 hover:text-white"
                      }`}
                    >
                      {t(`views.print.usbConnectors.${conn}`)}
                    </button>
                  ))}
                </div>
              </div>

              {(
                [
                  [
                    "bodyWidthMm",
                    "usbBodyWidth",
                    mh.usbWidthMinMm,
                    mh.usbWidthMaxMm,
                  ],
                  [
                    "bodyThicknessMm",
                    "usbBodyThickness",
                    mh.usbThicknessMinMm,
                    usbThicknessLimit,
                  ],
                  [
                    "bodyLengthMm",
                    "usbBodyLength",
                    mh.usbLengthMinMm,
                    mh.usbLengthMaxMm,
                  ],
                ] as const
              ).map(([prop, labelKey, minVal, maxVal]) => (
                <label
                  key={prop}
                  className="block space-y-0.5 text-[11px] text-zinc-400"
                >
                  <div className="flex items-center justify-between font-mono">
                    <span>{t(`views.print.fields.${labelKey}`)}</span>
                    <span className="text-amber-300">
                      {design.usbCradle[prop]} mm
                    </span>
                  </div>
                  <input
                    type="range"
                    aria-label={t(`views.print.fields.${labelKey}`)}
                    min={minVal}
                    max={maxVal}
                    step={prop === "bodyThicknessMm" ? 0.1 : 0.5}
                    value={Math.min(design.usbCradle[prop], maxVal)}
                    onChange={(e) =>
                      onChangeDesign(
                        {
                          usbCradle: {
                            ...design.usbCradle,
                            [prop]: Number(e.target.value),
                          },
                        },
                        false,
                      )
                    }
                    className="w-full accent-amber-500"
                  />
                </label>
              ))}
              {design.usbCradle.bodyThicknessMm > usbThicknessLimit && (
                <div role="alert" className="text-[11px] text-amber-300">
                  <p>{t("views.print.usbThicknessLimit", { max: usbThicknessLimit })}</p>
                  <button
                    type="button"
                    className="mt-1 underline"
                    onClick={() => onChangeDesign({
                      usbCradle: { ...design.usbCradle, bodyThicknessMm: usbThicknessLimit },
                    })}
                  >
                    {t("views.print.usbThicknessApplyLimit")}
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {/* 1-Click Style Presets */}
      <div className="space-y-1.5 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.stylePresets")}
        </div>
        <div className="grid grid-cols-2 gap-1.5">
          {DESIGN_STYLE_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              onClick={() => onChangeDesign(preset.patch)}
              className="flex items-center gap-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-left text-[10px] font-medium text-zinc-200 hover:border-amber-400"
            >
              <span
                className="h-3 w-3 shrink-0 rounded-xs border border-white/20"
                style={{ backgroundColor: preset.patch.palette?.accent ?? "#F59E0B" }}
              />
              <span className="truncate">
                {t(`views.print.presets.${preset.id}`)}
              </span>
            </button>
          ))}
        </div>
      </div>

      {/* Adaptive Palette */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.palette")}
        </div>
        <select
          value={design.paletteMode}
          onChange={(e) => onSelectPaletteMode(e.target.value as PaletteMode)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
        >
          {(
            ["auto_artwork", "tactile_obsidian", "archival_paper", "custom"] as PaletteMode[]
          ).map((m) => (
            <option key={m} value={m}>
              {t(`views.print.paletteModes.${m}`)}
            </option>
          ))}
        </select>
        <div className="grid grid-cols-3 gap-2 text-[10px] text-zinc-400">
          {(
            [
              ["surface", "surface"],
              ["accent", "accent"],
              ["textPrimary", "text"],
            ] as const
          ).map(([key, labelKey]) => (
            <label
              key={key}
              className="flex flex-col items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-1.5"
            >
              <input
                type="color"
                value={design.palette[key]}
                onChange={(e) => {
                  const val = e.target.value;
                  const p = presetPaletteForMode(design.paletteMode, val);
                  onChangeDesign({
                    paletteMode: "custom",
                    palette: {
                      ...design.palette,
                      [key]: val,
                      ...(key === "accent"
                        ? { badgeBg: val, badgeText: p.badgeText }
                        : {}),
                    },
                  });
                }}
                className="h-5 w-full cursor-pointer rounded-xs border-0 bg-transparent"
              />
              <span>{t(`views.print.paletteSwatches.${labelKey}`)}</span>
            </label>
          ))}
        </div>
      </div>

      {/* Physical Case Material & Finish */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.physicalMaterial")}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {CASE_COLOR_SWATCHES.map((sw) => (
            <button
              key={sw.hex}
              type="button"
              onClick={() => onChangeDesign({ casePlasticColor: sw.hex })}
              title={t(`views.print.caseColors.${sw.labelKey}`)}
              className={`h-6 w-6 rounded-sm border ${
                design.casePlasticColor.toLowerCase() === sw.hex
                  ? "border-amber-400 ring-1 ring-amber-400"
                  : "border-white/20"
              }`}
              style={{ backgroundColor: sw.hex }}
            />
          ))}
          <input
            type="color"
            value={design.casePlasticColor}
            onChange={(e) => onChangeDesign({ casePlasticColor: e.target.value })}
            className="h-6 w-9 cursor-pointer rounded-sm border border-white/15 bg-transparent"
          />
        </div>

        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.finishStyle")}</span>
            <select
              value={design.finishStyle}
              onChange={(e) => onChangeDesign({ finishStyle: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              {(["glossy", "matte", "metallic", "holographic"] as const).map((fs) => (
                <option key={fs} value={fs}>
                  {t(`views.print.finishes.${fs}`)}
                </option>
              ))}
            </select>
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.fontFamily")}</span>
            <select
              value={design.fontFamily}
              onChange={(e) => onChangeDesign({ fontFamily: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              {(["sans", "mono", "serif", "display"] as const).map((ff) => (
                <option key={ff} value={ff}>
                  {t(`views.print.fonts.${ff}`)}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>

      {/* Layout, Overlay & Frames */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.frontCover")}
        </div>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.frontStyle")}</span>
            <select
              value={design.frontStyle}
              onChange={(e) =>
                onChangeDesign({ frontStyle: e.target.value as FrontCoverStyle })
              }
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              <option value="full_bleed">
                {t("views.print.frontStyles.full_bleed")}
              </option>
              <option value="header_band">
                {t("views.print.frontStyles.header_band")}
              </option>
            </select>
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.overlayStyle")}</span>
            <select
              value={design.frontOverlayStyle}
              onChange={(e) =>
                onChangeDesign({ frontOverlayStyle: e.target.value })
              }
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              {(["gradient", "solid_bar", "minimal", "none"] as const).map((ov) => (
                <option key={ov} value={ov}>
                  {t(`views.print.overlays.${ov}`)}
                </option>
              ))}
            </select>
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>
            {t("views.print.fields.overlayOpacity", {
              val: Math.round(design.frontOverlayOpacity * 100),
            })}
          </span>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round(design.frontOverlayOpacity * 100)}
            onChange={(e) =>
              onChangeDesign({ frontOverlayOpacity: Number(e.target.value) / 100 })
            }
            className="w-full accent-amber-500"
          />
        </label>

        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.borderFrame")}</span>
            <select
              value={design.borderFrame}
              onChange={(e) => onChangeDesign({ borderFrame: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              {(["none", "thin", "double", "retro_corner"] as const).map((bf) => (
                <option key={bf} value={bf}>
                  {t(`views.print.frames.${bf}`)}
                </option>
              ))}
            </select>
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.backPattern")}</span>
            <select
              value={design.backPattern}
              onChange={(e) => onChangeDesign({ backPattern: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
            >
              {(["none", "grid", "scanlines", "dots"] as const).map((bp) => (
                <option key={bp} value={bp}>
                  {t(`views.print.patterns.${bp}`)}
                </option>
              ))}
            </select>
          </label>
        </div>

        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.sections.spine")}</span>
          <select
            value={design.spineAlignment}
            onChange={(e) =>
              onChangeDesign({ spineAlignment: e.target.value as SpineAlignment })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1.5 text-xs text-white"
          >
            <option value="center">
              {t("views.print.spineAlignments.center")}
            </option>
            <option value="top">{t("views.print.spineAlignments.top")}</option>
          </select>
        </label>
      </div>
    </>
  );
}
