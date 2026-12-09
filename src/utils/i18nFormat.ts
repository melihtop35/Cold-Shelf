import type { TFunction } from "i18next";
import type {
  BestFitRecommendation,
  BundleScenario,
  ClassifiedStorageVolume,
  JobProgressEvent,
  MediaRecommendation,
  Platform,
  RestoreResult,
  ShelfHealthReport,
  ShelfRepairReport,
  StorageBusType,
  StoreKind,
} from "../types/ipc";
import { formatBytes } from "../types/ipc";

export function getIntlLocale(lang: string): string {
  const language = lang.trim().toLowerCase().split("-")[0];
  const locales: Record<string, string> = {
    en: "en-US",
    tr: "tr-TR",
    es: "es-ES",
    fr: "fr-FR",
    de: "de-DE",
    pt: "pt-BR",
    zh: "zh-CN",
    ru: "ru-RU",
    ja: "ja-JP",
    ar: "ar-SA",
  };
  return locales[language] ?? "en-US";
}

export function formatLocaleDate(iso: string, lang: string): string {
  try {
    return new Date(iso).toLocaleDateString(getIntlLocale(lang));
  } catch {
    return iso;
  }
}

export function formatLocaleDateTime(iso: string, lang: string): string {
  try {
    return new Date(iso).toLocaleString(getIntlLocale(lang));
  } catch {
    return iso;
  }
}

export function localizePlatform(t: TFunction, platform: Platform): string {
  return platform === "windows" ? t("app.platformWindows") : t("app.platformLinux");
}

export function localizeBusType(t: TFunction, busType: StorageBusType): string {
  return t(`views.media.busTypes.${busType}`, {
    defaultValue: busType.toUpperCase(),
  });
}

export function localizeEligibilityReason(
  t: TFunction,
  volume: Pick<ClassifiedStorageVolume, "eligibility" | "busType" | "eligibilityReason">,
): string {
  const bus = localizeBusType(t, volume.busType);
  return t(`views.media.eligibilityReasons.${volume.eligibility}`, {
    bus,
    defaultValue: volume.eligibilityReason,
  });
}

export function localizeBestFitFallback(
  t: TFunction,
  bestFit: Pick<BestFitRecommendation, "candidates" | "fallbackReason">,
): string {
  if (!bestFit.fallbackReason) return "";
  const hasEligible = bestFit.candidates.some(
    (c) => c.volume.eligibility === "eligible_removable",
  );
  return hasEligible
    ? t("views.archive.fallbackTooSmall")
    : t("views.archive.fallbackNoDrives");
}

export function localizeMediaRecommendationLabel(
  t: TFunction,
  rec: Pick<MediaRecommendation, "preset" | "label" | "isOptical">,
): string {
  if (rec.isOptical) {
    switch (rec.preset) {
      case "cd_700":
        return "CD-R (700 MB)";
      case "dvd5":
        return "DVD-R / DVD+R (4.7 GB)";
      case "dvd9":
        return "DVD-R DL (8.5 GB)";
      case "bd25":
        return "BD-R (25 GB)";
      case "bd50":
        return "BD-R DL (50 GB)";
      default:
        return rec.label;
    }
  }
  const ssdMatch = /^(\d+\s+(?:GB|TB))\s+External SSD \/ SD$/i.exec(rec.label.trim());
  if (ssdMatch) {
    return t("views.archive.mediaLabels.externalSsdSd", { size: ssdMatch[1] });
  }
  const hddMatch = /^(\d+\s+(?:GB|TB))\s+External HDD \/ SSD$/i.exec(rec.label.trim());
  if (hddMatch) {
    return t("views.archive.mediaLabels.externalHddSsd", { size: hddMatch[1] });
  }
  if (/^2 TB\+\s+External HDD \/ SSD$/i.test(rec.label.trim())) {
    return t("views.archive.mediaLabels.externalHddSsd2Tb");
  }
  return rec.label;
}

