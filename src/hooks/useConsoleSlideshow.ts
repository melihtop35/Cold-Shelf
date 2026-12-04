import { useEffect, useMemo, useState } from "react";
import {
  fetchGameMediaGallery,
  type GameRichMetadata,
  type MediaAssetOption,
  type UnifiedGameEntry,
} from "../types/ipc";

export interface ConsoleSlideItem {
  id: string;
  src: string | null;
  localPath: string | null;
  label: string;
  kind: "hero" | "screenshot" | "background" | "cover";
}

const MAX_GALLERY_CACHE_ENTRIES = 80;
const gallerySessionCache = new Map<string, MediaAssetOption[]>();

function rememberGalleryCache(key: string, items: MediaAssetOption[]): void {
  if (gallerySessionCache.has(key)) {
    gallerySessionCache.delete(key);
  }
  while (gallerySessionCache.size >= MAX_GALLERY_CACHE_ENTRIES) {
    const oldest = gallerySessionCache.keys().next().value;
    if (!oldest) break;
    gallerySessionCache.delete(oldest);
  }
  gallerySessionCache.set(key, items);
}

function isLandscapePreferred(asset: MediaAssetOption): number {
  if (asset.width && asset.height) {
    return asset.width >= asset.height ? 0 : 1;
  }
  return 0;
}

/**
 * Collects per-game wide artwork & screenshots for Console Slider View,
 * lazily fetching additional media gallery slides when fewer than 3 wide slides exist.
 */
export function useConsoleSlideshow(
  game: UnifiedGameEntry | null,
  meta: GameRichMetadata | null,
  enabled: boolean,
): {
  slides: ConsoleSlideItem[];
  activeIndex: number;
  setActiveIndex: (idx: number) => void;
  loadingGallery: boolean;
} {
  const gameKey = game ? `${game.store}:${game.storeAppId}` : "";
  const [activeIndex, setActiveIndex] = useState(0);
  const [loadingGallery, setLoadingGallery] = useState(false);
  const [galleryVersion, setGalleryVersion] = useState(0);

  useEffect(() => {
    setActiveIndex(0);
  }, [gameKey]);

  const slides = useMemo<ConsoleSlideItem[]>(() => {
    // Subscribe to cache updates for the focused game cleanly.
    void galleryVersion;
    const out: ConsoleSlideItem[] = [];
    const seen = new Set<string>();

    const pushUnique = (item: ConsoleSlideItem) => {
      const dedupeKey = item.localPath || item.src || item.id;
      if (!dedupeKey || seen.has(dedupeKey)) return;
      seen.add(dedupeKey);
      out.push(item);
    };

    if (meta?.heroPath) {
      pushUnique({
        id: "hero-primary",
        src: null,
        localPath: meta.heroPath,
        label: "Key Art",
        kind: "hero",
      });
    }

    const candidates = [
      ...(meta?.galleryAssets ?? []),
      ...(gameKey ? gallerySessionCache.get(gameKey) ?? [] : []),
    ]
      .filter(
        (asset) =>
          (asset.kind === "screenshot" ||
            asset.kind === "background" ||
            asset.kind === "hero") &&
          Boolean(asset.localPath || asset.url),
      )
      .sort((a, b) => isLandscapePreferred(a) - isLandscapePreferred(b));

    for (const asset of candidates) {
      if (out.length >= 8) break;
      pushUnique({
        id: asset.id || `${asset.kind}-${out.length}`,
        src: asset.url ?? null,
        localPath: asset.localPath ?? null,
        label: asset.label || "Screenshot",
        kind: asset.kind === "hero" || asset.kind === "background" ? asset.kind : "screenshot",
      });
    }

    if (out.length === 0 && meta?.coverPath) {
      pushUnique({
        id: "cover-fallback",
        src: null,
        localPath: meta.coverPath,
        label: "Cover Art",
        kind: "cover",
      });
    }

    return out;
  }, [gameKey, meta, galleryVersion]);

  const wideSlidesCount = slides.filter((s) => s.kind !== "cover").length;

  useEffect(() => {
    if (!enabled || !game || !gameKey) {
      setLoadingGallery(false);
      return;
    }
    if (wideSlidesCount >= 3 || gallerySessionCache.has(gameKey)) {
      setLoadingGallery(false);
      return;
    }

    let cancelled = false;
    setLoadingGallery(true);
    const timer = window.setTimeout(() => {
      void Promise.resolve(
        fetchGameMediaGallery(
          game.title,
          game.store,
          game.storeAppId,
          game.installPath,
          "screenshot",
        ),
      )
        .then((items) => {
          if (cancelled) return;
          rememberGalleryCache(gameKey, Array.isArray(items) ? items : []);
          setGalleryVersion((v) => v + 1);
        })
        .catch(() => {
          if (!cancelled) {
            rememberGalleryCache(gameKey, []);
          }
        })
        .finally(() => {
          if (!cancelled) {
            setLoadingGallery(false);
          }
        });
    }, 420);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      setLoadingGallery(false);
    };
  }, [enabled, game, gameKey, wideSlidesCount]);

  useEffect(() => {
    if (!enabled || slides.length <= 1) return;
    const timer = window.setInterval(() => {
      setActiveIndex((prev) => (prev + 1) % slides.length);
    }, 5500);
    return () => window.clearInterval(timer);
  }, [enabled, slides.length, gameKey]);

  const safeIndex = slides.length > 0 ? Math.min(activeIndex, slides.length - 1) : 0;

  return {
    slides,
    activeIndex: safeIndex,
    setActiveIndex,
    loadingGallery,
  };
}
