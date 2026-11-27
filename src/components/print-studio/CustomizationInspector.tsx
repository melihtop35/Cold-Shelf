import {
  Check,
  FlipHorizontal2,
  FlipVertical2,
  Image as ImageIcon,
  Layers,
  Link2,
  Palette,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Trash2,
  Type,
  Upload,
  Wand2,
} from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  BoxArtDesign,
  FrontCoverStyle,
  MediaAssetKind,
  MediaAssetOption,
  PaletteMode,
  SpineAlignment,
} from "../../types/ipc";
import {
  ALL_IMAGE_SLOTS,
  ALL_TEMPLATES,
  DEFAULT_IMAGE_TRANSFORM,
  DESIGN_STYLE_PRESETS,
  defaultCasePlasticColor,
  getSlotImagePath,
  getSlotTransform,
  patchSlotImagePath,
  patchSlotTransform,
  presetPaletteForMode,
  type ImageSlotId,
} from "./templates";

export type InspectorTab = "style" | "images" | "gallery" | "details";

interface CustomizationInspectorProps {
  design: BoxArtDesign;
  activeTab: InspectorTab;
  onChangeTab: (tab: InspectorTab) => void;
  activeSlot: ImageSlotId;
  onSelectSlot: (slot: ImageSlotId) => void;
  slotUrls: Partial<Record<ImageSlotId, string | null>>;
  galleryAssets: MediaAssetOption[];
  galleryLoading: boolean;
  onRefreshGallery: () => void;
  onPickGalleryAsset: (asset: MediaAssetOption, targetSlot: ImageSlotId) => void;
  onImportImageUrl: (url: string, targetSlot: ImageSlotId) => void;
  onUploadImageToSlot: (slot: ImageSlotId, file: File) => void;
  onApplyToDigitalShelf: (asset: MediaAssetOption, shelfSlot: "cover" | "hero" | "logo" | "icon") => void;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
  onSelectPaletteMode: (mode: PaletteMode, customAccent?: string) => void;
  onAutoDesignReset: () => void;
}

const CASE_COLOR_SWATCHES = [
  { hex: "#0b3d91", labelKey: "blurayBlue" },
  { hex: "#14161c", labelKey: "obsidianBlack" },
  { hex: "#15803d", labelKey: "xboxGreen" },
  { hex: "#b91c1c", labelKey: "crimsonRed" },
  { hex: "#d97706", labelKey: "amberGold" },
  { hex: "#cbd5e1", labelKey: "crystalClear" },
] as const;

