import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { ErrorBoundary } from "../components/ErrorBoundary";
import {
  isTauriRuntime,
  type SdkComponentNode,
  type SdkTone,
  type ThemeComponentSlot,
  type ThemeRuntimeComponent,
  type ThemeSdkDataScope,
} from "../types/ipc";
import { buildSdkComponentUrl, resolveThemeAssetUrl } from "./packageRuntime";
import { filterContextByScopes, interpolateSdkTemplate, type ThemeSdkContext } from "./sdkContext";
import { useThemeRuntime } from "./ThemeRuntimeContext";

const MIN_H = 32;
const MAX_H = 180;

function toneClass(tone: SdkTone | null | undefined): string {
  switch (tone) {
    case "muted":
      return "text-zinc-400";
    case "accent":
      return "text-amber-300";
    case "success":
      return "text-emerald-300";
    case "warning":
      return "text-amber-200";
    case "danger":
      return "text-rose-300";
    default:
      return "text-[color:var(--text-primary)]";
  }
}

function badgeToneClass(tone: SdkTone | null | undefined): string {
  switch (tone) {
    case "accent":
      return "border-amber-400/40 bg-amber-500/15 text-amber-200";
    case "success":
      return "border-emerald-400/40 bg-emerald-500/15 text-emerald-200";
    case "warning":
      return "border-amber-300/40 bg-amber-400/15 text-amber-100";
    case "danger":
      return "border-rose-400/40 bg-rose-500/15 text-rose-200";
    case "muted":
      return "border-white/10 bg-white/5 text-zinc-400";
    default:
      return "border-white/15 bg-[color:var(--surface-plate)] text-zinc-100";
  }
}

function alignMap(value: string | null | undefined, axis: "items" | "justify"): string {
  const map: Record<string, string> = {
    start: `${axis}-start`,
    center: `${axis}-center`,
    end: `${axis}-end`,
    stretch: `${axis}-stretch`,
    between: `${axis}-between`,
    around: `${axis}-around`,
    baseline: `${axis}-baseline`,
  };
  return (value && map[value]) || "";
}

function renderDeclarativeNode(
  node: SdkComponentNode,
  key: string,
  context: ThemeSdkContext,
  scopes: readonly ThemeSdkDataScope[],
  assetFilePaths: Readonly<Record<string, string | undefined>>,
) {
  switch (node.kind) {
    case "stack": {
      const style: CSSProperties = {
        gap: node.gapPx !== null && node.gapPx !== undefined ? `${node.gapPx}px` : undefined,
        padding:
          node.paddingPx !== null && node.paddingPx !== undefined
            ? `${node.paddingPx}px`
            : undefined,
      };
      return (
        <div
          key={key}
          className={`flex flex-col ${alignMap(node.align, "items")}`}
          style={style}
        >
          {node.children.map((child, idx) =>
            renderDeclarativeNode(child, `${key}-${idx}`, context, scopes, assetFilePaths),
          )}
        </div>
      );
    }
    case "row": {
      const style: CSSProperties = {
        gap: node.gapPx !== null && node.gapPx !== undefined ? `${node.gapPx}px` : undefined,
        padding:
          node.paddingPx !== null && node.paddingPx !== undefined
            ? `${node.paddingPx}px`
            : undefined,
      };
      return (
        <div
          key={key}
          className={`flex ${node.wrap ? "flex-wrap" : "flex-nowrap"} ${alignMap(node.align, "items")} ${alignMap(node.justify, "justify")}`}
          style={style}
        >
          {node.children.map((child, idx) =>
            renderDeclarativeNode(child, `${key}-${idx}`, context, scopes, assetFilePaths),
          )}
        </div>
      );
    }
    case "text": {
      const size =
        node.size === "lg"
          ? "text-base"
          : node.size === "sm"
            ? "text-sm"
            : node.size === "xs"
              ? "text-xs"
              : "text-sm";
      const weight =
        node.weight === "bold"
          ? "font-bold"
          : node.weight === "semibold"
            ? "font-semibold"
            : node.weight === "medium"
              ? "font-medium"
              : "font-normal";
      return (
        <span
          key={key}
          className={`${size} ${weight} ${node.mono ? "font-mono" : ""} ${toneClass(node.tone)}`}
        >
          {interpolateSdkTemplate(node.value, context, scopes)}
        </span>
      );
    }
    case "badge":
      return (
        <span
          key={key}
          className={`inline-flex items-center rounded-sm border px-2 py-0.5 text-[11px] font-semibold ${badgeToneClass(node.tone)}`}
        >
          {interpolateSdkTemplate(node.label, context, scopes)}
        </span>
      );
    case "stat":
      return (
        <div key={key} className="flex flex-col leading-tight">
          <span className="text-[10px] uppercase tracking-wider text-zinc-400">
            {interpolateSdkTemplate(node.label, context, scopes)}
          </span>
          <span className={`font-mono text-sm font-bold ${toneClass(node.tone)}`}>
            {interpolateSdkTemplate(node.value, context, scopes)}
          </span>
        </div>
      );
    case "progress": {
      const value = Number(interpolateSdkTemplate(node.valueExpr, context, scopes));
      const max = Number(interpolateSdkTemplate(node.maxExpr, context, scopes));
      const pct =
        Number.isFinite(value) && Number.isFinite(max) && max > 0
          ? Math.max(0, Math.min(100, (value / max) * 100))
          : 0;
      return (
        <div key={key} className="flex min-w-24 flex-1 flex-col gap-1">
          {node.label && (
            <span className="text-[11px] text-zinc-400">
              {interpolateSdkTemplate(node.label, context, scopes)}
            </span>
          )}
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
            <div className="h-full bg-amber-400" style={{ width: `${pct}%` }} />
          </div>
        </div>
      );
    }
    case "divider":
      return <hr key={key} className="w-full border-t border-white/10" />;
    case "spacer":
      return (
        <div
          key={key}
          aria-hidden="true"
          className={node.flex ? "flex-1" : "shrink-0"}
          style={
            !node.flex && node.sizePx !== null && node.sizePx !== undefined
              ? { width: `${node.sizePx}px`, height: `${node.sizePx}px` }
              : undefined
          }
        />
      );
    case "image": {
      const filePath = assetFilePaths[node.assetPath];
      if (!filePath) return null;
      const src = resolveThemeAssetUrl(filePath);
      return (
        <img
          key={key}
          src={src}
          alt={interpolateSdkTemplate(node.alt, context, scopes)}
          width={node.widthPx ?? undefined}
          height={node.heightPx ?? undefined}
          className={`object-contain ${node.rounded ? "rounded-sm" : ""}`}
        />
      );
    }
  }
}

