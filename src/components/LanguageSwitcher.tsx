import { ChevronDown, Languages } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  normalizeAppLanguage,
  setAppLanguage,
  SUPPORTED_LANGUAGES,
  type SupportedLanguage,
} from "../i18n";

interface LanguageSwitcherProps {
  className?: string;
  onLanguageChange?: (language: SupportedLanguage) => void;
}

export function LanguageSwitcher({ className = "", onLanguageChange }: LanguageSwitcherProps) {
  const { t, i18n } = useTranslation();
  const current = normalizeAppLanguage(i18n.resolvedLanguage ?? i18n.language);

  return (
    <label
      className={`relative inline-flex min-w-36 items-center gap-2 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] pl-3 text-sm text-zinc-200 ${className}`}
    >
      <Languages className="h-3.5 w-3.5 shrink-0 text-amber-400" aria-hidden="true" />
      <select
        value={current}
        aria-label={t("language.label")}
        onChange={(event) => {
          const language = normalizeAppLanguage(event.target.value);
          setAppLanguage(language);
          onLanguageChange?.(language);
        }}
        className="w-full appearance-none bg-transparent py-2 pl-0 pr-8 font-medium text-zinc-200 outline-none"
      >
        {SUPPORTED_LANGUAGES.map(({ code, label }) => (
          <option key={code} value={code} className="bg-[color:var(--surface-plate)] text-zinc-200">
            {label}
          </option>
        ))}
      </select>
      <ChevronDown
        className="pointer-events-none absolute right-2.5 h-3.5 w-3.5 text-zinc-400"
        aria-hidden="true"
      />
    </label>
  );
}
