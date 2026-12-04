import { Disc3, HardDrive, HardDriveDownload, RefreshCw, ShieldCheck } from "lucide-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../../hooks/useGamepad";
import type { BackgroundRestoreJob } from "../../types/backgroundJobs";
import {
  formatBytes,
  type ControllerGlyphStyle,
  type StorageDeviceDto,
  type StoreKind,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { activateFocusedElement, moveSpatialFocus, scrollActiveScope } from "../../utils/gamepadSpatialNav";
import { triggerFeedback } from "../../utils/haptics";
import { localizeBusType } from "../../utils/i18nFormat";
import { matchManifestGame, matchVaultGame, resolveCoverArtPath } from "../../utils/ritualArtwork";
import { StoreIcon } from "../StoreIcon";
import { GamepadGlyph } from "./GamepadGlyph";

interface ConsoleMediaViewProps {
  devices: StorageDeviceDto[];
  unifiedGames: UnifiedGameEntry[];
  restoreJob?: BackgroundRestoreJob | null;
  gamepadEnabled: boolean;
  glyphStyle?: ControllerGlyphStyle;
  controllerFamily?: ControllerFamily;
  onRefreshDevices: () => void;
  onRestoreArchivePath: (path: string) => void;
  onOpenRestoreJob: () => void;
}

export interface DetectedArchiveCardItem {
  id: string;
  title: string;
  store: StoreKind;
  mountPath: string;
  restorePath: string;
  driveLabel: string;
  compressedBytes: number;
  originalBytes: number;
  volumeLabel: string;
  coverPath: string | null;
}

const KNOWN_STORES = new Set<StoreKind>([
  "steam",
  "gog",
  "epic",
  "amazon",
  "ea",
  "ubisoft",
  "xbox",
  "playstation",
  "manual",
]);

function normalizeStore(raw: string): StoreKind {
  return KNOWN_STORES.has(raw as StoreKind) ? (raw as StoreKind) : "manual";
}

export function extractDetectedArchives(
  devices: StorageDeviceDto[],
  unifiedGames: UnifiedGameEntry[],
): DetectedArchiveCardItem[] {
  const items: DetectedArchiveCardItem[] = [];
  for (const dev of devices) {
    if (dev.manifest) {
      const matched = matchManifestGame(dev.manifest, unifiedGames);
      items.push({
        id: `${dev.mountPath}:${dev.manifest.archiveId}`,
        title: dev.manifest.gameTitle,
        store: normalizeStore(dev.manifest.store),
        mountPath: dev.mountPath,
        restorePath: dev.manifest.archivePath || dev.mountPath,
        driveLabel: dev.label || dev.mountPath,
        compressedBytes: dev.manifest.compressedSizeBytes,
        originalBytes: dev.manifest.originalSizeBytes,
        volumeLabel: `${dev.manifest.volumeIndex}/${dev.manifest.totalVolumes}`,
        coverPath: resolveCoverArtPath(null, matched),
      });
    }
    if (dev.vault && dev.vault.games.length > 0) {
      for (const vg of dev.vault.games) {
        const matched = matchVaultGame(vg, unifiedGames);
        items.push({
          id: `${dev.mountPath}:${vg.archiveId}`,
          title: vg.title,
          store: vg.store,
          mountPath: dev.mountPath,
          restorePath: vg.fullPath,
          driveLabel: `${dev.label || dev.mountPath} · ${dev.vault.vaultLabel}`,
          compressedBytes: vg.compressedSizeBytes,
          originalBytes: vg.originalSizeBytes,
          volumeLabel: dev.vault.vaultLabel,
          coverPath: resolveCoverArtPath(null, matched),
        });
      }
    }
  }
  return items;
}

export function ConsoleMediaView({
  devices,
  unifiedGames,
  restoreJob,
  gamepadEnabled,
  glyphStyle = "auto",
  controllerFamily = "xbox",
  onRefreshDevices,
  onRestoreArchivePath,
  onOpenRestoreJob,
}: ConsoleMediaViewProps) {
  const { t } = useTranslation();

  const detectedArchives = useMemo(
    () => extractDetectedArchives(devices, unifiedGames),
    [devices, unifiedGames],
  );

  const removableDrives = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable"),
    [devices],
  );

  useGamepad(
    (action) => {
      if (action === "scroll_up") {
        scrollActiveScope(-110);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(110);
        return true;
      }
      if (action === "secondary") {
        triggerFeedback("confirm");
        onRefreshDevices();
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action);
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "confirm") {
        return activateFocusedElement();
      }
      return false;
    },
    { priority: 55, enabled: gamepadEnabled },
  );

  const restorePct =
    restoreJob?.progress && restoreJob.progress.totalBytes > 0
      ? Math.min(
          100,
          Math.round((restoreJob.progress.bytesProcessed / restoreJob.progress.totalBytes) * 100),
        )
      : null;

  return (
    <div className="space-y-6">
      <div className="console-chamfer flex flex-wrap items-center justify-between gap-4 border border-white/[0.1] bg-[#0E1017]/92 p-6">
        <div>
          <p className="font-mono text-[11px] uppercase tracking-[0.2em] text-amber-400">
            {t("console.media.kicker")}
          </p>
          <h2 className="mt-1 text-2xl font-black tracking-tight text-white">
            {t("console.media.title")}
          </h2>
          <p className="mt-1 text-sm text-zinc-400">{t("console.media.subtitle")}</p>
        </div>

        <button
          type="button"
          onClick={() => {
            triggerFeedback("confirm");
            onRefreshDevices();
          }}
          className="console-chamfer-sm inline-flex items-center gap-2 bg-amber-500 px-5 py-2.5 text-xs font-black uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
        >
          <GamepadGlyph
            button="secondary"
            glyphStyle={glyphStyle}
            detectedFamily={controllerFamily}
            size={16}
          />
          <RefreshCw className="h-4 w-4" aria-hidden="true" />
          <span>{t("console.media.scanDrives")}</span>
        </button>
      </div>

      {restoreJob?.status === "running" && (
        <button
          type="button"
          onClick={onOpenRestoreJob}
          className="flex w-full flex-col gap-2 rounded-md border border-emerald-500/45 bg-emerald-500/12 p-5 text-left hover:bg-emerald-500/18"
        >
          <div className="flex items-center justify-between gap-3">
            <span className="inline-flex items-center gap-2 text-sm font-bold text-emerald-300">
              <HardDriveDownload className="h-4 w-4 animate-pulse" aria-hidden="true" />
              {restoreJob.label}
            </span>
            <span className="font-mono text-xs font-bold text-emerald-200">
              {restorePct !== null ? `${restorePct}%` : t("common.loading")}
            </span>
          </div>
          <div className="h-2 w-full overflow-hidden rounded-full bg-emerald-950/70">
            <div
              className="h-full rounded-full bg-emerald-400 transition-[width] duration-200"
              style={{ width: `${restorePct ?? 35}%` }}
            />
          </div>
        </button>
      )}

      {detectedArchives.length > 0 ? (
        <section className="space-y-3">
          <h3 className="font-mono text-xs font-bold uppercase tracking-wider text-zinc-400">
            {t("console.media.detectedHeading", { count: detectedArchives.length })}
          </h3>
          <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            {detectedArchives.map((item) => (
              <DetectedArchiveTile
                key={item.id}
                item={item}
                glyphStyle={glyphStyle}
                controllerFamily={controllerFamily}
                onInstall={() => {
                  triggerFeedback("confirm");
                  onRestoreArchivePath(item.restorePath);
                }}
              />
            ))}
          </div>
        </section>
      ) : (
        <div className="rounded-md border border-dashed border-white/15 bg-[#0E1017]/90 p-12 text-center">
          <Disc3 className="mx-auto h-10 w-10 text-amber-400/80" aria-hidden="true" />
          <h3 className="mt-4 text-lg font-bold text-white">
            {t("console.media.emptyTitle")}
          </h3>
          <p className="mx-auto mt-1.5 max-w-lg text-sm text-zinc-400">
            {t("console.media.emptyBody")}
          </p>
        </div>
      )}

      {removableDrives.length > 0 && (
        <section className="space-y-3">
          <h3 className="font-mono text-xs font-bold uppercase tracking-wider text-zinc-400">
            {t("console.media.connectedHardwareHeading", { count: removableDrives.length })}
          </h3>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {removableDrives.map((dev) => (
              <div
                key={dev.mountPath}
                className="flex items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[#0E1017] px-4 py-3"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <HardDrive className="h-5 w-5 shrink-0 text-emerald-400" aria-hidden="true" />
                  <div className="min-w-0">
                    <p className="truncate text-sm font-bold text-white">
                      {dev.label || dev.mountPath}
                    </p>
                    <p className="truncate font-mono text-[11px] text-zinc-400">
                      {dev.mountPath} · {localizeBusType(t, dev.busType)} · {dev.fileSystem}
                    </p>
                  </div>
                </div>
                <span className="shrink-0 font-mono text-xs text-zinc-300">
                  {formatBytes(dev.freeBytes)}
                </span>
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}

function DetectedArchiveTile({
  item,
  glyphStyle,
  controllerFamily,
  onInstall,
}: {
  item: DetectedArchiveCardItem;
  glyphStyle: ControllerGlyphStyle;
  controllerFamily: ControllerFamily;
  onInstall: () => void;
}) {
  const { t } = useTranslation();
  const coverUrl = useCachedImageDataUrl(item.coverPath);

  return (
    <article className="console-card-tile console-chamfer flex flex-col overflow-hidden border bg-[#0E1017]/95">
      <div className="flex flex-1 gap-4 p-4">
        <div className="h-28 w-20 shrink-0 overflow-hidden rounded-xs border border-white/15 bg-[#151822]">
          {coverUrl ? (
            <img src={coverUrl} alt={item.title} className="h-full w-full object-cover" />
          ) : (
            <div className="flex h-full w-full items-center justify-center">
              <Disc3 className="h-7 w-7 text-amber-400/70" aria-hidden="true" />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1 space-y-1.5">
          <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-amber-300">
            <StoreIcon store={item.store} size={12} />
            <span>{t(`stores.${item.store}`)}</span>
            <span className="ml-auto inline-flex items-center gap-1 text-emerald-300">
              <ShieldCheck className="h-3 w-3" aria-hidden="true" />
              BLAKE3
            </span>
          </div>
          <h4 className="line-clamp-2 text-base font-extrabold text-white">{item.title}</h4>
          <p className="truncate font-mono text-[11px] text-zinc-400">{item.driveLabel}</p>
          <p className="font-mono text-[11px] text-zinc-300">
            {formatBytes(item.compressedBytes)} ({item.volumeLabel})
          </p>
        </div>
      </div>

      <button
        type="button"
        onClick={onInstall}
        className="flex w-full items-center justify-center gap-2 border-t border-white/[0.08] bg-emerald-500/18 px-4 py-3 text-xs font-black uppercase tracking-wider text-emerald-200 transition-colors hover:bg-emerald-500 hover:text-zinc-950"
      >
        <GamepadGlyph
          button="confirm"
          glyphStyle={glyphStyle}
          detectedFamily={controllerFamily}
          size={16}
        />
        <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
        <span>{t("console.media.installButton")}</span>
      </button>
    </article>
  );
}
