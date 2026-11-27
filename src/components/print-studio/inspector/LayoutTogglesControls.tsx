import { useTranslation } from "react-i18next";
import type { BoxArtDesign } from "../../../types/ipc";

interface LayoutTogglesControlsProps {
  design: BoxArtDesign;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
}

const VISIBILITY_TOGGLES = [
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
] as const;

export function LayoutTogglesControls({
  design,
  onChangeDesign,
}: LayoutTogglesControlsProps) {
  const { t } = useTranslation();

  return (
    <div className="space-y-1.5 border-t border-white/[0.06] pt-3 text-xs text-zinc-300">
      <div className="font-semibold text-white">
        {t("views.print.sections.backAndGuides")}
      </div>
      {VISIBILITY_TOGGLES.map(([propKey, i18nKey]) => (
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
  );
}
