import { PHYSICAL_SPECS, type BoxArtDesign } from "../../types/generated/ipc-types";

export function papercraftLayout(design: BoxArtDesign) {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const thickness = design.cardstockThicknessMm;
  const optical = design.mediaHolder === "optical_disc";
  const mediaDepth = optical
    ? mh.discThicknessMm
    : design.mediaHolder === "micro_sd"
      ? mh.microSdCardTMm
      : design.mediaHolder === "full_sd"
        ? mh.fullSdCardTMm
        : Math.max(mh.usbThicknessMinMm, Math.min(mh.usbThicknessMaxMm, design.usbCradle.bodyThicknessMm));
  const panelWidth = optical ? 126 : 100;
  const panelHeight = optical ? 126 : 112;
  const spine = mediaDepth + 2 * thickness + 1;
  const flapSpine = spine - thickness;
  return {
    panelWidth,
    panelHeight,
    spine,
    flapSpine,
    width: panelWidth * 2 + spine + flapSpine + 8,
    height: panelHeight + (flapSpine + 12) * 2,
  };
}
