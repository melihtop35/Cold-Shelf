import { useTranslation } from "react-i18next";
import { setAppLanguage, type SupportedLanguage } from "../../i18n";

interface GeneralSettingsProps {
  currentLang: SupportedLanguage;
}

export function GeneralSettings({ currentLang }: GeneralSettingsProps) {
  const { t } = useTranslation();

  return (
    <section className="rounded-md border border-white/[0.08] bg-[#111318] p-5">
      <h2 className="text-base font-semibold text-white">
        {t("views.settings.languageSection")}
      </h2>
      <p className="mt-1 text-sm text-zinc-400">{t("views.settings.languageHint")}</p>
      <div className="mt-4 flex gap-3">
        <button
          type="button"
          onClick={() => setAppLanguage("en")}
          className={`rounded-sm border px-4 py-2 text-sm font-medium transition-colors ${
            currentLang === "en"
              ? "border-amber-500 bg-amber-500/15 text-amber-200"
              : "border-white/15 bg-[#181B22] text-zinc-300 hover:text-white"
          }`}
        >
          {t("language.englishFull")}
        </button>
        <button
          type="button"
          onClick={() => setAppLanguage("tr")}
          className={`rounded-sm border px-4 py-2 text-sm font-medium transition-colors ${
            currentLang === "tr"
              ? "border-amber-500 bg-amber-500/15 text-amber-200"
              : "border-white/15 bg-[#181B22] text-zinc-300 hover:text-white"
          }`}
        >
          {t("language.turkishFull")}
        </button>
      </div>
    </section>
  );
}
