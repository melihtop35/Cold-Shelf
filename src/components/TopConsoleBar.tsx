import {
  Archive,
  Disc3,
  Gamepad2,
  HardDrive,
  HardDriveDownload,
  Layers,
  Library,
  Printer,
  RefreshCw,
  Settings,
} from "lucide-react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import type {
  BackgroundArchiveJob,
  BackgroundRestoreJob,
} from "../types/backgroundJobs";
import { localizeJobPhase } from "../utils/i18nFormat";
import type { AccountSyncProgress, AppInfo } from "../types/ipc";

export type NavSection = "library" | "shelf" | "media" | "print" | "settings";

export const NAV_ORDER: NavSection[] = ["library", "shelf", "media", "print", "settings"];

interface TopConsoleBarProps {
  activeSection: NavSection;
  onSelect: (section: NavSection) => void;
  eligibleDriveCount: number;
  metadataSync: { syncing: boolean; completed: number; total: number };
  accountSync?: AccountSyncProgress | null;
  archiveJob?: BackgroundArchiveJob | null;
  restoreJob?: BackgroundRestoreJob | null;
  onOpenArchiveJob?: () => void;
  onOpenRestoreJob?: () => void;
  onEnterConsoleMode?: () => void;
  appInfo?: AppInfo | null;
}

const ITEMS: Array<{ id: NavSection; labelKey: string; Icon: typeof Library }> = [
  { id: "library", labelKey: "nav.library", Icon: Library },
  { id: "shelf", labelKey: "nav.shelf", Icon: Layers },
  { id: "media", labelKey: "nav.media", Icon: HardDrive },
  { id: "print", labelKey: "nav.print", Icon: Printer },
  { id: "settings", labelKey: "nav.settings", Icon: Settings },
];

