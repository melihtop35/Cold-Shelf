import { useEffect, useState } from "react";
import { readLocalImageDataUrl } from "../types/ipc";

const MAX_CONCURRENT_READS = 6;
const dataUrlCache = new Map<string, string | null>();
const inflightRequests = new Map<string, Promise<string | null>>();

let activeReads = 0;
const pendingQueue: Array<() => void> = [];

function scheduleImageRead(path: string): Promise<string | null> {
  return new Promise((resolve) => {
    const run = () => {
      activeReads += 1;
      readLocalImageDataUrl(path)
        .then((url) => {
          dataUrlCache.set(path, url);
          resolve(url);
        })
        .catch(() => {
          resolve(null);
        })
        .finally(() => {
          activeReads -= 1;
          inflightRequests.delete(path);
          const next = pendingQueue.shift();
          if (next) next();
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
    return Promise.resolve(dataUrlCache.get(path) ?? null);
  }
  const existing = inflightRequests.get(path);
  if (existing) return existing;

  const req = scheduleImageRead(path);
  inflightRequests.set(path, req);
  return req;
}

export function useCachedImageDataUrl(path: string | null | undefined): string | null {
  const [url, setUrl] = useState<string | null>(() =>
    path && dataUrlCache.has(path) ? (dataUrlCache.get(path) ?? null) : null,
  );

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
  }, [path]);

  return url;
}
