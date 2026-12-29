import { useEffect, useRef, useState } from "react";
import type { ThemeMotion, ThemePackageRuntimePayload, ThemeSurfaceTarget } from "../types/ipc";
import { resolveThemeAssetUrl } from "./packageRuntime";

interface ThemeBackgroundLayerProps {
  runtime: ThemePackageRuntimePayload | null;
  surface: ThemeSurfaceTarget;
  enabled: boolean;
  safeMode: boolean;
  motion: ThemeMotion;
}

function usePrefersReducedMotion(): boolean {
  const [reduced, setReduced] = useState(() => {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  });

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = (event: MediaQueryListEvent) => setReduced(event.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  return reduced;
}

/** Non-interactive background image/video layer bundled inside a `.cstheme` v2 package. */
export function ThemeBackgroundLayer({
  runtime,
  surface,
  enabled,
  safeMode,
  motion,
}: ThemeBackgroundLayerProps) {
  const prefersReduced = usePrefersReducedMotion();
  const [failed, setFailed] = useState(false);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const bg = runtime?.background ?? null;

  useEffect(() => {
    setFailed(false);
  }, [bg?.filePath]);

  useEffect(() => {
    const el = videoRef.current;
    if (!el || typeof document === "undefined") return;
    const onVis = () => {
      if (document.hidden) {
        el.pause();
      } else {
        void el.play().catch(() => {});
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [bg?.filePath, motion, prefersReduced]);

  if (!enabled || safeMode || !bg || failed || !bg.surfaces.includes(surface)) {
    return null;
  }

  const allowVideo = bg.kind === "video" && motion === "full" && !prefersReduced;
  if (bg.kind === "video" && !allowVideo) {
    return null;
  }

  const url = resolveThemeAssetUrl(bg.filePath);
  if (!url) return null;

  const opacity = Math.min(0.85, Math.max(0.05, bg.opacity));
  const blurPx = Math.min(48, Math.max(0, Math.round(bg.blurPx)));

  return (
    <div
      data-testid="theme-background-layer"
      aria-hidden="true"
      className="pointer-events-none fixed inset-0 z-0 overflow-hidden"
    >
      {bg.kind === "video" ? (
        <video
          ref={videoRef}
          src={url}
          muted
          loop
          playsInline
          autoPlay
          onError={() => setFailed(true)}
          className="h-full w-full object-cover"
          style={{ opacity, filter: blurPx > 0 ? `blur(${blurPx}px)` : undefined }}
        />
      ) : (
        <img
          src={url}
          alt=""
          onError={() => setFailed(true)}
          className="h-full w-full object-cover"
          style={{ opacity, filter: blurPx > 0 ? `blur(${blurPx}px)` : undefined }}
        />
      )}
    </div>
  );
}
