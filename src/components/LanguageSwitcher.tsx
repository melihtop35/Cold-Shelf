import { Languages } from "lucide-react";
import { useTranslation } from "react-i18next";
import { setAppLanguage, type SupportedLanguage } from "../i18n";

export function LanguageSwitcher() {
  const { t, i18n } = useTranslation();
  const current: SupportedLanguage = i18n.language === "tr" ? "tr" : "en";

  const options: Array<{ code: SupportedLanguage; labelKey: string }> = [
    { code: "en", labelKey: "language.en" },
    { code: "tr", labelKey: "language.tr" },
  ];

  return (
    <div
      className="inline-flex items-center gap-1 rounded-lg border border-slate-800 bg-slate-900/80 p-1"
      role="group"
      aria-label={t("language.label")}
    >
      <Languages className="ml-1.5 h-3.5 w-3.5 text-slate-400" aria-hidden="true" />
      {options.map((opt) => {
        const active = current === opt.code;
        return (
          <button
            key={opt.code}
            type="button"
            onClick={() => setAppLanguage(opt.code)}
            aria-pressed={active}
            className={`rounded-md px-2.5 py-1 text-xs font-semibold transition-colors ${
              active
                ? "bg-sky-500 text-slate-950"
                : "text-slate-300 hover:bg-slate-800 hover:text-white"
            }`}
          >
            {t(opt.labelKey)}
          </button>
        );
      })}
    </div>
  );
}