export function CustomizationInspector({
  design,
  activeTab,
  onChangeTab,
  activeSlot,
  onSelectSlot,
  slotUrls,
  galleryAssets,
  galleryLoading,
  onRefreshGallery,
  onPickGalleryAsset,
  onImportImageUrl,
  onUploadImageToSlot,
  onApplyToDigitalShelf,
  onChangeDesign,
  onSelectPaletteMode,
  onAutoDesignReset,
}: CustomizationInspectorProps) {
  const { t } = useTranslation();
  const [galleryFilter, setGalleryFilter] = useState<"all" | MediaAssetKind>("all");
  const [urlInput, setUrlInput] = useState("");
  const fileUploadRef = useRef<HTMLInputElement | null>(null);

  const activeTransform = getSlotTransform(design, activeSlot);
  const activePath = getSlotImagePath(design, activeSlot);

  const filteredGallery = galleryAssets.filter((item) =>
    galleryFilter === "all" ? true : item.kind === galleryFilter,
  );

  return (
    <aside className="flex flex-col gap-3 rounded-md border border-white/[0.08] bg-[#111318] p-3.5 lg:max-h-[780px]">
      <button
        type="button"
        onClick={onAutoDesignReset}
        className="inline-flex items-center justify-center gap-2 rounded-sm border border-amber-500/50 bg-amber-500/15 px-3 py-2 text-xs font-bold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
      >
        <Wand2 className="h-3.5 w-3.5" aria-hidden="true" />
        {t("views.print.autoDesignReset")}
      </button>

      {/* 4-Tab Inspector Switcher */}
      <div className="grid grid-cols-4 gap-1 rounded-sm border border-white/[0.08] bg-[#090A0D] p-1">
        {(
          [
            ["style", Palette],
            ["images", ImageIcon],
            ["gallery", Sparkles],
            ["details", Type],
          ] as const
        ).map(([tabId, Icon]) => (
          <button
            key={tabId}
            type="button"
            onClick={() => onChangeTab(tabId)}
            className={`flex flex-col items-center justify-center gap-0.5 rounded-sm px-1.5 py-1.5 text-[10px] font-semibold transition-colors ${
              activeTab === tabId
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:text-white"
            }`}
          >
            <Icon className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="truncate">{t(`views.print.inspectorTabs.${tabId}`)}</span>
          </button>
        ))}
      </div>

      {/* Scrollable Tab Content */}
      <div className="flex-1 space-y-4 overflow-y-auto overscroll-contain pr-0.5">
        {activeTab === "style" && (
          <>
            <label className="block space-y-1 text-xs text-zinc-300">
              <span className="font-semibold text-white">{t("views.print.sections.template")}</span>
              <select
                value={design.template}
                onChange={(e) => {
                  const tpl = e.target.value as BoxArtDesign["template"];
                  onChangeDesign({
                    template: tpl,
                    casePlasticColor: defaultCasePlasticColor(tpl),
                  });
                }}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-2 text-xs text-white"
              >
                {ALL_TEMPLATES.map((tpl) => (
                  <option key={tpl} value={tpl}>
                    {t(`views.print.templates.${tpl}`)}
                  </option>
                ))}
              </select>
            </label>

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
                    className="flex items-center gap-1.5 rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-left text-[10px] font-medium text-zinc-200 hover:border-amber-400"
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
              <div className="grid grid-cols-3 gap-2 text-[10px] text-zinc-400">
                {(
                  [
                    ["surface", "surface"],
                    ["accent", "accent"],
                    ["textPrimary", "text"],
                  ] as const
                ).map(([key, labelKey]) => (
                  <label key={key} className="flex flex-col items-center gap-1 rounded-sm border border-white/10 bg-[#090A0D] p-1.5">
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
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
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
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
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
              <div className="text-xs font-semibold text-white">{t("views.print.sections.frontCover")}</div>
              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-1 text-[11px] text-zinc-400">
                  <span>{t("views.print.fields.frontStyle")}</span>
                  <select
                    value={design.frontStyle}
                    onChange={(e) => onChangeDesign({ frontStyle: e.target.value as FrontCoverStyle })}
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
                  >
                    <option value="full_bleed">{t("views.print.frontStyles.full_bleed")}</option>
                    <option value="header_band">{t("views.print.frontStyles.header_band")}</option>
                  </select>
                </label>
                <label className="space-y-1 text-[11px] text-zinc-400">
                  <span>{t("views.print.fields.overlayStyle")}</span>
                  <select
                    value={design.frontOverlayStyle}
                    onChange={(e) => onChangeDesign({ frontOverlayStyle: e.target.value })}
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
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
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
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
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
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
                  className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1.5 text-xs text-white"
                >
                  <option value="center">{t("views.print.spineAlignments.center")}</option>
                  <option value="top">{t("views.print.spineAlignments.top")}</option>
                </select>
              </label>
            </div>
          </>
        )}

        {activeTab === "images" && (
          <>
            <div className="space-y-1.5">
              <div className="text-xs font-semibold text-white">
                {t("views.print.sections.imageSlots")}
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                {ALL_IMAGE_SLOTS.map((slot) => {
                  const thumb = slotUrls[slot] ?? null;
                  const isSel = activeSlot === slot;
                  return (
                    <button
                      key={slot}
                      type="button"
                      onClick={() => onSelectSlot(slot)}
                      className={`flex flex-col items-center gap-1 rounded-sm border p-1.5 text-center transition-colors ${
                        isSel
                          ? "border-amber-400 bg-amber-500/15 text-white"
                          : "border-white/10 bg-[#090A0D] text-zinc-400 hover:border-white/25 hover:text-zinc-200"
                      }`}
                    >
                      <div className="flex h-11 w-full items-center justify-center overflow-hidden rounded-xs bg-[#181B22]">
                        {thumb ? (
                          <img src={thumb} alt="" className="h-full w-full object-cover" />
                        ) : (
                          <ImageIcon className="h-4 w-4 text-zinc-600" aria-hidden="true" />
                        )}
                      </div>
                      <span className="w-full truncate font-mono text-[9px]">
                        {t(`views.print.slots.${slot}`)}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Active Slot Source Actions */}
            <div className="space-y-2 border-t border-white/[0.06] pt-3">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-amber-300">
                  {t(`views.print.slots.${activeSlot}`)}
                </span>
                {activePath && (
                  <button
                    type="button"
                    onClick={() => onChangeDesign(patchSlotImagePath(design, activeSlot, null))}
                    className="inline-flex items-center gap-1 text-[10px] text-rose-300 hover:text-rose-200"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                    {t("views.print.slotBar.clear")}
                  </button>
                )}
              </div>

              <input
                ref={fileUploadRef}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (file) onUploadImageToSlot(activeSlot, file);
                  e.target.value = "";
                }}
              />

              <div className="grid grid-cols-2 gap-1.5">
                <button
                  type="button"
                  onClick={() => onChangeTab("gallery")}
                  className="inline-flex items-center justify-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-1.5 text-[11px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                >
                  <Sparkles className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.slotBar.pickGallery")}
                </button>
                <button
                  type="button"
                  onClick={() => fileUploadRef.current?.click()}
                  className="inline-flex items-center justify-center gap-1 rounded-sm border border-white/15 bg-[#181B22] px-2 py-1.5 text-[11px] text-zinc-200 hover:border-amber-400"
                >
                  <Upload className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.slotBar.upload")}
                </button>
              </div>

              <div className="flex gap-1.5">
                <input
                  value={urlInput}
                  onChange={(e) => setUrlInput(e.target.value)}
                  placeholder={t("views.print.fields.imageUrlPlaceholder")}
                  className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1 font-mono text-[10px] text-white placeholder:text-zinc-600"
                />
                <button
                  type="button"
                  disabled={!urlInput.trim()}
                  onClick={() => {
                    onImportImageUrl(urlInput.trim(), activeSlot);
                    setUrlInput("");
                  }}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-200 hover:border-emerald-400 disabled:opacity-40"
                >
                  <Link2 className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.actions.importUrl")}
                </button>
              </div>
            </div>

            {/* Active Slot Transform & Color Correction */}
            <div className="space-y-2 border-t border-white/[0.06] pt-3">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-white">
                  {t("views.print.sections.slotAdjustments")}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, DEFAULT_IMAGE_TRANSFORM),
                    )
                  }
                  className="inline-flex items-center gap-1 text-[10px] text-zinc-400 hover:text-white"
                >
                  <RotateCcw className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.resetFraming")}
                </button>
              </div>

              <label className="block space-y-0.5 text-[11px] text-zinc-300">
                <span>
                  {t("views.print.fields.coverZoom", { val: activeTransform.zoom.toFixed(2) })}
                </span>
                <input
                  type="range"
                  min={0.4}
                  max={3.0}
                  step={0.05}
                  value={activeTransform.zoom}
                  onChange={(e) =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, { zoom: Number(e.target.value) }),
                    )
                  }
                  className="w-full accent-amber-500"
                />
              </label>

              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-0.5 text-[10px] text-zinc-400">
                  <span>{t("views.print.fields.offsetX", { val: activeTransform.offsetX })}</span>
                  <input
                    type="range"
                    min={-50}
                    max={50}
                    step={0.5}
                    value={activeTransform.offsetX}
                    onChange={(e) =>
                      onChangeDesign(
                        patchSlotTransform(design, activeSlot, { offsetX: Number(e.target.value) }),
                      )
                    }
                    className="w-full accent-amber-500"
                  />
                </label>
                <label className="space-y-0.5 text-[10px] text-zinc-400">
                  <span>{t("views.print.fields.offsetY", { val: activeTransform.offsetY })}</span>
                  <input
                    type="range"
                    min={-50}
                    max={50}
                    step={0.5}
                    value={activeTransform.offsetY}
                    onChange={(e) =>
                      onChangeDesign(
                        patchSlotTransform(design, activeSlot, { offsetY: Number(e.target.value) }),
                      )
                    }
                    className="w-full accent-amber-500"
                  />
                </label>
              </div>

              <label className="block space-y-0.5 text-[10px] text-zinc-400">
                <span>
                  {t("views.print.fields.rotation", { val: Math.round(activeTransform.rotationDeg) })}
                </span>
                <input
                  type="range"
                  min={-180}
                  max={180}
                  step={1}
                  value={activeTransform.rotationDeg}
                  onChange={(e) =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, {
                        rotationDeg: Number(e.target.value),
                      }),
                    )
                  }
                  className="w-full accent-amber-500"
                />
              </label>

              <div className="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  onClick={() =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, {
                        fitMode: activeTransform.fitMode === "contain" ? "cover" : "contain",
                      }),
                    )
                  }
                  className="rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1 text-[10px] text-zinc-200 hover:border-amber-400"
                >
                  {activeTransform.fitMode === "contain"
                    ? t("views.print.slotBar.fitContain")
                    : t("views.print.slotBar.fitCover")}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, { flipX: !activeTransform.flipX }),
                    )
                  }
                  className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
                    activeTransform.flipX
                      ? "border-amber-400 bg-amber-500/20 text-amber-300"
                      : "border-white/10 bg-[#090A0D] text-zinc-300"
                  }`}
                >
                  <FlipHorizontal2 className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.slotBar.flipH")}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, { flipY: !activeTransform.flipY }),
                    )
                  }
                  className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
                    activeTransform.flipY
                      ? "border-amber-400 bg-amber-500/20 text-amber-300"
                      : "border-white/10 bg-[#090A0D] text-zinc-300"
                  }`}
                >
                  <FlipVertical2 className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.slotBar.flipV")}
                </button>
              </div>

              <div className="grid grid-cols-2 gap-2 pt-1">
                {(
                  [
                    ["brightness", 0.4, 1.8],
                    ["contrast", 0.5, 1.8],
                    ["saturation", 0.0, 2.0],
                    ["opacity", 0.1, 1.0],
                  ] as const
                ).map(([prop, min, max]) => (
                  <label key={prop} className="space-y-0.5 text-[10px] text-zinc-400">
                    <span>
                      {t(`views.print.fields.${prop}`, {
                        val: Math.round((activeTransform[prop] ?? 1) * 100),
                      })}
                    </span>
                    <input
                      type="range"
                      min={min}
                      max={max}
                      step={0.05}
                      value={activeTransform[prop] ?? 1}
                      onChange={(e) =>
                        onChangeDesign(
                          patchSlotTransform(design, activeSlot, { [prop]: Number(e.target.value) }),
                        )
                      }
                      className="w-full accent-amber-500"
                    />
                  </label>
                ))}
              </div>
            </div>
          </>
        )}

        {activeTab === "gallery" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-white">
                {t("views.print.sections.mediaGallery", { count: galleryAssets.length })}
              </span>
              <button
                type="button"
                disabled={galleryLoading}
                onClick={onRefreshGallery}
                className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[10px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950 disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3 w-3 ${galleryLoading ? "animate-spin" : ""}`}
                  aria-hidden="true"
                />
                {t("views.print.actions.harvestGallery")}
              </button>
            </div>

            <div className="text-[10px] text-zinc-400">
              {t("views.print.galleryTargetHint", {
                slot: t(`views.print.slots.${activeSlot}`),
              })}
            </div>

            <div className="flex flex-wrap gap-1">
              {(["all", "cover", "hero", "logo", "screenshot", "background", "icon"] as const).map(
                (f) => (
                  <button
                    key={f}
                    type="button"
                    onClick={() => setGalleryFilter(f)}
                    className={`rounded-sm px-2 py-0.5 text-[10px] font-medium ${
                      galleryFilter === f
                        ? "bg-amber-500 font-bold text-zinc-950"
                        : "border border-white/10 bg-[#090A0D] text-zinc-400 hover:text-white"
                    }`}
                  >
                    {t(`views.print.galleryFilters.${f}`)}
                  </button>
                ),
              )}
            </div>

            {filteredGallery.length === 0 ? (
              <div className="rounded-sm border border-dashed border-white/15 bg-[#090A0D] p-4 text-center text-xs text-zinc-400">
                {galleryLoading
                  ? t("views.print.hydratingMetadata")
                  : t("views.print.galleryEmpty")}
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-2">
                {filteredGallery.map((asset) => {
                  const previewSrc = asset.url ?? slotUrls[activeSlot] ?? null;
                  const shelfTarget =
                    asset.kind === "logo"
                      ? "logo"
                      : asset.kind === "icon"
                        ? "icon"
                        : asset.kind === "hero" || asset.kind === "background" || asset.kind === "screenshot"
                          ? "hero"
                          : "cover";
                  return (
                    <div
                      key={asset.id}
                      className="flex flex-col justify-between overflow-hidden rounded-sm border border-white/10 bg-[#090A0D]"
                    >
                      <button
                        type="button"
                        onClick={() => onPickGalleryAsset(asset, activeSlot)}
                        className="group relative aspect-video w-full overflow-hidden bg-[#181B22] text-left"
                      >
                        {previewSrc ? (
                          <img
                            src={previewSrc}
                            alt={asset.label}
                            loading="lazy"
                            className="h-full w-full object-cover transition-transform group-hover:scale-105"
                          />
                        ) : (
                          <div className="flex h-full items-center justify-center">
                            <ImageIcon className="h-5 w-5 text-zinc-600" aria-hidden="true" />
                          </div>
                        )}
                        <span className="absolute left-1 top-1 rounded-xs bg-black/80 px-1 py-0.5 font-mono text-[8px] uppercase text-amber-300">
                          {asset.provider}
                        </span>
                        {asset.width && asset.height && (
                          <span className="absolute bottom-1 right-1 rounded-xs bg-black/80 px-1 py-0.5 font-mono text-[8px] text-zinc-300">
                            {asset.width}×{asset.height}
                          </span>
                        )}
                      </button>

                      <div className="space-y-1 p-1.5">
                        <div className="truncate text-[10px] font-medium text-zinc-200" title={asset.label}>
                          {asset.label}
                        </div>
                        <div className="flex items-center justify-between gap-1">
                          <button
                            type="button"
                            onClick={() => onPickGalleryAsset(asset, activeSlot)}
                            className="inline-flex items-center gap-0.5 rounded-xs bg-amber-500/20 px-1.5 py-0.5 text-[9px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                          >
                            <Check className="h-2.5 w-2.5" aria-hidden="true" />
                            {t("views.print.actions.useInSlot")}
                          </button>
                          <button
                            type="button"
                            onClick={() => onApplyToDigitalShelf(asset, shelfTarget)}
                            title={t("views.print.actions.applyToShelf")}
                            className="inline-flex items-center gap-0.5 rounded-xs border border-white/10 px-1.5 py-0.5 text-[9px] text-zinc-300 hover:border-emerald-400 hover:text-emerald-300"
                          >
                            <Layers className="h-2.5 w-2.5" aria-hidden="true" />
                            {t("views.print.actions.shelfShort")}
                          </button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {activeTab === "details" && (
          <>
            <div className="space-y-2">
              <div className="text-xs font-semibold text-white">
                {t("views.print.sections.collectorBadges")}
              </div>
              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-1 text-[11px] text-zinc-400">
                  <span>{t("views.print.fields.editionBadge")}</span>
                  <input
                    value={design.editionBadge ?? ""}
                    onChange={(e) => onChangeDesign({ editionBadge: e.target.value || null })}
                    placeholder="COLLECTOR'S EDITION"
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1 text-xs text-white"
                  />
                </label>
                <label className="space-y-1 text-[11px] text-zinc-400">
                  <span>{t("views.print.fields.ageRating")}</span>
                  <select
                    value={design.ageRating ?? ""}
                    onChange={(e) => onChangeDesign({ ageRating: e.target.value || null })}
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2 py-1 text-xs text-white"
                  >
                    <option value="">{t("views.print.noneOption")}</option>
                    {["PEGI 3", "PEGI 7", "PEGI 12", "PEGI 16", "PEGI 18", "ESRB E", "ESRB T", "ESRB M", "ALL AGES"].map(
                      (r) => (
                        <option key={r} value={r}>
                          {r}
                        </option>
                      ),
                    )}
                  </select>
                </label>
              </div>
              <label className="block space-y-1 text-[11px] text-zinc-400">
                <span>{t("views.print.fields.featureTags")}</span>
                <input
                  value={design.featureTags.join(", ")}
                  onChange={(e) =>
                    onChangeDesign({
                      featureTags: e.target.value
                        .split(",")
                        .map((s) => s.trim())
                        .filter(Boolean),
                    })
                  }
                  className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 text-xs text-white"
                />
              </label>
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
              <label className="block space-y-1 text-[11px] text-zinc-400">
                <span>{t("views.print.fields.subtitle")}</span>
                <input
                  value={design.subtitle ?? ""}
                  onChange={(e) => onChangeDesign({ subtitle: e.target.value || null })}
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

            {/* Visibility & Print Marks Toggles */}
            <div className="space-y-1.5 border-t border-white/[0.06] pt-3 text-xs text-zinc-300">
              <div className="font-semibold text-white">{t("views.print.sections.backAndGuides")}</div>
              {(
                [
                  ["spineTitleBold", "spineBold"],
                  ["showLogo", "showLogo"],
                  ["showCatalogNumber", "showCatalogNumber"],
                  ["showStoreBadge", "showStoreBadge"],
                  ["showHeroStrip", "showHeroStrip"],
                  ["showScreenshots", "showScreenshots"],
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
          </>
        )}
      </div>
    </aside>
  );
}
