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
      className="inline-flex items-center gap-0.5 rounded-sm border border-white/10 bg-[#111318] p-0.5 font-mono"
      role="group"
      aria-label={t("language.label")}
    >
      <Languages className="ml-1.5 mr-1 h-3 w-3 text-zinc-500" aria-hidden="true" />
      {options.map((opt) => {
        const active = current === opt.code;
        return (
          <button
            key={opt.code}
            type="button"
            onClick={() => setAppLanguage(opt.code)}
            aria-pressed={active}
            className={`rounded-sm px-2 py-1 text-[11px] font-bold tracking-wider transition-colors ${
              active
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:bg-[#181B22] hover:text-white"
            }`}
          >
            {t(opt.labelKey)}
          </button>
        );
      })}
    </div>
  );
}
