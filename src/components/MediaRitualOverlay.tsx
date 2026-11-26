import { Disc3, HardDriveDownload, ShieldCheck, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import { formatBytes, type StorageDeviceDto } from "../types/ipc";
import { playMediaLockInSound } from "../utils/soundFx";

interface MediaRitualOverlayProps {
  device: StorageDeviceDto;
  soundEnabled: boolean;
  onRestore: (mountPath: string) => void;
  onVerifyHealth: (mountPath: string) => void;
  onDismiss: () => void;
}

export function MediaRitualOverlay({
  device,
  soundEnabled,
  onRestore,
  onVerifyHealth,
  onDismiss,
}: MediaRitualOverlayProps) {
  const { t } = useTranslation();
  const restoreBtnRef = useRef<HTMLButtonElement | null>(null);
  const [tilt, setTilt] = useState({ rx: 0, ry: 0 });
  const manifest = device.manifest;

  useEffect(() => {
    playMediaLockInSound(soundEnabled);
    restoreBtnRef.current?.focus();
  }, [device.mountPath, soundEnabled]);

  useGamepad((action) => {
    if (action === "confirm") {
      onRestore(device.mountPath);
    } else if (action === "cancel") {
      onDismiss();
    }
  });

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onDismiss();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onDismiss]);

  if (!manifest) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="ritual-title"
      className="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-slate-950/90 p-6 backdrop-blur-xl"
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 bg-[radial-gradient(circle_at_center,rgb(var(--ambient-glow)/0.28),transparent_65%)]"
      />

      <div className="relative z-10 grid w-full max-w-4xl items-center gap-8 rounded-3xl border border-[rgb(var(--ambient-primary)/0.45)] bg-slate-900/90 p-8 shadow-2xl md:grid-cols-[260px_1fr]">
        {/* 3D Tilt-Reactive Case Card */}
        <div
          className="case-perspective mx-auto w-60"
          onMouseMove={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            const nx = (e.clientX - rect.left) / rect.width - 0.5;
            const ny = (e.clientY - rect.top) / rect.height - 0.5;
            setTilt({ rx: -ny * 14, ry: nx * 18 });
          }}
          onMouseLeave={() => setTilt({ rx: 0, ry: 0 })}
        >
          <div
            style={{
              transform: `rotateX(${tilt.rx}deg) rotateY(${tilt.ry}deg)`,
              transition: "transform 160ms ease-out",
            }}
            className="flex h-80 flex-col justify-between rounded-2xl border-2 border-[rgb(var(--ambient-primary)/0.6)] bg-gradient-to-br from-slate-900 via-slate-950 to-sky-950 p-5 shadow-[0_24px_48px_-12px_rgb(var(--ambient-glow)/0.55)]"
          >
            <div className="flex items-center justify-between text-[10px] font-bold tracking-widest text-sky-300">
              <span>{t("ritual.catalogBadge")}</span>
              <span>{device.label}</span>
            </div>

            <div className="my-auto space-y-3 text-center">
              <Disc3
                className="mx-auto h-16 w-16 animate-[spin_10s_linear_infinite] text-[rgb(var(--ambient-primary))]"
                aria-hidden="true"
              />
              <p className="text-base font-extrabold text-white">{manifest.gameTitle}</p>
              <span className="inline-block rounded-full border border-sky-400/40 bg-sky-500/15 px-3 py-0.5 text-[11px] font-semibold uppercase text-sky-200">
                {manifest.store}
              </span>
            </div>

            <div className="flex items-center justify-between border-t border-white/10 pt-2 text-[11px] text-slate-300">
              <span>
                {t("ritual.volumeLabel", {
                  index: manifest.volumeIndex,
                  total: manifest.totalVolumes,
                })}
              </span>
              <span>{formatBytes(manifest.compressedSizeBytes)}</span>
            </div>
          </div>
        </div>

        {/* Ritual Action Column */}
        <div className="space-y-5">
          <div className="flex items-start justify-between gap-4">
            <div>
              <p className="text-xs font-bold uppercase tracking-widest text-[rgb(var(--ambient-primary))]">
                {t("ritual.mediaDetected")}
              </p>
              <h2 id="ritual-title" className="mt-1 text-3xl font-black text-white">
                {manifest.gameTitle}
              </h2>
              <p className="mt-1 text-xs text-slate-400">
                {device.mountPath} · {device.label} · {device.busType.toUpperCase()}
              </p>
            </div>
            <button
              type="button"
              onClick={onDismiss}
              aria-label={t("ritual.dismissCta")}
              className="rounded-xl border border-slate-700 bg-slate-950 p-2 text-slate-400 hover:text-white"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>

          <div className="flex flex-wrap gap-2 text-xs">
            <span className="rounded-lg border border-sky-500/40 bg-sky-500/10 px-3 py-1 font-semibold text-sky-200">
              {t("ritual.volumeLabel", {
                index: manifest.volumeIndex,
                total: manifest.totalVolumes,
              })}
            </span>
            <span className="rounded-lg border border-emerald-500/40 bg-emerald-500/10 px-3 py-1 font-semibold text-emerald-200">
              {t("ritual.parityProtected")}
            </span>
            <span className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1 text-slate-300">
              {t("ritual.sizeSummary", {
                raw: formatBytes(manifest.originalSizeBytes),
                compressed: formatBytes(manifest.compressedSizeBytes),
              })}
            </span>
          </div>

          <div className="flex flex-wrap gap-3 pt-2">
            <button
              ref={restoreBtnRef}
              type="button"
              onClick={() => onRestore(device.mountPath)}
              className="inline-flex items-center gap-2 rounded-2xl bg-[rgb(var(--ambient-primary))] px-6 py-3 text-sm font-bold text-slate-950 shadow-lg transition hover:brightness-110"
            >
              <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
              {t("ritual.restoreCta")}
            </button>
            <button
              type="button"
              onClick={() => onVerifyHealth(device.mountPath)}
              className="inline-flex items-center gap-2 rounded-2xl border border-slate-700 bg-slate-950 px-4 py-3 text-xs font-semibold text-slate-200 hover:border-emerald-400"
            >
              <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
              {t("ritual.verifyHealthCta")}
            </button>
            <button
              type="button"
              onClick={onDismiss}
              className="rounded-2xl border border-slate-800 bg-slate-900 px-4 py-3 text-xs font-medium text-slate-300 hover:bg-slate-800"
            >
              {t("ritual.dismissCta")}
            </button>
          </div>

          <p className="text-[11px] text-slate-500">{t("ritual.keyboardHint")}</p>
        </div>
      </div>
    </div>
  );
}
