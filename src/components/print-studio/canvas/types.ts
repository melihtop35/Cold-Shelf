import type { TFunction } from "i18next";
import type { ReactNode } from "react";
import type { BoxArtDesign, QrMatrixDto, TemplateGeometry } from "../../../types/ipc";
import type { ImageSlotId } from "../templates";

export interface BoxArtSvgCanvasProps {
  design: BoxArtDesign;
  activeSlot: ImageSlotId;
  onSelectSlot: (slot: ImageSlotId) => void;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  backBgUrl: string | null;
  spineUrl: string | null;
  discUrl: string | null;
  screenshotUrls: Array<string | null>;
  isLandscapeCover?: boolean;
  qrMatrix: QrMatrixDto | null;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
  onOpenGalleryForSlot: (slot: ImageSlotId) => void;
  onUploadImageToSlot: (slot: ImageSlotId, file: File) => void;
  outputDir?: string;
  onOpenPath?: (path: string) => void;
  onRevealFolder?: (path: string) => void;
}

export interface CanvasRenderContext {
  design: BoxArtDesign;
  geom: TemplateGeometry;
  uid: string;
  t: TFunction;
  activeSlot: ImageSlotId;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  backBgUrl: string | null;
  spineUrl: string | null;
  screenshotUrls: Array<string | null>;
  isLandscapeCover: boolean;
  qrMatrix: QrMatrixDto | null;
  renderSlotImage: (
    slot: ImageSlotId,
    url: string | null,
    x: number,
    y: number,
    w: number,
    h: number,
    clipId: string,
    defaultPreserve?: "slice" | "meet",
  ) => ReactNode;
  renderInteractiveSlotOverlay: (
    slot: ImageSlotId,
    x: number,
    y: number,
    w: number,
    h: number,
    label?: string,
  ) => ReactNode;
}
