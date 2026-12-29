import { ExternalLink, Gamepad2, Keyboard, ShieldCheck } from "lucide-react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import type { InputMode } from "../hooks/useInputMode";
import { openExternalUrl, type AppInfo } from "../types/ipc";
import { localizePlatform } from "../utils/i18nFormat";

interface ConsoleHudFooterProps {
  inputMode: InputMode;
  hasGamepad: boolean;
  appInfo: AppInfo | null;
}

export const ConsoleHudFooter = memo(function ConsoleHudFooter({
  inputMode,
  hasGamepad,
  appInfo,
}: ConsoleHudFooterProps) {
  const { t } = useTranslation();
  const isPad = inputMode === "gamepad";

  return (
    <footer
      data-cs-part="hud-footer"
      aria-label={t("hud.ariaLabel")}
      className="fixed inset-x-0 bottom-0 z-30 flex h-9 items-center justify-between gap-4 border-t border-white/[0.1] bg-[color:var(--surface-base)]/98 px-4 font-mono text-[11px] text-zinc-200"
    >
      <div className="flex items-center gap-3 overflow-x-auto whitespace-nowrap [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
        <span className="inline-flex items-center gap-1.5 font-semibold text-amber-300">
          {isPad || hasGamepad ? (
            <Gamepad2 className="h-3.5 w-3.5" aria-hidden="true" />
          ) : (
            <Keyboard className="h-3.5 w-3.5" aria-hidden="true" />
          )}
          <span className="uppercase">
            {t(isPad ? "hud.modeGamepad" : "hud.modeDesktop")}
          </span>
        </span>
        {appInfo?.isElevated && (
          <span className="inline-flex items-center gap-1 rounded-xs border border-amber-500/45 bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-200">
            <ShieldCheck className="h-3 w-3" aria-hidden="true" />
            <span>{t("hud.adminBadge")}</span>
          </span>
        )}
        <span className="text-zinc-400">|</span>
        <span>{t(isPad ? "hud.selectGamepad" : "hud.selectDesktop")}</span>
        <span className="text-zinc-400">·</span>
        <span>{t(isPad ? "hud.backGamepad" : "hud.backDesktop")}</span>
        <span className="text-zinc-400">·</span>
        <span>{t(isPad ? "hud.switchTabGamepad" : "hud.switchTabDesktop")}</span>
        <span className="hidden text-zinc-400 sm:inline">·</span>
        <span className="hidden sm:inline">{t(isPad ? "hud.searchGamepad" : "hud.searchDesktop")}</span>
        <span className="hidden text-zinc-400 md:inline">·</span>
        <span className="hidden md:inline">{t(isPad ? "hud.navGamepad" : "hud.navDesktop")}</span>
        {isPad && (
          <>
            <span className="hidden text-zinc-400 xl:inline">·</span>
            <span className="hidden xl:inline">{t("hud.viewGamepad")}</span>
          </>
        )}
      </div>

      <div className="hidden shrink-0 items-center gap-2 text-[10px] uppercase tracking-wider text-zinc-300 lg:flex">
        {appInfo && (
          <span>
            {localizePlatform(t, appInfo.platform)} · {t("app.specLabel", { version: appInfo.specVersion })} ·{" "}
            {t("app.coreLabel", { version: appInfo.coreVersion })}
          </span>
        )}
        <span className="text-zinc-400">·</span>
        <button
          type="button"
          onClick={() => void openExternalUrl("https://meganss.com.tr")}
          className="inline-flex items-center gap-1 text-amber-300 transition-colors hover:text-amber-200"
        >
          <span>{t("hud.byMeganss")}</span>
          <ExternalLink className="h-2.5 w-2.5" aria-hidden="true" />
        </button>
      </div>
    </footer>
  );
});
