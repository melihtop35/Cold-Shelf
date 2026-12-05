import { describe, expect, it } from "vitest";
import { normalizeAppLanguage, SUPPORTED_LANGUAGES } from "../i18n";
import ar from "../i18n/locales/ar.json";
import de from "../i18n/locales/de.json";
import en from "../i18n/locales/en.json";
import es from "../i18n/locales/es.json";
import fr from "../i18n/locales/fr.json";
import ja from "../i18n/locales/ja.json";
import pt from "../i18n/locales/pt.json";
import ru from "../i18n/locales/ru.json";
import tr from "../i18n/locales/tr.json";
import zh from "../i18n/locales/zh.json";

function collectLeafKeys(obj: Record<string, unknown>, prefix = ""): Array<[string, unknown]> {
  const entries: Array<[string, unknown]> = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      entries.push(...collectLeafKeys(v as Record<string, unknown>, path));
    } else {
      entries.push([path, v]);
    }
  }
  return entries;
}

function collectPlaceholders(value: unknown): string[] {
  return [...String(value).matchAll(/\{\{\s*([^},\s]+).*?\}\}/g)]
    .map((match) => match[1])
    .sort();
}

describe("i18n localization parity", () => {
  it("uses English as the default and normalizes supported regional language codes", () => {
    expect(SUPPORTED_LANGUAGES.map(({ code }) => code)).toEqual([
      "en",
      "tr",
      "es",
      "fr",
      "de",
      "pt",
      "zh",
      "ru",
      "ja",
      "ar",
    ]);
    expect(normalizeAppLanguage(undefined)).toBe("en");
    expect(normalizeAppLanguage("")).toBe("en");
    expect(normalizeAppLanguage("xx-YY")).toBe("en");
    expect(normalizeAppLanguage("tr-TR")).toBe("tr");
    expect(normalizeAppLanguage("pt-BR")).toBe("pt");
    expect(normalizeAppLanguage("ar-SA")).toBe("ar");
  });

  it("keeps 100% key parity and non-empty strings across every supported language", () => {
    const locales = { en, tr, es, fr, de, pt, zh, ru, ja, ar };
    const enLeaves = new Map(collectLeafKeys(en as Record<string, unknown>));

    for (const [localeName, locale] of Object.entries(locales)) {
      const leaves = new Map(collectLeafKeys(locale as Record<string, unknown>));
      for (const [key, val] of enLeaves) {
        expect(leaves.has(key), `Missing ${localeName.toUpperCase()} key: ${key}`).toBe(true);
        expect(typeof val, `Reference ${key} is not a string`).toBe("string");
        expect(
          String(val).trim().length,
          `Empty EN string: ${key}`,
        ).toBeGreaterThan(0);
        expect(
          collectPlaceholders(leaves.get(key)),
          `Placeholder mismatch in ${localeName.toUpperCase()}: ${key}`,
        ).toEqual(collectPlaceholders(val));
      }

      for (const [key, val] of leaves) {
        expect(enLeaves.has(key), `Unexpected ${localeName.toUpperCase()} key: ${key}`).toBe(true);
        expect(typeof val, `${localeName.toUpperCase()} value is not a string: ${key}`).toBe(
          "string",
        );
        expect(
          String(val).trim().length,
          `Empty ${localeName.toUpperCase()} string: ${key}`,
        ).toBeGreaterThan(0);
      }
    }
  });
});
