import type {
  BestFitRecommendation,
  DeviceCandidateEvaluation,
  MediaPreset,
  MediaRecommendation,
  StorageDeviceDto,
} from "../../types/ipc";

export const DATA_SHARDS = 16;
const MIN_OVERHEAD_MARGIN_BYTES = 16 * 1024 * 1024;
const MIB = 1024 * 1024;

export type MediaFeasibilityTier =
  | "optimal"
  | "ideal"
  | "acceptable"
  | "caution"
  | "impractical";

export interface FeasibleMediaRecommendation extends MediaRecommendation {
  tier: MediaFeasibilityTier;
  disabled: boolean;
}

export interface EffectiveArchiveSizing {
  baseCompressedBytes: number;
  extrasBytes: number;
  parityBytes: number;
  totalEstimatedBytes: number;
  effectiveRatio: number;
  requiredBytesWithMargin: number;
  recommendedMountPath: string | null;
  recommendedLabel: string | null;
  candidates: DeviceCandidateEvaluation[];
  recommendations: FeasibleMediaRecommendation[];
}

export type SmartParityReason =
  | "auto_enabled"
  | "tight_space"
  | "no_fitting_drive";

export interface SmartParityDecision {
  autoEnable: boolean;
  reason: SmartParityReason;
  parityOverheadBytes: number;
}

export function computeParityShards(pct: number): number {
  const clamped = Math.min(100, Math.max(5, Math.round(pct)));
  return Math.min(64, Math.max(2, Math.ceil((DATA_SHARDS * clamped) / 100)));
}

export function effectiveParityPct(pct: number): number {
  return (computeParityShards(pct) / DATA_SHARDS) * 100;
}

export function estimateParityBytes(payloadBytes: number, pct: number): number {
  if (payloadBytes <= 0) return 0;
  return Math.ceil((payloadBytes * computeParityShards(pct)) / DATA_SHARDS);
}

/** Discrete parity slider stops mapping 1-to-1 to 2..8 parity shards out of 16 (12.5%..50.0%). */
export const PARITY_SLIDER_STOPS = [10, 15, 25, 30, 35, 40, 50] as const;

