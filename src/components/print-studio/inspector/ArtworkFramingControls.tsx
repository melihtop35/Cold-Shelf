import {
  Check,
  FlipHorizontal2,
  FlipVertical2,
  Image as ImageIcon,
  Layers,
  Link2,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  BoxArtDesign,
  MediaAssetKind,
  MediaAssetOption,
} from "../../../types/ipc";
import {
  ALL_IMAGE_SLOTS,
  DEFAULT_IMAGE_TRANSFORM,
  getSlotImagePath,
  getSlotTransform,
  getTemplateGeometry,
  patchSlotImagePath,
  patchSlotTransform,
  type ImageSlotId,
} from "../templates";
import { useCachedImageDataUrl } from "../../../utils/artworkCache";
import { computeBackLayout, computeFrontLayout } from "../layoutMetrics";
import type { InspectorTab } from "./types";

interface ArtworkFramingControlsProps {
  design: BoxArtDesign;
  activeSlot: ImageSlotId;
  onSelectSlot: (slot: ImageSlotId) => void;
  slotUrls: Partial<Record<ImageSlotId, string | null>>;
  onChangeTab: (tab: InspectorTab) => void;
  onImportImageUrl: (url: string, targetSlot: ImageSlotId) => void;
  onUploadImageToSlot: (slot: ImageSlotId, file: File) => void;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
}

export function ArtworkFramingControls({
  design,
  activeSlot,
  onSelectSlot,
  slotUrls,
  onChangeTab,
  onImportImageUrl,
  onUploadImageToSlot,
  onChangeDesign,
}: ArtworkFramingControlsProps) {
  const { t } = useTranslation();
  const [urlInput, setUrlInput] = useState("");
  const fileUploadRef = useRef<HTMLInputElement | null>(null);

  const activeTransform = getSlotTransform(design, activeSlot);
  const activePath = getSlotImagePath(design, activeSlot);

  return (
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
                    : "border-white/10 bg-[color:var(--surface-base)] text-zinc-400 hover:border-white/25 hover:text-zinc-200"
                }`}
              >
                <div className="flex h-11 w-full items-center justify-center overflow-hidden rounded-xs bg-[color:var(--surface-plate)]">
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
              onClick={() =>
                onChangeDesign(patchSlotImagePath(design, activeSlot, null))
              }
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
            className="inline-flex items-center justify-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1.5 text-[11px] text-zinc-200 hover:border-amber-400"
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
            className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1 font-mono text-[10px] text-white placeholder:text-zinc-600"
          />
          <button
            type="button"
            disabled={!urlInput.trim()}
            onClick={() => {
              onImportImageUrl(urlInput.trim(), activeSlot);
              setUrlInput("");
            }}
            className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-200 hover:border-emerald-400 disabled:opacity-40"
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
            {t("views.print.fields.coverZoom", {
              val: activeTransform.zoom.toFixed(2),
            })}
          </span>
          <input
            type="range"
            min={0.35}
            max={3.5}
            step={0.02}
            value={activeTransform.zoom}
            onChange={(e) =>
              onChangeDesign(
                patchSlotTransform(design, activeSlot, {
                  zoom: Number(e.target.value),
                }),
              )
            }
            className="w-full accent-amber-500"
          />
        </label>

        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-0.5 text-[10px] text-zinc-400">
            <span>
              {t("views.print.fields.offsetX", { val: activeTransform.offsetX })}
            </span>
            <input
              type="range"
              min={-100}
              max={100}
              step={0.5}
              value={activeTransform.offsetX}
              onChange={(e) =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    offsetX: Number(e.target.value),
                  }),
                )
              }
              className="w-full accent-amber-500"
            />
          </label>
          <label className="space-y-0.5 text-[10px] text-zinc-400">
            <span>
              {t("views.print.fields.offsetY", { val: activeTransform.offsetY })}
            </span>
            <input
              type="range"
              min={-100}
              max={100}
              step={0.5}
              value={activeTransform.offsetY}
              onChange={(e) =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    offsetY: Number(e.target.value),
                  }),
                )
              }
              className="w-full accent-amber-500"
            />
          </label>
        </div>

        <label className="block space-y-0.5 text-[10px] text-zinc-400">
          <span>
            {t("views.print.fields.rotation", {
              val: Math.round(activeTransform.rotationDeg),
            })}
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
          <div
            role="group"
            className="inline-flex rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5 text-[10px]"
          >
            {(["cover", "contain"] as const).map((mode) => {
              const isActive = (activeTransform.fitMode || "cover") === mode;
              return (
                <button
                  key={mode}
                  type="button"
                  aria-pressed={isActive}
                  onClick={() =>
                    onChangeDesign(
                      patchSlotTransform(design, activeSlot, { fitMode: mode }),
                    )
                  }
                  className={`rounded-xs px-2 py-0.5 font-medium transition-colors ${
                    isActive
                      ? "bg-amber-500 font-bold text-zinc-950"
                      : "text-zinc-300 hover:text-white"
                  }`}
                >
                  {mode === "contain"
                    ? t("views.print.slotBar.fitContain")
                    : t("views.print.slotBar.fitCover")}
                </button>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() =>
              onChangeDesign(
                patchSlotTransform(design, activeSlot, {
                  flipX: !activeTransform.flipX,
                }),
              )
            }
            className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
              activeTransform.flipX
                ? "border-amber-400 bg-amber-500/20 text-amber-300"
                : "border-white/10 bg-[color:var(--surface-base)] text-zinc-300"
            }`}
          >
            <FlipHorizontal2 className="h-3 w-3" aria-hidden="true" />
            {t("views.print.slotBar.flipH")}
          </button>
          <button
            type="button"
            onClick={() =>
              onChangeDesign(
                patchSlotTransform(design, activeSlot, {
                  flipY: !activeTransform.flipY,
                }),
              )
            }
            className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
              activeTransform.flipY
                ? "border-amber-400 bg-amber-500/20 text-amber-300"
                : "border-white/10 bg-[color:var(--surface-base)] text-zinc-300"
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
                    patchSlotTransform(design, activeSlot, {
                      [prop]: Number(e.target.value),
                    }),
                  )
                }
                className="w-full accent-amber-500"
              />
            </label>
          ))}
        </div>
      </div>
    </>
  );
}

