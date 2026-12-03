import { useEffect, useState } from "react";
import { readLocalImageDataUrl } from "../types/ipc";

const MAX_CONCURRENT_READS = 3;
const MAX_CACHE_ENTRIES = 240;
const dataUrlCache = new Map<string, string>();

function touchCacheEntry(path: string, url: string): void {
  dataUrlCache.delete(path);
  dataUrlCache.set(path, url);
  while (dataUrlCache.size > MAX_CACHE_ENTRIES) {
    const oldestKey = dataUrlCache.keys().next().value;
    if (oldestKey === undefined) break;
    dataUrlCache.delete(oldestKey);
  }
}
const inflightRequests = new Map<string, Promise<string | null>>();
const cacheListeners = new Set<() => void>();
let cacheEpoch = 0;

let activeReads = 0;
const pendingQueue: Array<() => void> = [];

function notifyCacheListeners(): void {
  cacheEpoch += 1;
  for (const listener of cacheListeners) {
    listener();
  }
}

export function clearArtworkCache(): void {
  dataUrlCache.clear();
  inflightRequests.clear();
  notifyCacheListeners();
}

export function invalidateArtworkPaths(paths: Array<string | null | undefined>): void {
  let changed = false;
  for (const p of paths) {
    if (!p) continue;
    if (dataUrlCache.delete(p)) changed = true;
    if (inflightRequests.delete(p)) changed = true;
  }
  if (changed) {
    notifyCacheListeners();
  }
}

function scheduleImageRead(path: string, getSelf: () => Promise<string | null> | undefined): Promise<string | null> {
  const scheduledEpoch = cacheEpoch;
  return new Promise((resolve) => {
    const finish = (url: string | null) => {
      activeReads -= 1;
      const self = getSelf();
      if (!self || inflightRequests.get(path) === self) {
        inflightRequests.delete(path);
      }
      const next = pendingQueue.shift();
      if (next) next();
      resolve(url);
    };

    const run = () => {
      activeReads += 1;
      readLocalImageDataUrl(path)
        .then((url) => {
          if (url !== null && cacheEpoch === scheduledEpoch) {
            touchCacheEntry(path, url);
          }
          finish(url);
        })
        .catch(() => {
          finish(null);
        });
    };

    if (activeReads < MAX_CONCURRENT_READS) {
      run();
    } else {
      pendingQueue.push(run);
    }
  });
}

export function resolveCachedImageDataUrl(path: string | null | undefined): Promise<string | null> {
  if (!path) return Promise.resolve(null);
  if (dataUrlCache.has(path)) {
    const hit = dataUrlCache.get(path) ?? null;
    if (hit !== null) {
      touchCacheEntry(path, hit);
    }
    return Promise.resolve(hit);
  }
  const existing = inflightRequests.get(path);
  if (existing) return existing;

  let req: Promise<string | null> | undefined;
  req = scheduleImageRead(path, () => req);
  inflightRequests.set(path, req);
  return req;
}

export function useCachedImageDataUrl(path: string | null | undefined): string | null {
  const [tick, setTick] = useState(0);
  const [url, setUrl] = useState<string | null>(() =>
    path && dataUrlCache.has(path) ? (dataUrlCache.get(path) ?? null) : null,
  );

  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    cacheListeners.add(bump);
    return () => {
      cacheListeners.delete(bump);
    };
  }, []);

  useEffect(() => {
    if (!path) {
      setUrl(null);
      return;
    }
    if (dataUrlCache.has(path)) {
      setUrl(dataUrlCache.get(path) ?? null);
      return;
    }
    let cancelled = false;
    void resolveCachedImageDataUrl(path).then((resolved) => {
      if (!cancelled) setUrl(resolved);
    });
    return () => {
      cancelled = true;
    };
  }, [path, tick]);

  return url;
}

export function useCachedImageDataUrls(
  paths: ReadonlyArray<string | null | undefined>,
): Array<string | null> {
  const [tick, setTick] = useState(0);
  const pathsKey = paths.map((p) => p ?? "").join("\0");
  const [urls, setUrls] = useState<Array<string | null>>(() =>
    paths.map((p) => (p && dataUrlCache.has(p) ? (dataUrlCache.get(p) ?? null) : null)),
  );

  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    cacheListeners.add(bump);
    return () => {
      cacheListeners.delete(bump);
    };
  }, []);

  useEffect(() => {
    if (paths.length === 0) {
      setUrls([]);
      return;
    }
    const snapshot = pathsKey.split("\0");
    setUrls(
      snapshot.map((p) => (p && dataUrlCache.has(p) ? (dataUrlCache.get(p) ?? null) : null)),
    );
    let cancelled = false;
    void Promise.all(
      snapshot.map((p) => (p ? resolveCachedImageDataUrl(p) : Promise.resolve(null))),
    ).then((resolved) => {
      if (!cancelled) {
        setUrls(resolved);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [pathsKey, paths.length, tick]);

  return urls;
}
