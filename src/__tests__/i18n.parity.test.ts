import { describe, expect, it } from "vitest";
import en from "../i18n/locales/en.json";
import tr from "../i18n/locales/tr.json";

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

describe("i18n localization parity (en.json <-> tr.json)", () => {
  it("keeps 100% key parity and non-empty strings across English and Turkish", () => {
    const enLeaves = new Map(collectLeafKeys(en as Record<string, unknown>));
    const trLeaves = new Map(collectLeafKeys(tr as Record<string, unknown>));

    for (const [key, val] of enLeaves) {
      expect(trLeaves.has(key), `Missing Turkish key: ${key}`).toBe(true);
      expect(typeof val).toBe("string");
      expect(String(val).trim().length, `Empty EN string: ${key}`).toBeGreaterThan(0);
    }

    for (const [key, val] of trLeaves) {
      expect(enLeaves.has(key), `Missing English key: ${key}`).toBe(true);
      expect(typeof val).toBe("string");
      expect(String(val).trim().length, `Empty TR string: ${key}`).toBeGreaterThan(0);
    }
  });
});
