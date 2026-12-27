import { useTranslation } from "react-i18next";
import { formatBytes, type BackupRecoveryRehearsal } from "../../types/ipc";

export function BackupRehearsalPanel({ rehearsal }: { rehearsal: BackupRecoveryRehearsal }) {
  const { t } = useTranslation();

  return (
    <div className="@container space-y-2 rounded-sm border border-emerald-500/35 bg-[color:var(--surface-base)] p-3 text-xs text-zinc-200">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="font-semibold text-emerald-300">
          {t("backupRehearsal.passedBanner")}
        </p>
        <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
          {t("appBackup.encryption.unencryptedVersionedBadge", {
            version: rehearsal.preview.formatVersion,
          })}
        </span>
      </div>

      <div className="grid gap-1.5 text-[11px] text-zinc-300 @lg:grid-cols-2">
        <p>
          {t("backupRehearsal.integrityCheck")}:{" "}
          <span className={rehearsal.sqliteIntegrityOk ? "text-emerald-300" : "text-rose-300"}>
            {rehearsal.sqliteIntegrityOk ? t("backupRehearsal.ok") : t("backupRehearsal.failed")}
          </span>
        </p>
        <p>
          {t("backupRehearsal.schemaCheck")}:{" "}
          <span className={rehearsal.catalogSchemaCompatible ? "text-emerald-300" : "text-rose-300"}>
            {rehearsal.catalogSchemaCompatible ? t("backupRehearsal.ok") : t("backupRehearsal.failed")}
          </span>
        </p>
        <p>
          {t("backupRehearsal.accountsCheck")}:{" "}
          <span className={rehearsal.accountsExcluded ? "text-emerald-300" : "text-rose-300"}>
            {rehearsal.accountsExcluded ? t("backupRehearsal.excludedOk") : t("backupRehearsal.failed")}
          </span>
        </p>
        <p>
          {t("backupRehearsal.schedulingCheck")}:{" "}
          <span className={rehearsal.schedulingDisabledAfterRestore ? "text-emerald-300" : "text-amber-300"}>
            {rehearsal.schedulingDisabledAfterRestore ? t("backupRehearsal.disabledOk") : t("backupRehearsal.failed")}
          </span>
        </p>
      </div>

      <p className="text-[11px] text-zinc-300">
        {t("backupRehearsal.countsSummary", {
          games: rehearsal.catalogGameCount,
          archives: rehearsal.shelfArchiveCount,
          personal: rehearsal.personalGameCount,
          saves: rehearsal.verifiedSaveLocationCount,
          designs: rehearsal.printDesignCount,
          artwork: rehearsal.personalArtworkVerifiedCount,
        })}
      </p>

      <p className="text-[11px] text-zinc-400">
        {rehearsal.liveDataFreeBytes == null
          ? t("backupRehearsal.restoreSpaceUnknown", {
              required: formatBytes(rehearsal.estimatedRestoreRequiredBytes),
            })
          : t("backupRehearsal.restoreSpaceSummary", {
              free: formatBytes(rehearsal.liveDataFreeBytes),
              required: formatBytes(rehearsal.estimatedRestoreRequiredBytes),
            })}
      </p>

      {rehearsal.sufficientSpaceForRestore === false && (
        <p role="alert" className="text-[11px] text-amber-300">
          {t("backupRehearsal.insufficientRestoreSpace", {
            free: formatBytes(rehearsal.liveDataFreeBytes ?? 0),
            required: formatBytes(rehearsal.estimatedRestoreRequiredBytes),
          })}
        </p>
      )}

      {rehearsal.rehearsalOutputDir && (
        <p className="break-all text-[11px] text-emerald-200">
          {t("backupRehearsal.exportedFolder", { path: rehearsal.rehearsalOutputDir })}
        </p>
      )}

      {rehearsal.warnings.length > 0 && (
        <div className="space-y-1 text-[11px] text-amber-300">
          <p className="font-semibold">{t("backupRehearsal.warningsTitle")}</p>
          <ul className="list-inside list-disc space-y-0.5 break-words">
            {rehearsal.warnings.map((warning) => (
              <li key={warning}>{warning}</li>
            ))}
          </ul>
        </div>
      )}

      {rehearsal.preview.inaccessiblePaths.length > 0 && (
        <div className="space-y-1 text-[11px] text-zinc-400">
          <p>{t("appBackup.missingPaths")}</p>
          <ul className="list-inside list-disc break-all">
            {rehearsal.preview.inaccessiblePaths.map((path) => (
              <li key={path}>{path}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
