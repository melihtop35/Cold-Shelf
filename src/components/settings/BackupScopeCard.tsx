import { useTranslation } from "react-i18next";

export function BackupScopeCard() {
  const { t } = useTranslation();

  return (
    <div className="@container space-y-2 rounded-sm border border-white/[0.08] bg-[color:var(--surface-base)] p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-semibold text-zinc-200">{t("appBackup.scope.title")}</span>
        <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
          {t("appBackup.encryption.unencryptedBadge")}
        </span>
      </div>
      <p className="text-[11px] text-amber-200/90">
        {t("appBackup.encryption.unencryptedNote")}
      </p>
      <div className="grid gap-2 @xl:grid-cols-2">
        <div className="space-y-1 rounded-sm border border-emerald-500/20 bg-emerald-500/[0.04] p-2">
          <p className="font-semibold text-emerald-300">{t("appBackup.scope.includedTitle")}</p>
          <p className="text-[11px] leading-relaxed text-zinc-300">
            {t("appBackup.scope.includedList")}
          </p>
        </div>
        <div className="space-y-1 rounded-sm border border-white/[0.08] bg-white/[0.02] p-2">
          <p className="font-semibold text-zinc-200">{t("appBackup.scope.excludedTitle")}</p>
          <p className="text-[11px] leading-relaxed text-zinc-400">
            {t("appBackup.scope.excludedList")}
          </p>
        </div>
      </div>
    </div>
  );
}
