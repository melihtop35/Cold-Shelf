import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import tr from "./locales/tr.json";
import es from "./locales/es.json";
import fr from "./locales/fr.json";
import de from "./locales/de.json";
import pt from "./locales/pt.json";
import zh from "./locales/zh.json";
import ru from "./locales/ru.json";
import ja from "./locales/ja.json";
import ar from "./locales/ar.json";

export const LANGUAGE_STORAGE_KEY = "coldshelf.language";

export const SUPPORTED_LANGUAGES = [
  { code: "en", label: "English" },
  { code: "tr", label: "Türkçe" },
  { code: "es", label: "Español" },
  { code: "fr", label: "Français" },
  { code: "de", label: "Deutsch" },
  { code: "pt", label: "Português" },
  { code: "zh", label: "简体中文" },
  { code: "ru", label: "Русский" },
  { code: "ja", label: "日本語" },
  { code: "ar", label: "العربية" },
] as const;

export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number]["code"];

export function normalizeAppLanguage(language: string | null | undefined): SupportedLanguage {
  const normalized = language?.trim().toLowerCase().split("-")[0];
  return SUPPORTED_LANGUAGES.find(({ code }) => code === normalized)?.code ?? "en";
}

function getInitialLanguage(): SupportedLanguage {
  if (typeof window === "undefined") {
    return "en";
  }
  return normalizeAppLanguage(window.localStorage.getItem(LANGUAGE_STORAGE_KEY));
}

function syncDocumentLanguage(language: string | null | undefined): void {
  if (typeof document === "undefined") return;
  const normalized = normalizeAppLanguage(language);
  document.documentElement.lang = normalized;
  document.documentElement.dir = normalized === "ar" ? "rtl" : "ltr";
}

void i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    tr: { translation: tr },
    es: { translation: es },
    fr: { translation: fr },
    de: { translation: de },
    pt: { translation: pt },
    zh: { translation: zh },
    ru: { translation: ru },
    ja: { translation: ja },
    ar: { translation: ar },
  },
  lng: getInitialLanguage(),
  fallbackLng: "en",
  interpolation: {
    escapeValue: false,
  },
});

i18n.on("languageChanged", syncDocumentLanguage);
syncDocumentLanguage(i18n.resolvedLanguage ?? i18n.language);

export function setAppLanguage(lang: SupportedLanguage): void {
  if (typeof window !== "undefined") {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, lang);
  }
  syncDocumentLanguage(lang);
  void i18n.changeLanguage(lang);
}

export default i18n;
