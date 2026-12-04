import type {
  BestFitRecommendation,
  GameEntry,
  StorageDeviceDto,
  VaultBundlePlan,
} from "../types/ipc";

function normalizePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

/**
 * Deterministic fingerprint of mounted eligible storage drives and their free capacity
 * + on-disk archive/vault state. Any USB plug/unplug or free-space change alters this key.
 */
export function buildStorageSignature(devices: StorageDeviceDto[]): string {
  return devices
    .filter((d) => d.eligibility === "eligible_removable")
    .map((d) => {
      const mount = normalizePath(d.mountPath);
      const vaultInfo = d.vault ? `${d.vault.vaultId}:${d.vault.gameCount}` : "";
      const manifestInfo = d.manifest ? d.manifest.archiveId : "";
      return `${mount}|${d.label}|${d.freeBytes}|${d.totalBytes}|${vaultInfo}|${manifestInfo}`;
    })
    .sort()
    .join(";");
}

/**
 * Deterministic fingerprint of archivable installed games (identity, path, size, build version).
 * Any install/uninstall, restore, or build update alters this key.
 */
export function buildGamesSignature(games: GameEntry[]): string {
  return games
    .map(
      (g) =>
        `${g.store}:${g.storeAppId.toLowerCase()}:${g.sizeBytes}:${g.buildVersion}:${normalizePath(g.installPath)}`,
    )
    .sort()
    .join(";");
}

export function buildBestFitCacheKey(params: {
  game: Pick<GameEntry, "store" | "storeAppId" | "installPath" | "sizeBytes" | "buildVersion">;
  compressionLevel: number;
  storageSignature: string;
}): string {
  return [
    params.game.store,
    params.game.storeAppId.toLowerCase(),
    normalizePath(params.game.installPath),
    params.game.sizeBytes,
    params.game.buildVersion,
    params.compressionLevel,
    params.storageSignature,
  ].join("|");
}

export function buildVaultPlanCacheKey(params: {
  targetMountPath: string;
  anchorGameKey: string | null;
  compressionLevel: number;
  parityRedundancyPct: number | null;
  storageSignature: string;
  gamesSignature: string;
}): string {
  return [
    normalizePath(params.targetMountPath),
    params.anchorGameKey ? params.anchorGameKey.toLowerCase() : "__none__",
    params.compressionLevel,
    params.parityRedundancyPct ?? "no_parity",
    params.storageSignature,
    params.gamesSignature,
  ].join("|");
}

interface LruBucket<T> {
  entries: Map<string, T>;
  inFlight: Map<string, Promise<T>>;
  epoch: number;
}

function createBucket<T>(): LruBucket<T> {
  return {
    entries: new Map(),
    inFlight: new Map(),
    epoch: 0,
  };
}

function lruGet<T>(bucket: LruBucket<T>, key: string): T | undefined {
  const hit = bucket.entries.get(key);
  if (hit === undefined) return undefined;
  // Refresh LRU recency
  bucket.entries.delete(key);
  bucket.entries.set(key, hit);
  return hit;
}

function lruSet<T>(bucket: LruBucket<T>, key: string, value: T, maxEntries: number): void {
  if (bucket.entries.has(key)) {
    bucket.entries.delete(key);
  }
  bucket.entries.set(key, value);
  while (bucket.entries.size > maxEntries) {
    const oldestKey = bucket.entries.keys().next().value;
    if (oldestKey === undefined) break;
    bucket.entries.delete(oldestKey);
  }
}

function lruGetOrFetch<T>(
  bucket: LruBucket<T>,
  key: string,
  fetcher: () => Promise<T>,
  maxEntries: number,
  force = false,
): Promise<T> {
  if (!force) {
    const cached = lruGet(bucket, key);
    if (cached !== undefined) {
      return Promise.resolve(cached);
    }
    const existing = bucket.inFlight.get(key);
    if (existing) {
      return existing;
    }
  }

  const startEpoch = bucket.epoch;
  const promise = fetcher()
    .then((result) => {
      if (bucket.epoch === startEpoch) {
        lruSet(bucket, key, result, maxEntries);
      }
      return result;
    })
    .finally(() => {
      if (bucket.inFlight.get(key) === promise) {
        bucket.inFlight.delete(key);
      }
    });

  bucket.inFlight.set(key, promise);
  return promise;
}

function clearBucket<T>(bucket: LruBucket<T>): void {
  bucket.epoch += 1;
  bucket.entries.clear();
  bucket.inFlight.clear();
}

export interface ArchivePlannerCache {
  getBestFit: (key: string) => BestFitRecommendation | undefined;
  setBestFit: (key: string, value: BestFitRecommendation) => void;
  getOrFetchBestFit: (
    key: string,
    fetcher: () => Promise<BestFitRecommendation>,
    force?: boolean,
  ) => Promise<BestFitRecommendation>;
  getVaultPlan: (key: string) => VaultBundlePlan | undefined;
  setVaultPlan: (key: string, value: VaultBundlePlan) => void;
  getOrFetchVaultPlan: (
    key: string,
    fetcher: () => Promise<VaultBundlePlan>,
    force?: boolean,
  ) => Promise<VaultBundlePlan>;
  invalidateVaultPlans: () => void;
  invalidateAll: () => void;
}

/**
 * Creates a bounded session-scoped cache for Media Advisor (`recommendBestFit`)
 * and Smart Bundle Planner (`planVaultBundles`) results with epoch-guarded
 * in-flight deduplication so stale async responses never pollute invalidated state.
 */
export function createArchivePlannerCache(maxEntries = 64): ArchivePlannerCache {
  const bestFit = createBucket<BestFitRecommendation>();
  const vaultPlans = createBucket<VaultBundlePlan>();

  return {
    getBestFit: (key) => lruGet(bestFit, key),
    setBestFit: (key, value) => lruSet(bestFit, key, value, maxEntries),
    getOrFetchBestFit: (key, fetcher, force = false) =>
      lruGetOrFetch(bestFit, key, fetcher, maxEntries, force),
    getVaultPlan: (key) => lruGet(vaultPlans, key),
    setVaultPlan: (key, value) => lruSet(vaultPlans, key, value, maxEntries),
    getOrFetchVaultPlan: (key, fetcher, force = false) =>
      lruGetOrFetch(vaultPlans, key, fetcher, maxEntries, force),
    invalidateVaultPlans: () => clearBucket(vaultPlans),
    invalidateAll: () => {
      clearBucket(bestFit);
      clearBucket(vaultPlans);
    },
  };
}
