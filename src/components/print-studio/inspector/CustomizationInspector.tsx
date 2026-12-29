import { ChevronDown, Image as ImageIcon, Palette, Sparkles, Type, Wand2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  ArtworkFramingControls,
  MediaGalleryControls,
} from "./ArtworkFramingControls";
import { LayoutTogglesControls } from "./LayoutTogglesControls";
import { TemplatePaletteControls } from "./TemplatePaletteControls";
import { TextAndTelemetryControls } from "./TextAndTelemetryControls";
import type { CustomizationInspectorProps } from "./types";

const INSPECTOR_TABS = [
  ["style", Palette],
  ["images", ImageIcon],
  ["gallery", Sparkles],
  ["details", Type],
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
  maxHeightPx,
}: CustomizationInspectorProps & { maxHeightPx?: number | null }) {
  const { t } = useTranslation();
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [canScrollDown, setCanScrollDown] = useState(false);

  const updateScrollHint = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;
    setCanScrollDown(el.scrollHeight - el.scrollTop - el.clientHeight > 8);
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    updateScrollHint();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(updateScrollHint);
    observer.observe(el);
    return () => observer.disconnect();
  }, [activeTab, maxHeightPx, updateScrollHint]);

  return (
    <aside
      style={
        maxHeightPx && maxHeightPx > 0
          ? ({ "--studio-col-h": `${Math.round(maxHeightPx)}px` } as CSSProperties)
          : undefined
      }
      className="flex flex-col gap-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-3.5 lg:max-h-[var(--studio-col-h,780px)]"
    >
      <button
        type="button"
        onClick={onAutoDesignReset}
        className="inline-flex items-center justify-center gap-2 rounded-sm border border-amber-500/50 bg-amber-500/15 px-3 py-2 text-xs font-bold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
      >
        <Wand2 className="h-3.5 w-3.5" aria-hidden="true" />
        {t("views.print.autoDesignReset")}
      </button>

      {/* 4-Tab Inspector Switcher */}
      <div className="grid grid-cols-4 gap-1 rounded-sm border border-white/[0.08] bg-[color:var(--surface-base)] p-1">
        {INSPECTOR_TABS.map(([tabId, Icon]) => (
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
      <div className="relative min-h-0 flex-1 overflow-hidden">
        <div
          ref={scrollRef}
          onScroll={updateScrollHint}
          className="h-full space-y-4 overflow-y-auto overscroll-contain pb-8 pr-1"
        >
        {activeTab === "style" && (
          <TemplatePaletteControls
            design={design}
            onChangeDesign={onChangeDesign}
            onSelectPaletteMode={onSelectPaletteMode}
          />
        )}

        {activeTab === "images" && (
          <ArtworkFramingControls
            design={design}
            activeSlot={activeSlot}
            onSelectSlot={onSelectSlot}
            slotUrls={slotUrls}
            onChangeTab={onChangeTab}
            onImportImageUrl={onImportImageUrl}
            onUploadImageToSlot={onUploadImageToSlot}
            onChangeDesign={onChangeDesign}
          />
        )}

        {activeTab === "gallery" && (
          <MediaGalleryControls
            key={activeSlot}
            design={design}
            activeSlot={activeSlot}
            galleryAssets={galleryAssets}
            galleryLoading={galleryLoading}
            onRefreshGallery={onRefreshGallery}
            onPickGalleryAsset={onPickGalleryAsset}
            onApplyToDigitalShelf={onApplyToDigitalShelf}
          />
        )}

        {activeTab === "details" && (
          <>
            <TextAndTelemetryControls
              design={design}
              onChangeDesign={onChangeDesign}
            />
            <LayoutTogglesControls
              design={design}
              onChangeDesign={onChangeDesign}
            />
          </>
        )}
        </div>
        {canScrollDown && (
          <div
            data-testid="inspector-scroll-indicator"
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 flex h-12 items-end justify-center bg-gradient-to-t from-[color:var(--surface-panel)] via-[color:var(--surface-panel)]/90 to-transparent pb-1.5"
          >
            <span className="inline-flex items-center gap-1 rounded-full border border-white/15 bg-[color:var(--surface-plate)]/95 px-2.5 py-0.5 font-mono text-[10px] font-semibold text-zinc-200 shadow-sm">
              <ChevronDown className="h-3 w-3 text-amber-400" />
              <span>{t("views.print.scrollMoreHint")}</span>
            </span>
          </div>
        )}
      </div>
    </aside>
  );
}
