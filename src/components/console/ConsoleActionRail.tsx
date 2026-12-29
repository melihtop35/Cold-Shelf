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
      className="relative z-30 flex h-11 shrink-0 items-center justify-between gap-4 border-t border-white/[0.1] bg-[color:var(--console-bg)]/95 px-6 backdrop-blur-md"
    >
      <div className="flex items-center gap-5 overflow-x-auto whitespace-nowrap [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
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

      <div className="hidden shrink-0 items-center gap-3 font-mono text-[11px] uppercase tracking-wider text-zinc-300 md:flex">
        <span>{t("console.railSignature")}</span>
        {version && <span className="text-amber-300">v{version}</span>}
      </div>
    </footer>
  );
});
