import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { discoverSiblingVolumes, findArchiveCopies, lastArchiveVerification, listSaveSets, type StoreKind } from "../types/ipc";
import type { ArchiveCopySearchResult, VolumeDiscoveryReport } from "../types/generated/ipc-types";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import { OfflinePlayReport } from "./OfflinePlayReport";
import { RememberedArchiveLocations } from "./RememberedArchiveLocations";

type SaveStatus =
  | { state: "loading" }
  | { state: "loaded"; count: number }
  | { state: "error"; message: string };

type HistoryStatus =
  | { state: "loading" }
  | { state: "loaded"; timestamp: string | null }
  | { state: "error"; message: string };

type CopiesStatus =
  | { state: "idle" | "loading" }
  | { state: "loaded"; result: ArchiveCopySearchResult }
  | { state: "error"; message: string };

type VolumesStatus =
  | { state: "idle" | "loading" }
  | { state: "loaded"; report: VolumeDiscoveryReport }
  | { state: "error"; message: string };

export function RecoverabilityOverview({ path, archiveId, store, verified, onInspectCopy, disabled = false }: {
  path: string;
  archiveId: string;
  store: StoreKind;
  verified: boolean;
  onInspectCopy?: (path: string) => void;
  disabled?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [saves, setSaves] = useState<SaveStatus>({ state: "loading" });
  const [history, setHistory] = useState<HistoryStatus>({ state: "loading" });
  const [copies, setCopies] = useState<CopiesStatus>({ state: "idle" });
  const copySearchGeneration = useRef(0);
  const [volumes, setVolumes] = useState<VolumesStatus>({ state: "idle" });
  const volumeSearchGeneration = useRef(0);
  const guidanceKey = store === "steam" || store === "epic" || store === "playstation"
    ? `recoverabilityGuide.${store}`
    : `additionalRestoreGuide.${store}`;

  useEffect(() => {
    let active = true;
    setSaves({ state: "loading" });
    void listSaveSets(path, archiveId).then(
      (sets) => { if (active) setSaves({ state: "loaded", count: sets.length }); },
      (reason: unknown) => { if (active) setSaves({ state: "error", message: String(reason) }); },
    );
    return () => { active = false; };
  }, [path, archiveId]);

  useEffect(() => {
    let active = true;
    setHistory({ state: "loading" });
    void lastArchiveVerification(path, archiveId).then(
      (timestamp) => { if (active) setHistory({ state: "loaded", timestamp }); },
      (reason: unknown) => { if (active) setHistory({ state: "error", message: String(reason) }); },
    );
    return () => { active = false; };
  }, [path, archiveId, verified]);

  useEffect(() => {
    setCopies({ state: "idle" });
    setVolumes({ state: "idle" });
    return () => { copySearchGeneration.current += 1; volumeSearchGeneration.current += 1; };
  }, [path, archiveId]);

  async function searchCopies() {
    const generation = ++copySearchGeneration.current;
    setCopies({ state: "loading" });
    try {
      const result = await findArchiveCopies(archiveId);
      if (generation === copySearchGeneration.current) setCopies({ state: "loaded", result });
    } catch (reason: unknown) {
      if (generation === copySearchGeneration.current) setCopies({ state: "error", message: String(reason) });
    }
  }

  async function searchVolumes() {
    const generation = ++volumeSearchGeneration.current;
    setVolumes({ state: "loading" });
    try {
      const report = await discoverSiblingVolumes(path);
      if (report.archiveId !== archiveId) throw new Error(t("volumeDiscovery.changed"));
      if (generation === volumeSearchGeneration.current) setVolumes({ state: "loaded", report });
    } catch (reason: unknown) {
      if (generation === volumeSearchGeneration.current) setVolumes({ state: "error", message: String(reason) });
    }
  }

  return <section className="space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3 text-xs">
    <h4 className="font-semibold text-white">{t("views.media.recoverability.title")}</h4>
    <p>{t(verified ? "views.media.recoverability.verified" : "views.media.recoverability.unverified")}</p>
    {history.state === "loaded" && <p>{history.timestamp
      ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(history.timestamp, i18n.language) })
      : t("verificationHistory.none")}</p>}
    {history.state === "error" && <p role="alert">{t("verificationHistory.error")}: {history.message}</p>}
    {saves.state === "loading" && <p>{t("views.media.recoverability.savesLoading")}</p>}
    {saves.state === "loaded" && <p>{saves.count > 0
      ? t("views.media.recoverability.savesIncluded", { count: saves.count })
      : t("views.media.recoverability.noSaves")}</p>}
    {saves.state === "error" && <p role="alert">{t("views.media.recoverability.savesError")}: {saves.message}</p>}
    <p>{t("views.media.recoverability.store", { store: t(`stores.${store}`) })}</p>
    <p>{t(guidanceKey)}</p>
    <p>{t("views.media.recoverability.offlineUnknown")}</p>
    <p className="text-amber-200">{t("views.media.recoverability.limitations")}</p>
    <OfflinePlayReport key={JSON.stringify(["offline", path, archiveId])} path={path} archiveId={archiveId} disabled={disabled} />
    <RememberedArchiveLocations key={JSON.stringify(["locations", path, archiveId])} path={path} archiveId={archiveId}
      discovered={copies.state === "loaded" ? copies.result.copies.map((copy) => copy.path) : []}
      disabled={disabled} onInspect={onInspectCopy} />
    <div className="space-y-2 border-t border-white/10 pt-2">
      <h5 className="font-semibold text-white">{t("volumeDiscovery.title")}</h5>
      <p>{t("volumeDiscovery.hint")}</p>
      <button type="button" className="rounded border border-white/20 px-2 py-1 disabled:opacity-50" onClick={() => void searchVolumes()} disabled={disabled || volumes.state === "loading"}>
        {t(volumes.state === "loading" ? "volumeDiscovery.searching" : "volumeDiscovery.search")}
      </button>
      {volumes.state === "error" && <p role="alert">{t("volumeDiscovery.error")}: {volumes.message}</p>}
      {volumes.state === "loaded" && <>
        <p>{t("volumeDiscovery.summary", { found: volumes.report.total - volumes.report.notDiscovered.length, total: volumes.report.total })}</p>
        {volumes.report.notDiscovered.length > 0 && <p>{t("volumeDiscovery.notDiscovered")}: {volumes.report.notDiscovered.join(", ")}</p>}
        {volumes.report.issues.map((issue) => <p role="alert" key={`${issue.index}:${issue.path}`} className="break-all">{t("volumeDiscovery.issue", { index: issue.index, path: issue.path })}: {issue.message}</p>)}
      </>}
    </div>
    <div className="space-y-2 border-t border-white/10 pt-2">
      <h5 className="font-semibold text-white">{t("archiveCopies.title")}</h5>
      <p>{t("archiveCopies.hint")}</p>
      <button type="button" className="rounded border border-white/20 px-2 py-1 disabled:opacity-50" onClick={() => void searchCopies()} disabled={disabled || copies.state === "loading"}>
        {t(copies.state === "loading" ? "archiveCopies.searching" : "archiveCopies.search")}
      </button>
      {copies.state === "error" && <p role="alert">{t("archiveCopies.error")}: {copies.message}</p>}
      {copies.state === "loaded" && <>
        {copies.result.copies.length === 0 && <p>{t("archiveCopies.none")}</p>}
        {copies.result.copies.map((copy) => <div key={copy.path} className="break-all">
          {onInspectCopy
            ? <button type="button" className="text-left text-cyan-300 underline disabled:opacity-50" disabled={disabled} onClick={() => onInspectCopy(copy.path)}>{copy.path}</button>
            : <span>{copy.path}</span>}
          <p>{copy.lastVerifiedAt
            ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(copy.lastVerifiedAt, i18n.language) })
            : t("verificationHistory.none")}</p>
        </div>)}
        {copies.result.errors.map((error) => <p role="alert" key={error.folder}>{t("archiveCopies.folderError", { folder: error.folder })}: {error.message}</p>)}
      </>}
    </div>
  </section>;
}