export function localizeBundleScenario(
  t: TFunction,
  scenario: BundleScenario,
  targetLabel?: string,
): { title: string; description: string; suggestedVaultLabel: string } {
  const count = scenario.games.length;
  const anchor = scenario.games.find((g) => g.isAnchor) ?? scenario.games[0];
  const firstStore: StoreKind | undefined = scenario.games[0]?.game.store;
  const storeName = firstStore ? t(`stores.${firstStore}`, { defaultValue: firstStore }) : "";

  if (scenario.id.startsWith("auto-same-store")) {
    return {
      title: t("views.archive.scenarios.autoSameStoreTitle", { store: storeName }),
      description: t("views.archive.scenarios.autoSameStoreDesc", { count, store: storeName }),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelPrefix", { name: storeName }),
    };
  }

  if (scenario.id === "auto-best-fit") {
    return {
      title: t("views.archive.scenarios.autoBestFitTitle"),
      description: t("views.archive.scenarios.autoBestFitDesc"),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelMaxFit", {
        target: targetLabel ?? scenario.suggestedVaultLabel.replace(/^Vault\s*-\s*/i, ""),
      }),
    };
  }

  if (scenario.id === "auto-max-count") {
    return {
      title: t("views.archive.scenarios.autoMaxCountTitle", { count }),
      description: t("views.archive.scenarios.autoMaxCountDesc"),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelCount", { count }),
    };
  }

  if (scenario.id === "auto-franchise" && scenario.title.endsWith(" Vault")) {
    const label = scenario.title.slice(0, -" Vault".length);
    return {
      title: t("views.archive.scenarios.autoFranchiseTitle", { label }),
      description: t("views.archive.scenarios.autoFranchiseDesc"),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelPrefix", { name: label }),
    };
  }

  if (scenario.id === "companion-best-fit") {
    return {
      title: t("views.archive.scenarios.companionBestFitTitle"),
      description: t("views.archive.scenarios.companionBestFitDesc"),
      suggestedVaultLabel: scenario.suggestedVaultLabel,
    };
  }

  if (scenario.id === "companion-max-count") {
    return {
      title: t("views.archive.scenarios.companionMaxCountTitle", { count }),
      description: t("views.archive.scenarios.companionMaxCountDesc"),
      suggestedVaultLabel: scenario.suggestedVaultLabel,
    };
  }

  if (scenario.id === "companion-same-store") {
    return {
      title: t("views.archive.scenarios.companionSameStoreTitle", { store: storeName }),
      description: t("views.archive.scenarios.companionSameStoreDesc", { store: storeName }),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelPrefix", { name: storeName }),
    };
  }

  if (
    scenario.id === "companion-franchise" &&
    scenario.title.endsWith(" Collection Bundle")
  ) {
    const label = scenario.title.slice(0, -" Collection Bundle".length);
    return {
      title: t("views.archive.scenarios.companionFranchiseTitle", { label }),
      description: t("views.archive.scenarios.companionFranchiseDesc", {
        anchor: anchor?.game.title ?? "",
        count: Math.max(0, count - 1),
      }),
      suggestedVaultLabel: t("views.archive.scenarios.vaultLabelPrefix", { name: label }),
    };
  }

  return {
    title: scenario.title,
    description: scenario.description,
    suggestedVaultLabel: scenario.suggestedVaultLabel,
  };
}

export function localizeJobPhase(t: TFunction, phase: string): string {
  return t(`views.archive.phases.${phase}`, { defaultValue: phase });
}

const FILE_COUNT_JOB_PHASES = new Set([
  "preparing_backup",
  "backing_up_and_installing",
  "registering_store",
  "cleaning_workspace",
  "rolling_back",
  "verifying_staged",
]);

export function isFileCountJobPhase(phase: string): boolean {
  return FILE_COUNT_JOB_PHASES.has(phase);
}

export function formatJobProgressSummary(
  t: TFunction,
  progress: Pick<
    JobProgressEvent,
    "phase" | "bytesProcessed" | "totalBytes" | "bytesPerSec" | "etaSeconds"
  >,
): string {
  if (isFileCountJobPhase(progress.phase)) {
    return `${progress.bytesProcessed} / ${progress.totalBytes} ${t("common.filesUnit")}`;
  }
  if (progress.bytesPerSec > 0) {
    return t("views.archive.progressStats", {
      processed: formatBytes(progress.bytesProcessed),
      total: formatBytes(progress.totalBytes),
      speed: formatBytes(progress.bytesPerSec),
      eta: formatDuration(t, progress.etaSeconds),
    });
  }
  return `${formatBytes(progress.bytesProcessed)} / ${formatBytes(progress.totalBytes)}`;
}

export function formatDuration(
  t: TFunction,
  totalSeconds: number | null | undefined,
): string {
  if (totalSeconds === null || totalSeconds === undefined || !Number.isFinite(totalSeconds) || totalSeconds < 0) {
    return t("common.calculating");
  }
  const rounded = Math.max(0, Math.round(totalSeconds));
  const hours = Math.floor(rounded / 3600);
  const minutes = Math.floor((rounded % 3600) / 60);
  const seconds = rounded % 60;

  const parts: string[] = [];
  if (hours > 0) {
    parts.push(t("common.duration.hours", { count: hours }));
  }
  if (minutes > 0) {
    parts.push(t("common.duration.minutes", { count: minutes }));
  }
  if (seconds > 0 || parts.length === 0) {
    parts.push(t("common.duration.seconds", { count: seconds }));
  }
  return parts.join(" ");
}

export function localizeAuthMode(t: TFunction, mode: string): string {
  return t(`views.settings.accounts.authModes.${mode}`, { defaultValue: mode });
}

const DEFAULT_ACCOUNT_SUFFIX_RE =
  /^(GOG|Epic|Amazon|EA|Ubisoft|Xbox|PlayStation|Steam)\s+Account$/i;