export const TopConsoleBar = memo(function TopConsoleBar({
  activeSection,
  onSelect,
  eligibleDriveCount,
  metadataSync,
  accountSync,
  archiveJob,
  restoreJob,
  onOpenArchiveJob,
  onOpenRestoreJob,
  onEnterConsoleMode,
  appInfo,
}: TopConsoleBarProps) {
  const { t } = useTranslation();
  const versionText = appInfo?.version?.trim();
  const badgeText = versionText ? `v${versionText}` : t("app.studioSubtitle");
  const archivePct =
    archiveJob?.progress && archiveJob.progress.totalBytes > 0
      ? Math.min(
          100,
          Math.round((archiveJob.progress.bytesProcessed / archiveJob.progress.totalBytes) * 100),
        )
      : null;
  const restorePct =
    restoreJob?.progress && restoreJob.progress.totalBytes > 0
      ? Math.min(
          100,
          Math.round((restoreJob.progress.bytesProcessed / restoreJob.progress.totalBytes) * 100),
        )
      : null;

  function stepTab(delta: number) {
    const idx = NAV_ORDER.indexOf(activeSection);
    const next = (idx + delta + NAV_ORDER.length) % NAV_ORDER.length;
    onSelect(NAV_ORDER[next]);
  }

  return (
    <header
      data-cs-part="topbar"
      className="sticky top-0 z-30 flex flex-wrap items-center justify-between gap-x-3 gap-y-2 border-b border-white/[0.1] bg-[color:var(--surface-base)]/98 px-3 py-2 lg:flex-nowrap lg:px-4"
    >
      {/* Left Hardware Wordmark */}
      <div data-cs-part="topbar-brand" className="order-1 flex shrink-0 items-center gap-2.5">
        <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-sm border border-amber-500/45 bg-amber-500/12 text-amber-400">
          <Disc3 className="h-4 w-4" aria-hidden="true" />
        </div>
        <div className="leading-none">
          <span className="block font-mono text-xs font-bold uppercase tracking-[0.22em] text-white">
            {t("app.name")}
          </span>
          <span
            className={`mt-0.5 block font-mono text-[10px] tracking-wider text-zinc-300 ${
              versionText ? "" : "uppercase"
            }`}
          >
            {badgeText}
          </span>
        </div>
      </div>

      {/* Center Console Tabs with LB/RB Indicators */}
      <nav
        data-cs-part="topbar-nav"
        aria-label={t("nav.ariaLabel")}
        className="order-3 flex w-full min-w-0 flex-nowrap items-center gap-1 rounded-md border border-white/[0.1] bg-[color:var(--surface-panel)] p-1 lg:order-2 lg:w-auto"
      >
        <button
          type="button"
          onClick={() => stepTab(-1)}
          aria-label={t("topBar.prevTabAria")}
          title={t("topBar.prevTabHint")}
          className="hidden shrink-0 whitespace-nowrap rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-2 py-1 font-mono text-[11px] font-semibold text-zinc-200 transition-colors hover:border-amber-400/60 hover:text-amber-300 sm:inline-flex"
        >
          {t("topBar.prevTabHint")}
        </button>

        <div className="flex min-w-0 flex-1 flex-nowrap items-center gap-0.5 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          {ITEMS.map(({ id, labelKey, Icon }) => {
            const active = activeSection === id;
            return (
              <button
                key={id}
                type="button"
                data-cs-part="topbar-tab"
                data-section={id}
                onClick={() => onSelect(id)}
                aria-current={active ? "page" : undefined}
                className={`inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-sm px-2.5 py-1.5 text-xs font-semibold transition-colors lg:px-3 ${
                  active
                    ? "border-b-2 border-amber-400 bg-[color:var(--surface-plate)] text-white"
                    : "border-b-2 border-transparent text-zinc-200 hover:bg-[color:var(--surface-plate)]/70 hover:text-white"
                }`}
              >
                <Icon
                  className={`h-3.5 w-3.5 shrink-0 ${active ? "text-amber-400" : "text-zinc-300"}`}
                  aria-hidden="true"
                />
                <span>{t(labelKey)}</span>
              </button>
            );
          })}
        </div>

        <button
          type="button"
          onClick={() => stepTab(1)}
          aria-label={t("topBar.nextTabAria")}
          title={t("topBar.nextTabHint")}
          className="hidden shrink-0 whitespace-nowrap rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-2 py-1 font-mono text-[11px] font-semibold text-zinc-200 transition-colors hover:border-amber-400/60 hover:text-amber-300 sm:inline-flex"
        >
          {t("topBar.nextTabHint")}
        </button>
      </nav>

      {/* Right Status Cluster */}
      <div data-cs-part="topbar-status" className="order-2 flex shrink-0 items-center gap-2 lg:order-3">
        {archiveJob?.status === "running" && (
          <button
            type="button"
            onClick={onOpenArchiveJob}
            title={
              archiveJob.progress?.phase
                ? `${archiveJob.label} — ${localizeJobPhase(t, archiveJob.progress.phase)}`
                : archiveJob.label
            }
            className="flex min-w-0 max-w-full flex-col gap-1 rounded-sm border border-amber-500/45 bg-amber-500/15 px-2.5 py-1 text-left font-mono text-[11px] text-amber-200 transition-colors hover:border-amber-400 hover:bg-amber-500/25"
          >
            <span className="inline-flex items-center gap-1.5">
              <Archive className="h-3 w-3 shrink-0 animate-pulse text-amber-400" aria-hidden="true" />
              <span className="truncate">
                {archivePct !== null
                  ? t("backgroundJobs.topBarArchiving", { pct: archivePct })
                  : t("backgroundJobs.topBarArchivingActive")}
              </span>
            </span>
            <div className="h-1 w-full overflow-hidden rounded-full bg-amber-950/60">
              {archivePct !== null ? (
                <div
                  className="h-full rounded-full bg-amber-400 transition-[width] duration-200 cold-progress-shimmer"
                  style={{ width: `${archivePct}%` }}
                />
              ) : (
                <div className="h-full rounded-full bg-amber-400 cold-progress-indeterminate" />
              )}
            </div>
          </button>
        )}

        {restoreJob?.status === "running" && (
          <button
            type="button"
            onClick={onOpenRestoreJob}
            title={
              restoreJob.progress?.phase
                ? `${restoreJob.label} — ${localizeJobPhase(t, restoreJob.progress.phase)}`
                : restoreJob.label
            }
            className="flex min-w-0 max-w-full flex-col gap-1 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-2.5 py-1 text-left font-mono text-[11px] text-emerald-200 transition-colors hover:border-emerald-400 hover:bg-emerald-500/25"
          >
            <span className="inline-flex items-center gap-1.5">
              <HardDriveDownload
                className="h-3 w-3 shrink-0 animate-pulse text-emerald-400"
                aria-hidden="true"
              />
              <span className="truncate">
                {restorePct !== null
                  ? t("backgroundJobs.topBarRestoring", { pct: restorePct })
                  : t("backgroundJobs.topBarRestoringActive")}
              </span>
            </span>
            <div className="h-1 w-full overflow-hidden rounded-full bg-emerald-950/60">
              {restorePct !== null ? (
                <div
                  className="h-full rounded-full bg-emerald-400 transition-[width] duration-200 cold-progress-shimmer"
                  style={{ width: `${restorePct}%` }}
                />
              ) : (
                <div className="h-full rounded-full bg-emerald-400 cold-progress-indeterminate" />
              )}
            </div>
          </button>
        )}

        {accountSync && (
          <div
            role="status"
            className="flex min-w-0 max-w-full flex-col gap-1 rounded-sm border border-sky-400/40 bg-sky-500/15 px-2.5 py-1 font-mono text-[11px] text-sky-200"
          >
            <span className="inline-flex items-center gap-1.5">
              <RefreshCw className="h-3 w-3 animate-spin" aria-hidden="true" />
              {t("topBar.accountSyncing", {
                store: t(`stores.${accountSync.store}`),
                count: accountSync.fetchedCount,
                pageText: accountSync.currentPage
                  ? t("topBar.accountSyncingPage", { page: accountSync.currentPage })
                  : "",
              })}
            </span>
            <div className="h-1 w-full overflow-hidden rounded-full bg-sky-950/60">
              <div className="h-full rounded-full bg-sky-400 cold-progress-indeterminate" />
            </div>
          </div>
        )}

        {metadataSync.syncing && metadataSync.total > 0 && (
          <div
            role="status"
            aria-live="polite"
            className="flex min-w-0 max-w-full flex-col gap-1 rounded-sm border border-amber-500/35 bg-amber-500/10 px-2.5 py-1 font-mono text-[11px] text-amber-300"
          >
            <span className="inline-flex items-center gap-1.5">
              <RefreshCw className="h-3 w-3 animate-spin" aria-hidden="true" />
              {t("topBar.metadataSyncing", {
                completed: metadataSync.completed,
                total: metadataSync.total,
              })}
            </span>
            <div className="h-1 w-full overflow-hidden rounded-full bg-amber-950/60">
              <div
                className="h-full rounded-full bg-amber-400 transition-[width] duration-200 cold-progress-shimmer"
                style={{
                  width: `${Math.min(100, Math.round((metadataSync.completed / metadataSync.total) * 100))}%`,
                }}
              />
            </div>
          </div>
        )}

        <span
          className={`hidden shrink-0 items-center gap-1.5 whitespace-nowrap rounded-sm border px-2.5 py-1 font-mono text-[11px] md:inline-flex ${
            eligibleDriveCount > 0
              ? "border-emerald-500/40 bg-emerald-500/12 text-emerald-200"
              : "border-white/15 bg-[color:var(--surface-panel)] text-zinc-200"
          }`}
        >
          <HardDrive className="h-3 w-3" aria-hidden="true" />
          {eligibleDriveCount > 0
            ? t("topBar.drivesConnected", { count: eligibleDriveCount })
            : t("topBar.noDrives")}
        </span>

        {onEnterConsoleMode && (
          <button
            type="button"
            data-testid="enter-console-mode"
            onClick={onEnterConsoleMode}
            title={t("console.enterHint")}
            className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/45 bg-amber-500/12 px-2.5 py-1 text-xs font-semibold text-amber-300 transition-colors hover:bg-amber-500 hover:text-zinc-950"
          >
            <Gamepad2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="hidden sm:inline">{t("console.enterButton")}</span>
          </button>
        )}
      </div>
    </header>
  );
});
