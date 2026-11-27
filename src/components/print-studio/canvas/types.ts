import type { BoxArtDesign, QrMatrixDto } from "../../../types/ipc";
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
