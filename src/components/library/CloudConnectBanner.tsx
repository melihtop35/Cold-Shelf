import { Cloud } from "lucide-react";
import { useTranslation } from "react-i18next";

interface CloudConnectBannerProps {
  onOpenAccountsSettings: () => void;
}

export function CloudConnectBanner({
  onOpenAccountsSettings,
}: CloudConnectBannerProps) {
  const { t } = useTranslation();

  return (
    <div data-cs-part="library-cloud-banner" className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] px-4 py-3">
      <div className="flex items-center gap-3">
        <Cloud className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
        <div>
          <p className="text-xs font-semibold text-white">
            {t("views.library.cloudSignInCtaTitle")}
          </p>
          <p className="text-[11px] text-zinc-400">
            {t("views.library.cloudSignInCtaBody")}
          </p>
        </div>
      </div>
      <button
        type="button"
        onClick={onOpenAccountsSettings}
        className="rounded-sm border border-amber-500/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
      >
        {t("views.library.cloudSignInCtaButton")}
      </button>
    </div>
  );
}