interface MediaGalleryControlsProps {
  design: BoxArtDesign;
  activeSlot: ImageSlotId;
  galleryAssets: MediaAssetOption[];
  galleryLoading: boolean;
  onRefreshGallery: (kind: MediaAssetKind | null) => void;
  onPickGalleryAsset: (asset: MediaAssetOption, targetSlot: ImageSlotId) => void;
  onApplyToDigitalShelf: (
    asset: MediaAssetOption,
    shelfSlot: "cover" | "hero" | "logo" | "icon",
  ) => void;
}

export function galleryKindForSlot(slot: ImageSlotId): MediaAssetKind {
  switch (slot) {
    case "cover":
    case "spine":
    case "disc":
      return "cover";
    case "logo":
      return "logo";
    case "hero":
      return "hero";
    case "back_bg":
      return "background";
    case "screenshot_0":
    case "screenshot_1":
    case "screenshot_2":
      return "screenshot";
  }
}

function GalleryImage({ asset, onDimensions }: {
  asset: MediaAssetOption;
  onDimensions: (width: number, height: number) => void;
}) {
  const localUrl = useCachedImageDataUrl(asset.url ? null : asset.localPath);
  const src = asset.url ?? localUrl;
  return src ? (
    <img src={src} alt={asset.label} loading="lazy"
      onLoad={(event) => onDimensions(event.currentTarget.naturalWidth, event.currentTarget.naturalHeight)}
      className="h-full w-full object-contain transition-transform group-hover:scale-105" />
  ) : (
    <div className="flex h-full items-center justify-center">
      <ImageIcon className="h-5 w-5 text-zinc-600" aria-hidden="true" />
    </div>
  );
}