export function localizeAccountLabel(
  t: TFunction,
  store: StoreKind,
  label: string | null,
): string {
  const storeName = t(`stores.${store}`);
  if (!label || DEFAULT_ACCOUNT_SUFFIX_RE.test(label.trim())) {
    return t("views.settings.accounts.defaultAccountLabel", { store: storeName });
  }
  return label;
}

export function localizeMetadataProvider(t: TFunction, provider: string): string {
  return t(`fixMatch.providers.${provider}`, { defaultValue: provider });
}

export function localizeBuildVersion(t: TFunction, buildVersion: string): string {
  const normalized = buildVersion.trim().toLowerCase();
  if (normalized === "unknown" || normalized === "") return t("common.unknown");
  if (normalized === "cloud") return t("views.library.copyStatusCloud");
  return buildVersion;
}

const ISO_PRESET_LABEL_RE = /^ISO\s*\((.+)\)$/i;

export function localizeMediaLabel(t: TFunction, mediaLabel: string): string {
  const isoMatch = ISO_PRESET_LABEL_RE.exec(mediaLabel.trim());
  if (isoMatch) {
    const inner = isoMatch[1].trim().toLowerCase();
    const presetMap: Record<string, string> = {
      singledrive: t("views.archive.presets.single_drive"),
      cd700: "CD-R",
      dvd5: "DVD-5",
      dvd9: "DVD-9",
      bd25: "BD-25",
      bd50: "BD-50",
    };
    const mapped = presetMap[inner];
    return mapped ? `ISO (${mapped})` : mediaLabel;
  }
  return mediaLabel;
}

export function localizeHealthMessage(t: TFunction, report: ShelfHealthReport): string {
  const required = report.totalDataShards;
  const healthy =
    required +
    report.totalParityShards -
    report.damagedDataShards.length -
    report.damagedParityShards.length;

  switch (report.status) {
    case "no_parity_data":
      return t("views.media.healthMessages.no_parity_data");
    case "healthy":
      return t("views.media.healthMessages.healthy", {
        data: report.totalDataShards,
        parity: report.totalParityShards,
      });
    case "damaged_repairable":
      return t("views.media.healthMessages.damaged_repairable", {
        damagedData: report.damagedDataShards.length,
        damagedParity: report.damagedParityShards.length,
        healthy,
        required,
      });
    case "damaged_unrepairable":
      return t("views.media.healthMessages.damaged_unrepairable", {
        healthy,
        required,
      });
    default:
      return report.message;
  }
}

export function localizeRepairMessage(t: TFunction, report: ShelfRepairReport): string {
  if (!report.repaired && report.repairedDataShards === 0 && report.repairedParityShards === 0) {
    return report.finalStatus === "healthy"
      ? t("views.media.healthMessages.repairAlreadyHealthy")
      : report.message;
  }
  return t("views.media.healthMessages.repairSuccess", {
    data: report.repairedDataShards,
    parity: report.repairedParityShards,
  });
}

function inferStoreFromLaunchUri(uri?: string | null): StoreKind | null {
  if (!uri) return null;
  if (uri.startsWith("steam://")) return "steam";
  if (uri.startsWith("com.epicgames.launcher://")) return "epic";
  if (uri.startsWith("goggalaxy://")) return "gog";
  if (uri.startsWith("amazon-games://")) return "amazon";
  if (uri.startsWith("origin2://")) return "ea";
  if (uri.startsWith("uplay://")) return "ubisoft";
  if (uri.startsWith("msxbox://")) return "xbox";
  return null;
}

export function localizeRestorePostAction(
  t: TFunction,
  result: RestoreResult,
  store?: StoreKind | null,
): string {
  if (!result.postAction) return "";
  const effectiveStore: StoreKind | null =
    store ?? inferStoreFromLaunchUri(result.postAction.launchUri);
  const status = result.postAction.registrationStatus;

  if (status === "registered" && effectiveStore) {
    return t(`views.restore.postActionsRegistered.${effectiveStore}`, {
      title: result.gameTitle,
      dest: result.destinationDir,
      defaultValue: t(`views.restore.postActions.${effectiveStore}`, {
        title: result.gameTitle,
        dest: result.destinationDir,
        defaultValue: result.postAction.message,
      }),
    });
  }

  if (status === "requires_elevation") {
    if (effectiveStore) {
      return t(`views.restore.postActionsElevation.${effectiveStore}`, {
        title: result.gameTitle,
        dest: result.destinationDir,
        defaultValue: t("views.restore.postActionsElevation.default", {
          title: result.gameTitle,
          dest: result.destinationDir,
          defaultValue: result.postAction.message,
        }),
      });
    }
    return t("views.restore.postActionsElevation.default", {
      title: result.gameTitle,
      dest: result.destinationDir,
      defaultValue: result.postAction.message,
    });
  }

  if (effectiveStore) {
    return t(`views.restore.postActions.${effectiveStore}`, {
      title: result.gameTitle,
      dest: result.destinationDir,
      defaultValue: result.postAction.message,
    });
  }
  return result.postAction.message;
}
