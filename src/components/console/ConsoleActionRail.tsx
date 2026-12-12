import { memo } from "react";
import { useTranslation } from "react-i18next";
import type { ControllerGlyphStyle } from "../../types/ipc";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { GamepadGlyph, type GlyphButton } from "./GamepadGlyph";

export interface ConsoleRailHint {
  button: GlyphButton;
  label: string;
}

interface ConsoleActionRailProps {
  hints: ConsoleRailHint[];
  glyphStyle: ControllerGlyphStyle;
  controllerFamily: ControllerFamily;
  version?: string | null;
}

export const ConsoleActionRail = memo(function ConsoleActionRail({
  hints,
  glyphStyle,
  controllerFamily,
  version,
}: ConsoleActionRailProps) {
  const { t } = useTranslation();

  return (
    <footer
      aria-label={t("hud.ariaLabel")}
      className="fixed inset-x-0 bottom-0 z-30 flex h-11 items-center justify-between gap-4 border-t border-white/[0.08] bg-[color:var(--console-bg)]/95 px-6 backdrop-blur-md"
    >
      <div className="flex items-center gap-5 overflow-x-auto whitespace-nowrap">
        {hints.map((hint, idx) => (
          <span
            key={`${hint.button}-${idx}`}
            className="inline-flex items-center gap-2 text-xs font-medium text-zinc-200"
          >
            <GamepadGlyph
              button={hint.button}
              glyphStyle={glyphStyle}
              detectedFamily={controllerFamily}
              size={18}
            />
            <span>{hint.label}</span>
          </span>
        ))}
      </div>

      <div className="hidden shrink-0 items-center gap-3 font-mono text-[11px] uppercase tracking-wider text-zinc-500 md:flex">
        <span>{t("console.railSignature")}</span>
        {version && <span className="text-amber-400/80">v{version}</span>}
      </div>
    </footer>
  );
});