export function MediaGalleryControls({
  design,
  activeSlot,
  galleryAssets,
  galleryLoading,
  onRefreshGallery,
  onPickGalleryAsset,
  onApplyToDigitalShelf,
}: MediaGalleryControlsProps) {
  const { t } = useTranslation();
  const [selection, setSelection] = useState<{ slot: ImageSlotId; filter: "all" | MediaAssetKind } | null>(null);
  const [dimensions, setDimensions] = useState<Record<string, { width: number; height: number }>>({});
  const attemptedCategories = useRef(new Set<MediaAssetKind>());
  const galleryFilter = selection?.slot === activeSlot ? selection.filter : galleryKindForSlot(activeSlot);

  useEffect(() => {
    if (selection?.slot !== activeSlot || galleryFilter === "all" || galleryLoading
      || galleryAssets.some((asset) => asset.kind === galleryFilter)
      || attemptedCategories.current.has(galleryFilter)) return;
    attemptedCategories.current.add(galleryFilter);
    onRefreshGallery(galleryFilter);
  }, [activeSlot, galleryAssets, galleryFilter, galleryLoading, onRefreshGallery, selection]);

  const geometry = getTemplateGeometry(design.template);
  const preferredKind = galleryKindForSlot(activeSlot);
  const front = computeFrontLayout(geometry.frontWidthMm, geometry.trimHeightMm, design, "");
  const back = computeBackLayout(geometry.backWidthMm, geometry.trimHeightMm, design, 3, true);
  const categoryRatios: Record<MediaAssetKind, number | null> = {
    cover: geometry.frontWidthMm / geometry.trimHeightMm,
    logo: front.logoBox.w / front.logoBox.h,
    hero: back.heroRect ? back.heroRect.w / back.heroRect.h : null,
    background: geometry.backWidthMm / geometry.trimHeightMm,
    screenshot: back.shotsBox ? back.shotsBox.shotW / back.shotsBox.shotH : null,
    icon: 1,
  };
  if (activeSlot === "spine") categoryRatios.cover = geometry.spineWidthMm / geometry.trimHeightMm;
  if (activeSlot === "disc") categoryRatios.cover = 1;
  const filteredGallery = galleryAssets
    .filter((item) => galleryFilter === "all" || item.kind === galleryFilter)
    .map((item, index) => {
      const size = dimensions[item.url ?? item.localPath ?? item.id] ?? item;
      const ratio = size.width && size.height ? size.width / size.height : null;
      const targetRatio = categoryRatios[item.kind];
      const fit = ratio && targetRatio
        ? Math.min(ratio / targetRatio, targetRatio / ratio)
        : 0;
      return { item, index, fit, pixels: (size.width ?? 0) * (size.height ?? 0) };
    })
    .sort((a, b) =>
      (galleryFilter === "all" ? Number(b.item.kind === preferredKind) - Number(a.item.kind === preferredKind) : 0)
      || b.fit - a.fit
      || b.pixels - a.pixels
      || a.index - b.index,
    )
    .map(({ item }) => item);

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-semibold text-white">
          {t("views.print.sections.mediaGallery", { count: galleryAssets.length })}
        </span>
        <button
          type="button"
          disabled={galleryLoading}
          onClick={() => onRefreshGallery(galleryFilter === "all" ? null : galleryFilter)}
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
        {(
          ["all", "cover", "hero", "logo", "screenshot", "background", "icon"] as const
        ).map((f) => (
          <button
            key={f}
            type="button"
            onClick={() => setSelection({ slot: activeSlot, filter: f })}
            aria-pressed={galleryFilter === f}
            className={`rounded-sm px-2 py-0.5 text-[10px] font-medium ${
              galleryFilter === f
                ? "bg-amber-500 font-bold text-zinc-950"
                : "border border-white/10 bg-[color:var(--surface-base)] text-zinc-400 hover:text-white"
            }`}
          >
            {t(`views.print.galleryFilters.${f}`)}
          </button>
        ))}
      </div>

      {filteredGallery.length === 0 ? (
        <div className="rounded-sm border border-dashed border-white/15 bg-[color:var(--surface-base)] p-4 text-center text-xs text-zinc-400">
          {galleryLoading
            ? t("views.print.hydratingMetadata")
            : galleryFilter === "all" ? t("views.print.galleryEmpty") : t("views.print.galleryCategoryEmpty")}
        </div>
      ) : (
        <div className="grid grid-cols-2 gap-2">
          {filteredGallery.map((asset) => {
            const size = dimensions[asset.url ?? asset.localPath ?? asset.id] ?? asset;
            const shelfTarget =
              asset.kind === "logo"
                ? "logo"
                : asset.kind === "icon"
                  ? "icon"
                  : asset.kind === "hero" ||
                      asset.kind === "background" ||
                      asset.kind === "screenshot"
                    ? "hero"
                    : "cover";
            return (
              <div
                key={asset.url ?? asset.localPath ?? asset.id}
                className="flex flex-col justify-between overflow-hidden rounded-sm border border-white/10 bg-[color:var(--surface-base)]"
              >
                <button
                  type="button"
                  onClick={() => onPickGalleryAsset(asset, activeSlot)}
                  className="group relative aspect-video w-full overflow-hidden bg-[color:var(--surface-plate)] text-left"
                >
                  <GalleryImage asset={asset} onDimensions={(width, height) => {
                    if (!width || !height) return;
                    const key = asset.url ?? asset.localPath ?? asset.id;
                    setDimensions((current) =>
                      current[key]?.width === width && current[key]?.height === height
                        ? current : { ...current, [key]: { width, height } },
                    );
                  }} />
                  <span className="absolute left-1 top-1 rounded-xs bg-black/80 px-1 py-0.5 font-mono text-[8px] uppercase text-amber-300">
                    {asset.provider}
                  </span>
                  {size.width && size.height && (
                    <span className="absolute bottom-1 right-1 rounded-xs bg-black/80 px-1 py-0.5 font-mono text-[8px] text-zinc-300">
                      {size.width}×{size.height}
                    </span>
                  )}
                </button>

                <div className="space-y-1 p-1.5">
                  <div
                    className="truncate text-[10px] font-medium text-zinc-200"
                    title={asset.label}
                  >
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
  );
}
