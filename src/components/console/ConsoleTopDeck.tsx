import { Disc3, Gamepad2, HardDrive, HardDriveDownload, Monitor, Settings, SlidersHorizontal } from "lucide-react";
import { memo, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BackgroundRestoreJob } from "../../types/backgroundJobs";
import type { ControllerGlyphStyle } from "../../types/ipc";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { getIntlLocale } from "../../utils/i18nFormat";
import { GamepadGlyph } from "./GamepadGlyph";

export type ConsoleSection = "games" | "media" | "settings";

export const CONSOLE_NAV_ORDER: ConsoleSection[] = ["games", "media", "settings"];

interface ConsoleTopDeckProps {
  activeSection: ConsoleSection;
  onSelectSection: (section: ConsoleSection) => void;
  plugPlayCount: number;
  eligibleDriveCount: number;
  hasGamepad: boolean;
  controllerFamily: ControllerFamily;
  glyphStyle: ControllerGlyphStyle;
  restoreJob?: BackgroundRestoreJob | null;
  onOpenQuickDrawer: () => void;
  onExitConsoleMode: () => void;
  onOpenRestoreJob?: () => void;
}

export const ConsoleTopDeck = memo(function ConsoleTopDeck({
  activeSection,
  onSelectSection,
  plugPlayCount,
  eligibleDriveCount,
  hasGamepad,
  controllerFamily,
  glyphStyle,
  restoreJob,
  onOpenQuickDrawer,
  onExitConsoleMode,
  onOpenRestoreJob,
}: ConsoleTopDeckProps) {
  const { t, i18n } = useTranslation();
  const [clock, setClock] = useState(() =>
    new Date().toLocaleTimeString(getIntlLocale(i18n.language), {
      hour: "2-digit",
      minute: "2-digit",
    }),
  );

  useEffect(() => {
    const updateClock = () => {
      setClock(
        new Date().toLocaleTimeString(getIntlLocale(i18n.language), {
          hour: "2-digit",
          minute: "2-digit",
        }),
      );
    };
    updateClock();
    const timer = window.setInterval(updateClock, 30_000);
    return () => window.clearInterval(timer);
  }, [i18n.language]);

  const restorePct =
    restoreJob?.progress && restoreJob.progress.totalBytes > 0
      ? Math.min(
          100,
          Math.round((restoreJob.progress.bytesProcessed / restoreJob.progress.totalBytes) * 100),
        )
      : null;

  const tabs: Array<{ id: ConsoleSection; label: string; Icon: typeof Disc3; badge?: number }> = [
    { id: "games", label: t("console.nav.games"), Icon: Gamepad2 },
    {
      id: "media",
      label: t("console.nav.media"),
      Icon: HardDrive,
      badge: plugPlayCount > 0 ? plugPlayCount : undefined,
    },
    { id: "settings", label: t("console.nav.settings"), Icon: Settings },
  ];

  return (
    <header data-cs-part="console-deck" className="relative z-30 flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-white/[0.08] bg-[color:var(--console-bg)]/90 px-3 py-2 backdrop-blur-md lg:flex-nowrap lg:px-5 lg:py-2.5">
      {/* Left: ColdShelf Hardware Vault Crest + Console Sections */}
      <div className="flex min-w-0 flex-wrap items-center gap-2.5 lg:flex-nowrap lg:gap-4">
        <div className="flex items-center gap-2.5">
          <div className="console-chamfer-sm flex h-9 w-9 items-center justify-center border border-amber-500/45 bg-amber-500/12 text-amber-400">
            <Disc3 className="h-4 w-4" aria-hidden="true" />
          </div>
          <div className="leading-none">
            <span className="block font-mono text-xs font-bold uppercase tracking-[0.24em] text-white">
              {t("app.name")}
            </span>
            <span className="mt-1 block font-mono text-[10px] uppercase tracking-[0.18em] text-amber-400/90">
              {t("console.badge")}
            </span>
          </div>
        </div>

        <nav
          aria-label={t("console.nav.ariaLabel")}
          className="flex items-center gap-2"
        >
          <GamepadGlyph
            button="lb"
            glyphStyle={glyphStyle}
            detectedFamily={controllerFamily}
            className="hidden sm:inline-flex"
          />
          <div className="flex items-center gap-1 rounded-md border border-white/[0.08] bg-[#0F1117]/90 p-1">
            {tabs.map(({ id, label, Icon, badge }) => {
              const active = activeSection === id;
              return (
                <button
                  key={id}
                  type="button"
                  data-console-tab={id}
                  aria-current={active ? "page" : undefined}
                  onClick={() => onSelectSection(id)}
                  className={`console-chamfer-sm inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap px-3 py-1.5 text-xs font-bold uppercase tracking-wider transition-colors xl:px-4 xl:py-2 ${
                    active
                      ? "bg-amber-500 text-zinc-950"
                      : "text-zinc-300 hover:bg-white/[0.06] hover:text-white"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{label}</span>
                  {badge !== undefined && (
                    <span
                      className={`rounded-xs px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                        active
                          ? "bg-zinc-950/20 text-zinc-950"
                          : "bg-emerald-500/20 text-emerald-300"
                      }`}
                    >
                      {badge}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
          <GamepadGlyph
            button="rb"
            glyphStyle={glyphStyle}
            detectedFamily={controllerFamily}
            className="hidden sm:inline-flex"
          />
        </nav>
      </div>

      {/* Right: Restore Status, Connected Drives, Quick Center, Desktop Switch, Clock */}
      <div className="flex shrink-0 items-center gap-2">
        {restoreJob?.status === "running" && (
          <button
            type="button"
            onClick={onOpenRestoreJob}
            className="inline-flex items-center gap-2 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-3 py-1.5 font-mono text-xs text-emerald-200 hover:bg-emerald-500/25"
          >
            <HardDriveDownload className="h-3.5 w-3.5 animate-pulse text-emerald-400" aria-hidden="true" />
            <span>
              {restorePct !== null
                ? t("backgroundJobs.topBarRestoring", { pct: restorePct })
                : t("backgroundJobs.topBarRestoringActive")}
            </span>
          </button>
        )}

        <span
          className={`hidden shrink-0 items-center gap-1.5 whitespace-nowrap rounded-sm border px-2.5 py-1.5 font-mono text-[11px] xl:inline-flex ${
            eligibleDriveCount > 0
              ? "border-emerald-500/35 bg-emerald-500/12 text-emerald-300"
              : "border-white/10 bg-[#0F1117] text-zinc-400"
          }`}
        >
          <HardDrive className="h-3.5 w-3.5" aria-hidden="true" />
          {eligibleDriveCount > 0
            ? t("topBar.drivesConnected", { count: eligibleDriveCount })
            : t("topBar.noDrives")}
        </span>

        <button
          type="button"
          onClick={onOpenQuickDrawer}
          aria-label={t("console.quickDrawer.openButton")}
          className="inline-flex items-center gap-2 rounded-sm border border-white/12 bg-[#12151E] px-3 py-1.5 text-xs font-semibold text-zinc-200 hover:border-amber-400/60 hover:text-white"
        >
          <SlidersHorizontal className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
          <span className="hidden xl:inline">{t("console.quickDrawer.openButton")}</span>
          <GamepadGlyph
            button="menu"
            glyphStyle={glyphStyle}
            detectedFamily={controllerFamily}
          />
        </button>

        <button
          type="button"
          data-testid="exit-console-mode"
          onClick={onExitConsoleMode}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#12151E] px-3 py-1.5 text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
        >
          <Monitor className="h-3.5 w-3.5 text-zinc-400" aria-hidden="true" />
          <span>{t("console.exitToDesktop")}</span>
        </button>

        <div className="hidden items-center gap-2 pl-2 font-mono text-xs text-zinc-400 xl:flex">
          {hasGamepad && (
            <Gamepad2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          )}
          <span>{clock}</span>
        </div>
      </div>
    </header>
  );
});
