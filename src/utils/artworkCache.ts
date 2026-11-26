import { useEffect, useState } from "react";
import { readLocalImageDataUrl } from "../types/ipc";

const dataUrlCache = new Map<string, string | null>();
const inflightRequests = new Map<string, Promise<string | null>>();

export function resolveCachedImageDataUrl(path: string | null | undefined): Promise<string | null> {
  if (!path) return Promise.resolve(null);
  if (dataUrlCache.has(path)) {
    return Promise.resolve(dataUrlCache.get(path) ?? null);
  }
  const existing = inflightRequests.get(path);
  if (existing) return existing;

  const req = readLocalImageDataUrl(path)
    .then((url) => {
      dataUrlCache.set(path, url);
      inflightRequests.delete(path);
      return url;
    })
    .catch(() => {
      inflightRequests.delete(path);
      return null;
    });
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
