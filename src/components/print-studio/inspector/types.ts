import type { BoxArtDesign, MediaAssetKind, MediaAssetOption, PaletteMode } from "../../../types/ipc";
import type { ImageSlotId } from "../templates";

export type InspectorTab = "style" | "images" | "gallery" | "details";

export interface CustomizationInspectorProps {
  design: BoxArtDesign;
  activeTab: InspectorTab;
  onChangeTab: (tab: InspectorTab) => void;
  activeSlot: ImageSlotId;
  onSelectSlot: (slot: ImageSlotId) => void;
  slotUrls: Partial<Record<ImageSlotId, string | null>>;
  galleryAssets: MediaAssetOption[];
  galleryLoading: boolean;
  onRefreshGallery: (kind: MediaAssetKind | null) => void;
  onPickGalleryAsset: (asset: MediaAssetOption, targetSlot: ImageSlotId) => void;
  onImportImageUrl: (url: string, targetSlot: ImageSlotId) => void;
  onUploadImageToSlot: (slot: ImageSlotId, file: File) => void;
  onApplyToDigitalShelf: (
    asset: MediaAssetOption,
    shelfSlot: "cover" | "hero" | "logo" | "icon",
  ) => void;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
  onSelectPaletteMode: (mode: PaletteMode, customAccent?: string) => void;
  onAutoDesignReset: () => void;
}