function SandboxedIframeWidget({
  themeId,
  component,
  context,
}: {
  themeId: string;
  component: ThemeRuntimeComponent;
  context: ThemeSdkContext;
}) {
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [heightPx, setHeightPx] = useState(() =>
    Math.min(MAX_H, Math.max(MIN_H, component.heightPx)),
  );
  const scopedPayload = useMemo(
    () => filterContextByScopes(context, component.dataScopes),
    [context, component.dataScopes],
  );

  const postContext = useCallback(() => {
    const win = iframeRef.current?.contentWindow;
    if (!win) return;
    win.postMessage({ type: "coldshelf:sdk:context", payload: scopedPayload }, "*");
  }, [scopedPayload]);

  useEffect(() => {
    postContext();
  }, [postContext]);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (!iframeRef.current || event.source !== iframeRef.current.contentWindow) return;
      const data = event.data as { type?: unknown; componentId?: unknown; height?: unknown } | null;
      if (
        !data ||
        data.type !== "coldshelf:sdk:resize" ||
        data.componentId !== component.id ||
        typeof data.height !== "number" ||
        !Number.isFinite(data.height)
      ) {
        return;
      }
      setHeightPx(Math.min(MAX_H, Math.max(MIN_H, Math.round(data.height))));
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [component.id]);

  const src = isTauriRuntime() ? buildSdkComponentUrl(themeId, component.id) : undefined;
  const srcDoc = !src
    ? (component.sandboxHtml ??
      `<!doctype html><html><body style="margin:0;color:#e6e8ee;font-family:system-ui;font-size:12px;">${component.name}</body></html>`)
    : undefined;

  return (
    <iframe
      ref={iframeRef}
      src={src}
      srcDoc={srcDoc}
      title={component.name}
      sandbox="allow-scripts"
      referrerPolicy="no-referrer"
      onLoad={postContext}
      className="w-full border-0 bg-transparent"
      style={{ height: `${heightPx}px` }}
    />
  );
}

interface ThemeComponentHostProps {
  slot: ThemeComponentSlot;
  className?: string;
}

/** Renders verified `.cstheme` v2 SDK components assigned to a fixed UI slot. */
export function ThemeComponentHost({ slot, className = "" }: ThemeComponentHostProps) {
  const { runtime, enabled, safeMode, context } = useThemeRuntime();
  if (!enabled || safeMode || !runtime) return null;

  const components = runtime.components.filter((c) => c.slot === slot);
  if (components.length === 0) return null;

  return (
    <div
      data-testid={`theme-sdk-slot-${slot}`}
      data-cs-part="sdk-slot"
      data-cs-slot={slot}
      className={`space-y-2 ${className}`}
    >
      {components.map((component) => {
        return (
          <ErrorBoundary key={`${runtime.themeId}:${component.id}`} viewName={component.name}>
            <div
              className="overflow-hidden rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)]"
              style={{ maxHeight: `${MAX_H}px` }}
            >
              {component.mode === "declarative" && component.declarativeTree ? (
                renderDeclarativeNode(
                  component.declarativeTree.root,
                  `${component.id}-root`,
                  context,
                  component.dataScopes,
                  runtime.assetFilePaths,
                )
              ) : (
                <SandboxedIframeWidget
                  themeId={runtime.themeId}
                  component={component}
                  context={context}
                />
              )}
            </div>
          </ErrorBoundary>
        );
      })}
    </div>
  );
}
