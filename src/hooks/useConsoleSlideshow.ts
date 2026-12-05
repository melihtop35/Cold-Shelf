import { useEffect, useMemo, useState } from "react";
import {
  fetchConsoleScreenshots,
  type GameRichMetadata,
  type MediaAssetOption,
  type UnifiedGameEntry,
} from "../types/ipc";

export interface ConsoleSlideItem {
  id: string;
  src: string | null;
  localPath: string | null;
  label: string;
  kind: "screenshot";
}

const gallerySessionCache = new Map<string, MediaAssetOption[]>();
const inflight = new Map<string, Promise<MediaAssetOption[]>>();

export function useConsoleSlideshow(
  game: UnifiedGameEntry | null,
  _meta: GameRichMetadata | null,
  enabled: boolean,
): {
  slides: ConsoleSlideItem[];
  activeIndex: number;
  setActiveIndex: (idx: number) => void;
  loadingGallery: boolean;
} {
  const gameKey = game ? `${game.store}:${game.storeAppId}` : "";
  const [activeIndex, setActiveIndex] = useState(0);
  const [result, setResult] = useState<{ key: string; items: MediaAssetOption[] }>({ key: "", items: [] });
  const [loadingKey, setLoadingKey] = useState("");

  useEffect(() => {
    setActiveIndex(0);
  }, [gameKey]);

  useEffect(() => {
    if (!enabled || !game || !gameKey) return;
    const cached = gallerySessionCache.get(gameKey);
    if (cached) {
      setLoadingKey("");
      setResult({ key: gameKey, items: cached });
      return;
    }

    let cancelled = false;
    setLoadingKey(gameKey);
    const timer = window.setTimeout(() => {
      let request = inflight.get(gameKey);
      if (!request) {
        request = fetchConsoleScreenshots(game.title, game.store, game.storeAppId, game.installPath);
        inflight.set(gameKey, request);
        void request.then((items) => {
          gallerySessionCache.set(gameKey, Array.isArray(items) ? items : []);
          if (gallerySessionCache.size > 80) {
            const oldest = gallerySessionCache.keys().next().value;
            if (oldest) gallerySessionCache.delete(oldest);
          }
        }, () => {}).finally(() => inflight.delete(gameKey));
      }
      void request.then((items) => {
        if (!cancelled) setResult({ key: gameKey, items: Array.isArray(items) ? items : [] });
      }).catch((error: unknown) => {
        console.error("Failed to load console screenshots", error);
      }).finally(() => {
        if (!cancelled) setLoadingKey("");
      });
    }, 420);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [enabled, game, gameKey]);

  const slides = useMemo(() => (result.key === gameKey ? result.items : [])
    .filter((asset) => asset.kind === "screenshot" && Boolean(asset.localPath))
    .slice(0, 8)
    .map((asset) => ({
      id: asset.id,
      src: null,
      localPath: asset.localPath ?? null,
      label: asset.label || "Screenshot",
      kind: "screenshot" as const,
    })), [gameKey, result]);

  useEffect(() => {
    if (!enabled || slides.length <= 1) return;
    const timer = window.setInterval(() => {
      setActiveIndex((prev) => (prev + 1) % slides.length);
    }, 5500);
    return () => window.clearInterval(timer);
  }, [enabled, slides.length, gameKey]);

  return {
    slides,
    activeIndex: slides.length > 0 ? Math.min(activeIndex, slides.length - 1) : 0,
    setActiveIndex,
    loadingGallery: enabled && loadingKey === gameKey,
  };
}