export function parityPctToStopIndex(pct: number): number {
  const targetShards = computeParityShards(pct);
  let bestIdx = 0;
  let bestDiff = Number.POSITIVE_INFINITY;
  for (let i = 0; i < PARITY_SLIDER_STOPS.length; i += 1) {
    const diff = Math.abs(computeParityShards(PARITY_SLIDER_STOPS[i]) - targetShards);
    if (diff < bestDiff) {
      bestDiff = diff;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function stopIndexToParityPct(index: number): number {
  const clamped = Math.min(PARITY_SLIDER_STOPS.length - 1, Math.max(0, Math.round(index)));
  return PARITY_SLIDER_STOPS[clamped];
}

export function maxFittingParityPct(
  baseCompressedBytes: number,
  extrasBytes: number,
  driveFreeBytes: number,
): number | null {
  const safeExtras = Math.max(0, extrasBytes);
  for (let i = PARITY_SLIDER_STOPS.length - 1; i >= 0; i -= 1) {
    const pct = PARITY_SLIDER_STOPS[i];
    const parity = estimateParityBytes(baseCompressedBytes, pct);
    const total = baseCompressedBytes + safeExtras + parity;
    const req = total + computeMargin(total);
    if (driveFreeBytes >= req) {
      return pct;
    }
  }
  return null;
}

export function classifyMediaFeasibility(
  isOptical: boolean,
  unitsRequired: number,
): { tier: MediaFeasibilityTier; disabled: boolean } {
  if (!isOptical) {
    return { tier: "optimal", disabled: false };
  }
  if (unitsRequired <= 2) {
    return { tier: "ideal", disabled: false };
  }
  if (unitsRequired <= 4) {
    return { tier: "acceptable", disabled: false };
  }
  if (unitsRequired <= 8) {
    return { tier: "caution", disabled: false };
  }
  return { tier: "impractical", disabled: true };
}

const FLASH_TIERS: ReadonlyArray<{ cap: number; label: string }> = [
  { cap: 8 * 1_000_000_000, label: "8 GB USB / MicroSD" },
  { cap: 16 * 1_000_000_000, label: "16 GB USB / MicroSD" },
  { cap: 32 * 1_000_000_000, label: "32 GB USB / MicroSD" },
  { cap: 64 * 1_000_000_000, label: "64 GB USB / MicroSD" },
  { cap: 128 * 1_000_000_000, label: "128 GB USB / MicroSD" },
  { cap: 256 * 1_000_000_000, label: "256 GB USB / MicroSD" },
  { cap: 512 * 1_000_000_000, label: "512 GB External SSD / SD" },
  { cap: 1_000_000_000_000, label: "1 TB External HDD / SSD" },
];

const OPTICAL_TIERS: ReadonlyArray<{
  preset: MediaPreset;
  label: string;
  usableBytes: number;
}> = [
  { preset: "cd_700", label: "CD-R (700 MB)", usableBytes: 665 * MIB },
  { preset: "dvd5", label: "DVD-R / DVD+R (4.7 GB)", usableBytes: 4_400 * MIB },
  { preset: "dvd9", label: "DVD-R DL (8.5 GB)", usableBytes: 8_050 * MIB },
  { preset: "bd25", label: "BD-R (25 GB)", usableBytes: 23_700 * MIB },
  { preset: "bd50", label: "BD-R DL (50 GB)", usableBytes: 47_500 * MIB },
];

function computeMargin(totalBytes: number): number {
  return Math.max(MIN_OVERHEAD_MARGIN_BYTES, Math.floor(totalBytes / 50));
}

export function isTightCapacityMargin(
  freeBytes: number,
  requiredBytesWithMargin: number,
  totalEstimatedBytes: number,
): boolean {
  if (freeBytes < requiredBytesWithMargin) return false;
  const remaining = freeBytes - requiredBytesWithMargin;
  const criticalHeadroom =
    totalEstimatedBytes >= 4 * 1024 * 1024 * 1024
      ? Math.max(512 * MIB, Math.floor(totalEstimatedBytes * 0.05))
      : Math.max(64 * MIB, Math.floor(totalEstimatedBytes * 0.05));
  return remaining < criticalHeadroom;
}

export function computeEffectiveArchiveSizing(
  bestFit: BestFitRecommendation,
  extrasBytes: number,
  enableParity: boolean,
  parityPct: number,
): EffectiveArchiveSizing {
  const safeExtras = Math.max(0, extrasBytes);
  const baseCompressedBytes = bestFit.advisor.estimatedCompressedBytes;
  const parityBytes = enableParity ? estimateParityBytes(baseCompressedBytes, parityPct) : 0;
  const totalEstimatedBytes = baseCompressedBytes + safeExtras + parityBytes;
  const requiredBytesWithMargin = totalEstimatedBytes + computeMargin(totalEstimatedBytes);

  const original = bestFit.advisor.originalBytes;
  const effectiveRatio = original > 0 ? totalEstimatedBytes / original : bestFit.advisor.estimatedRatio;

  const eligibleFitting = bestFit.candidates
    .filter((c) => c.volume.eligibility === "eligible_removable")
    .filter((c) => c.volume.freeBytes >= requiredBytesWithMargin)
    .sort((a, b) => {
      if (a.volume.freeBytes !== b.volume.freeBytes) {
        return a.volume.freeBytes - b.volume.freeBytes;
      }
      return a.volume.totalBytes - b.volume.totalBytes;
    });

  const bestCandidate = eligibleFitting[0] ?? null;
  const recommendedMountPath =
    bestFit.candidates.length === 0
      ? bestFit.recommendedMountPath
      : (bestCandidate?.volume.mountPath ?? null);
  const recommendedLabel =
    bestFit.candidates.length === 0
      ? bestFit.recommendedLabel
      : (bestCandidate?.volume.label ?? null);

  const candidates: DeviceCandidateEvaluation[] = bestFit.candidates.map((cand) => {
    const isEligible = cand.volume.eligibility === "eligible_removable";
    const fits = isEligible && cand.volume.freeBytes >= requiredBytesWithMargin;
    const isBest =
      recommendedMountPath !== null && cand.volume.mountPath === recommendedMountPath;
    return {
      volume: cand.volume,
      fitsSingleMedium: fits,
      isRecommendedBestFit: isBest,
      remainingAfterArchiveBytes: fits
        ? Math.max(0, cand.volume.freeBytes - requiredBytesWithMargin)
        : null,
    };
  });

  const flashMatch = FLASH_TIERS.find(
    (tier) => totalEstimatedBytes <= Math.floor(tier.cap * 0.92),
  );
  const flashRec: FeasibleMediaRecommendation = {
    preset: "single_drive",
    label: flashMatch ? flashMatch.label : "2 TB+ External HDD / SSD",
    unitsRequired: 1,
    fitsComfortably: true,
    isOptical: false,
    ...classifyMediaFeasibility(false, 1),
  };

  const parityScale = enableParity
    ? (DATA_SHARDS + computeParityShards(parityPct)) / DATA_SHARDS
    : 1;
  // Extras are stored on volume 1 only, while payload + parity span across optical volumes.
  const opticalTotalBytes = totalEstimatedBytes;

  const opticalRecs: FeasibleMediaRecommendation[] = OPTICAL_TIERS.map((tier) => {
    const effectiveDiscBudget = Math.max(1, Math.floor(tier.usableBytes / parityScale));
    const unitsRequired =
      opticalTotalBytes <= 0
        ? 1
        : Math.max(
            1,
            Math.ceil((baseCompressedBytes + safeExtras) / effectiveDiscBudget),
          );
    const { tier: feasibilityTier, disabled } = classifyMediaFeasibility(true, unitsRequired);
    return {
      preset: tier.preset,
      label: tier.label,
      unitsRequired,
      fitsComfortably: unitsRequired <= 4,
      isOptical: true,
      tier: feasibilityTier,
      disabled,
    };
  });

  return {
    baseCompressedBytes,
    extrasBytes: safeExtras,
    parityBytes,
    totalEstimatedBytes,
    effectiveRatio,
    requiredBytesWithMargin,
    recommendedMountPath,
    recommendedLabel,
    candidates,
    recommendations: [flashRec, ...opticalRecs],
  };
}

export function mergeLiveDevicesIntoBestFit(
  bestFit: BestFitRecommendation,
  liveDevices: StorageDeviceDto[],
): BestFitRecommendation {
  const required = bestFit.requiredBytesWithMargin;
  const eligible = liveDevices.filter((v) => v.eligibility === "eligible_removable");
  const eligibleFitting = eligible
    .filter((v) => v.freeBytes >= required)
    .sort((a, b) => {
      if (a.freeBytes !== b.freeBytes) {
        return a.freeBytes - b.freeBytes;
      }
      return a.totalBytes - b.totalBytes;
    });

  const best = eligibleFitting[0] ?? null;
  const recommendedMountPath = best?.mountPath ?? null;
  const recommendedLabel = best?.label ?? null;
  const fallbackReason =
    recommendedMountPath !== null
      ? null
      : eligible.length > 0
        ? "No connected removable drive has enough free space."
        : "No eligible removable drives connected.";

  const candidates: DeviceCandidateEvaluation[] = liveDevices.map((volume) => {
    const fits = volume.eligibility === "eligible_removable" && volume.freeBytes >= required;
    const isBest = recommendedMountPath !== null && volume.mountPath === recommendedMountPath;
    return {
      volume,
      fitsSingleMedium: fits,
      isRecommendedBestFit: isBest,
      remainingAfterArchiveBytes: fits ? Math.max(0, volume.freeBytes - required) : null,
    };
  });

  return {
    ...bestFit,
    recommendedMountPath,
    recommendedLabel,
    fallbackReason,
    candidates,
  };
}

export function evaluateSmartParityDefault(
  bestFit: BestFitRecommendation,
  extrasBytes: number,
  defaultParityPct = 10,
): SmartParityDecision {
  const baseWithExtras = bestFit.advisor.estimatedCompressedBytes + Math.max(0, extrasBytes);
  const parityOverheadBytes = estimateParityBytes(
    bestFit.advisor.estimatedCompressedBytes,
    defaultParityPct,
  );
  const reqWithParity =
    baseWithExtras + parityOverheadBytes + computeMargin(baseWithExtras + parityOverheadBytes);
  const reqWithoutParity = baseWithExtras + computeMargin(baseWithExtras);

  const eligible = bestFit.candidates.filter(
    (c) => c.volume.eligibility === "eligible_removable",
  );
  const fitsWithParity = eligible.some((c) => c.volume.freeBytes >= reqWithParity);
  if (fitsWithParity) {
    return { autoEnable: true, reason: "auto_enabled", parityOverheadBytes };
  }
  const fitsWithoutParity = eligible.some((c) => c.volume.freeBytes >= reqWithoutParity);
  if (fitsWithoutParity) {
    return { autoEnable: false, reason: "tight_space", parityOverheadBytes };
  }
  return { autoEnable: false, reason: "no_fitting_drive", parityOverheadBytes };
}
