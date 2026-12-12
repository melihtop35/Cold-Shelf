import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { forgetArchiveLocation, listRememberedArchiveLocations, rememberArchiveLocation, type RememberedArchiveLocation } from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";

export function RememberedArchiveLocations({ path, archiveId, discovered, disabled, onInspect }: {
  path: string;
  archiveId: string;
  discovered: string[];
  disabled: boolean;
  onInspect?: (path: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const [locations, setLocations] = useState<RememberedArchiveLocation[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const generation = useRef(0);

  useEffect(() => {
    generation.current += 1;
    setLocations(null);
    setError(null);
    setBusy(false);
    return () => { generation.current += 1; };
  }, [path, archiveId]);

  async function run(action?: () => Promise<void>) {
    const request = ++generation.current;
    setBusy(true);
    setError(null);
    try {
      await action?.();
      const result = await listRememberedArchiveLocations(archiveId);
      if (request === generation.current) setLocations(result);
    } catch (reason) {
      if (request === generation.current) setError(String(reason));
    } finally {
      if (request === generation.current) setBusy(false);
    }
  }

  return <div className="space-y-2 border-t border-white/10 pt-2">
    <h5 className="font-semibold text-white">{t("rememberedLocations.title")}</h5>
    <p>{t("rememberedLocations.hint")}</p>
    <div className="flex flex-wrap gap-2">
      <button type="button" disabled={disabled || busy} onClick={() => void run(() => rememberArchiveLocation(path, archiveId))}
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t("rememberedLocations.rememberCurrent")}</button>
      <button type="button" disabled={disabled || busy} onClick={() => void run()}
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t(busy ? "rememberedLocations.checking" : "rememberedLocations.check")}</button>
    </div>
    {discovered.filter((candidate) => candidate !== path && !locations?.some((item) => item.path === candidate)).map((candidate) =>
      <button key={candidate} type="button" disabled={disabled || busy} onClick={() => void run(() => rememberArchiveLocation(candidate, archiveId))}
        className="block break-all rounded border border-white/20 px-2 py-1 text-left disabled:opacity-50">{t("rememberedLocations.rememberFound", { path: candidate })}</button>)}
    {error && <p role="alert">{t("rememberedLocations.error")}: {error}</p>}
    {locations?.length === 0 && <p>{t("rememberedLocations.none")}</p>}
    {locations && locations.some((item) => item.status !== "matching" || item.verificationStatus === "stale_historical") && (
      <p className="text-[11px] text-amber-300">
        {t("rememberedLocations.attentionSummary", {
          unavailable: locations.filter((item) => item.status === "unavailable").length,
          changed: locations.filter((item) => item.status === "changed").length,
          stale: locations.filter((item) => item.verificationStatus === "stale_historical").length,
        })}
      </p>
    )}
    {locations?.map((location) => <div key={location.path} className="space-y-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)]/70 p-2 break-all">
      <div className="flex flex-wrap items-center gap-1.5">
        {location.location && (
          <span className="rounded-sm border border-white/15 bg-white/[0.04] px-1.5 py-0.5 text-[10px] font-semibold text-zinc-200">
            {t(`copyStorageKind.${location.location.storageKind}`)}
          </span>
        )}
        {location.verificationStatus && (
          <span
            className={`rounded-sm border px-1.5 py-0.5 text-[10px] font-semibold ${
              location.verificationStatus === "stale_historical"
                ? "border-amber-400/40 bg-amber-500/10 text-amber-200"
                : location.verificationStatus === "verified_historical"
                  ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-200"
                  : "border-white/15 bg-white/[0.04] text-zinc-300"
            }`}
          >
            {t(`copyVerification.${location.verificationStatus}`)}
          </span>
        )}
        {location.location?.syncProvider && (
          <span className="text-[10px] text-amber-200">{location.location.syncProvider}</span>
        )}
      </div>
      {onInspect && location.status === "matching"
        ? <button type="button" disabled={disabled || busy} onClick={() => onInspect(location.path)} className="text-left text-cyan-300 underline disabled:opacity-50">{location.path}</button>
        : <p>{location.path}</p>}
      <p>{t(`rememberedLocations.${location.status}`)}{location.detail ? `: ${location.detail}` : ""}</p>
      <p>{location.lastVerifiedAt
        ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(location.lastVerifiedAt, i18n.language) })
        : t("verificationHistory.none")}</p>
      {location.location?.storageKind === "local_sync_folder" && (
        <p className="text-[11px] text-amber-300">{t("archiveCopies.syncNotRemoteProof")}</p>
      )}
      {location.location?.storageKind === "network_or_virtual" && (
        <p className="text-[11px] text-amber-300">{t("archiveCopies.networkUnverified")}</p>
      )}
      <button type="button" disabled={disabled || busy} onClick={() => void run(() => forgetArchiveLocation(location.path, archiveId))}
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t("rememberedLocations.forget")}</button>
    </div>)}
  </div>;
}
