import type {
  GroupedGameEntry,
  MetadataSearchCandidate,
  StoreKind,
  UnifiedGameEntry,
} from "../types/ipc";
import {
  defaultCopyPlatformLabel,
  missingMetadataFields,
  unambiguousPersonalData,
} from "./personalFilters";

export type SearchFilterKey =
  | "year"
  | "tag"
  | "provider"
  | "store"
  | "dev"
  | "pub"
  | "id"
  | "platform"
  | "edition"
  | "rating"
  | "missing";

export interface ParsedFilterToken {
  key: SearchFilterKey;
  rawKey: string;
  value: string;
  rawToken: string;
}

export interface ParsedSearchQuery {
  textQuery: string;
  filters: ParsedFilterToken[];
}

function foldAscii(input: string): string {
  return input
    .replace(/[áàâäãåāăą]/g, "a")
    .replace(/[ÁÀÂÄÃÅĀĂĄ]/g, "A")
    .replace(/[éèêëēĕėęě]/g, "e")
    .replace(/[ÉÈÊËĒĔĖĘĚ]/g, "E")
    .replace(/[íìîïĩīĭįı]/g, "i")
    .replace(/[ÍÌÎÏĨĪĬĮİ]/g, "I")
    .replace(/[óòôöõøōŏő]/g, "o")
    .replace(/[ÓÒÔÖÕØŌŎŐ]/g, "O")
    .replace(/[úùûüũūŭůűų]/g, "u")
    .replace(/[ÚÙÛÜŨŪŬŮŰŲ]/g, "U")
    .replace(/[çćĉċč]/g, "c")
    .replace(/[ÇĆĈĊČ]/g, "C")
    .replace(/[şśŝš]/g, "s")
    .replace(/[ŞŚŜŠ]/g, "S")
    .replace(/[ğĝġģ]/g, "g")
    .replace(/[ĞĜĠĢ]/g, "G")
    .replace(/[ñńņň]/g, "n")
    .replace(/[ÑŃŅŇ]/g, "N")
    .replace(/[žźż]/g, "z")
    .replace(/[ŽŹŻ]/g, "Z")
    .replace(/[ýÿŷ]/g, "y")
    .replace(/[ÝŸŶ]/g, "Y")
    .toLowerCase();
}

function classifyFilterKey(rawKey: string): SearchFilterKey | null {
  switch (foldAscii(rawKey)) {
    case "year":
    case "y":
    case "yil":
      return "year";
    case "tag":
    case "genre":
    case "tur":
      return "tag";
    case "provider":
    case "source":
    case "kaynak":
      return "provider";
    case "store":
    case "magaza":
      return "store";
    case "dev":
    case "developer":
    case "gelistirici":
      return "dev";
    case "pub":
    case "publisher":
    case "yayinci":
      return "pub";
    case "id":
      return "id";
    case "platform":
    case "plat":
    case "system":
      return "platform";
    case "edition":
    case "ed":
    case "surum":
      return "edition";
    case "rating":
    case "rate":
    case "puan":
      return "rating";
    case "missing":
    case "eksik":
      return "missing";
    default:
      return null;
  }
}

function tokenizePreservingQuotes(raw: string): string[] {
  const tokens: string[] = [];
  let current = "";
  let quote: string | null = null;

  for (const ch of raw) {
    if (quote !== null) {
      current += ch;
      if (ch === quote) {
        quote = null;
      }
    } else if (/\s/.test(ch)) {
      if (current.length > 0) {
        tokens.push(current);
        current = "";
      }
    } else {
      if ((ch === '"' || ch === "'") && current.startsWith("#") && current.includes(":")) {
        quote = ch;
      }
      current += ch;
    }
  }
  if (current.length > 0) {
    tokens.push(current);
  }
  return tokens;
}

function unquoteValue(raw: string): string {
  const trimmed = raw.trim();
  if (
    trimmed.length >= 2 &&
    ((trimmed.startsWith('"') && trimmed.endsWith('"')) ||
      (trimmed.startsWith("'") && trimmed.endsWith("'")))
  ) {
    return trimmed.slice(1, -1);
  }
  if (trimmed.startsWith('"') || trimmed.startsWith("'")) {
    return trimmed.slice(1);
  }
  return trimmed;
}

export function parseSearchQuery(raw: string): ParsedSearchQuery {
  const textParts: string[] = [];
  const filters: ParsedFilterToken[] = [];

  for (const token of tokenizePreservingQuotes(raw)) {
    if (token.startsWith("#")) {
      const colonIdx = token.indexOf(":");
      if (colonIdx > 1) {
        const rawKey = token.slice(1, colonIdx);
        const key = classifyFilterKey(rawKey);
        if (key !== null) {
          const rawVal = token.slice(colonIdx + 1);
          const value = unquoteValue(rawVal).trim();
          if (value.length > 0) {
            filters.push({
              key,
              rawKey,
              value,
              rawToken: token,
            });
          }
          // Incomplete tokens like "#year:" are stripped from textQuery either way.
          continue;
        }
      }
    }
    textParts.push(token);
  }

  return {
    textQuery: textParts.join(" "),
    filters,
  };
}

function extractFourDigitYear(raw: string | null | undefined): number | null {
  if (!raw) return null;
  const match = raw.match(/(19[7-9]\d|20\d{2}|2100)/);
  if (!match) return null;
  const parsed = Number.parseInt(match[1], 10);
  return Number.isFinite(parsed) ? parsed : null;
}

function matchesSingleYearClause(year: number, clause: string): boolean {
  const s = clause.trim().toLowerCase();
  if (!s) return false;

  if (s.startsWith(">=")) {
    const target = Number.parseInt(s.slice(2).trim(), 10);
    return Number.isFinite(target) && year >= target;
  }
  if (s.startsWith("<=")) {
    const target = Number.parseInt(s.slice(2).trim(), 10);
    return Number.isFinite(target) && year <= target;
  }
  if (s.startsWith(">")) {
    const target = Number.parseInt(s.slice(1).trim(), 10);
    return Number.isFinite(target) && year > target;
  }
  if (s.startsWith("<")) {
    const target = Number.parseInt(s.slice(1).trim(), 10);
    return Number.isFinite(target) && year < target;
  }

  const rangeMatch = s.match(/^(\d{4})\s*(?:\.\.|-)\s*(\d{4})$/);
  if (rangeMatch) {
    const y1 = Number.parseInt(rangeMatch[1], 10);
    const y2 = Number.parseInt(rangeMatch[2], 10);
    const lo = Math.min(y1, y2);
    const hi = Math.max(y1, y2);
    return year >= lo && year <= hi;
  }

  const decadeS = s.match(/^(\d{4})s$/);
  if (decadeS) {
    const base = Number.parseInt(decadeS[1], 10);
    return year >= base && year <= base + 9;
  }

  const decadeX = s.match(/^(\d{3})x$/);
  if (decadeX) {
    const base = Number.parseInt(decadeX[1], 10) * 10;
    return year >= base && year <= base + 9;
  }

  if (/^\d{3}$/.test(s)) {
    const base = Number.parseInt(s, 10) * 10;
    return year >= base && year <= base + 9;
  }

  if (/^\d{4}$/.test(s)) {
    return year === Number.parseInt(s, 10);
  }

  return false;
}

export function matchesYearFilter(
  releaseYear: string | null | undefined,
  expr: string,
): boolean {
  const year = extractFourDigitYear(releaseYear);
  if (year === null) return false;
  const clauses = expr
    .split(",")
    .map((p) => p.trim())
    .filter(Boolean);
  if (clauses.length === 0) return true;
  return clauses.some((clause) => matchesSingleYearClause(year, clause));
}

function canonicalizeMetadataProvider(raw: string): string {
  switch (foldAscii(raw.trim())) {
    case "steam":
      return "steam";
    case "gog":
    case "gog_product":
    case "gog.com":
      return "gog";
    case "epic":
    case "epic_graphql":
    case "epicgames":
    case "egs":
      return "epic_graphql";
    case "xbox":
    case "ms":
    case "microsoft":
    case "microsoft_store":
    case "msstore":
    case "gamepass":
      return "microsoft_store";
    case "lutris":
      return "lutris";
    case "pcgw":
    case "pcgamingwiki":
      return "pcgamingwiki";
    case "wiki":
    case "wikipedia":
      return "wikipedia";
    default:
      return foldAscii(raw.trim());
  }
}

export function matchesProviderFilter(provider: string, expr: string): boolean {
  const candProvider = canonicalizeMetadataProvider(provider);
  const parts = expr
    .split(",")
    .map((p) => canonicalizeMetadataProvider(p))
    .filter(Boolean);
  if (parts.length === 0) return true;
  return parts.some((p) => p === candProvider);
}

function canonicalizeStoreKind(raw: string): string {
  switch (foldAscii(raw.trim())) {
    case "steam":
      return "steam";
    case "gog":
    case "gog.com":
      return "gog";
    case "epic":
    case "epicgames":
    case "epic_graphql":
    case "egs":
      return "epic";
    case "amazon":
    case "prime":
    case "primegaming":
      return "amazon";
    case "ea":
    case "origin":
      return "ea";
    case "ubisoft":
    case "ubi":
    case "uplay":
      return "ubisoft";
    case "xbox":
    case "ms":
    case "microsoft":
    case "microsoft_store":
    case "gamepass":
      return "xbox";
    case "playstation":
    case "ps":
    case "psn":
      return "playstation";
    case "manual":
    case "drm-free":
    case "drmfree":
    case "local":
      return "manual";
    default:
      return foldAscii(raw.trim());
  }
}

function parseCommaTerms(expr: string): string[] {
  return expr
    .split(",")
    .map((part) => foldAscii(part.trim()))
    .filter(Boolean);
}

export function matchesCandidateFilters(
  candidate: MetadataSearchCandidate,
  parsed: ParsedSearchQuery,
): boolean {
  const yearFilters = parsed.filters.filter((f) => f.key === "year");
  if (yearFilters.length > 0) {
    if (!yearFilters.some((f) => matchesYearFilter(candidate.releaseYear, f.value))) {
      return false;
    }
  }

  const tagFilters = parsed.filters.filter((f) => f.key === "tag");
  if (tagFilters.length > 0) {
    const foldedGenres = candidate.genres.map((g) => foldAscii(g));
    if (foldedGenres.length === 0) return false;
    const allTagsMatch = tagFilters.every((tf) => {
      const terms = parseCommaTerms(tf.value);
      return terms.some((term) => foldedGenres.some((g) => g.includes(term)));
    });
    if (!allTagsMatch) return false;
  }

  const providerFilters = parsed.filters.filter(
    (f) => f.key === "provider" || f.key === "store",
  );
  if (providerFilters.length > 0) {
    if (!providerFilters.some((pf) => matchesProviderFilter(candidate.provider, pf.value))) {
      return false;
    }
  }

  const devFilters = parsed.filters.filter((f) => f.key === "dev");
  if (devFilters.length > 0) {
    if (!candidate.developer) return false;
    const foldedDev = foldAscii(candidate.developer);
    const allDevMatch = devFilters.every((df) =>
      parseCommaTerms(df.value).some((term) => foldedDev.includes(term)),
    );
    if (!allDevMatch) return false;
  }

  const pubFilters = parsed.filters.filter((f) => f.key === "pub");
  if (pubFilters.length > 0) {
    if (!candidate.publisher) return false;
    const foldedPub = foldAscii(candidate.publisher);
    const allPubMatch = pubFilters.every((pf) =>
      parseCommaTerms(pf.value).some((term) => foldedPub.includes(term)),
    );
    if (!allPubMatch) return false;
  }

  const idFilters = parsed.filters.filter((f) => f.key === "id");
  if (idFilters.length > 0) {
    const candId = candidate.providerId.toLowerCase();
    const matchesAnyId = idFilters.some((idf) =>
      parseCommaTerms(idf.value).some((term) => candId.includes(term)),
    );
    if (!matchesAnyId) return false;
  }

  return true;
}

function matchesRatingExpression(rating: number | null, expr: string): boolean {
  const clauses = expr
    .split(",")
    .map((p) => foldAscii(p.trim()))
    .filter(Boolean);
  if (clauses.length === 0) return true;
  return clauses.some((clause) => {
    if (clause === "unrated" || clause === "none" || clause === "0" || clause === "puansiz") {
      return rating == null;
    }
    if (clause.startsWith(">=")) {
      const target = Number.parseInt(clause.slice(2).trim(), 10);
      return rating != null && Number.isFinite(target) && rating >= target;
    }
    if (clause.startsWith("<=")) {
      const target = Number.parseInt(clause.slice(2).trim(), 10);
      return rating != null && Number.isFinite(target) && rating <= target;
    }
    if (clause.startsWith(">")) {
      const target = Number.parseInt(clause.slice(1).trim(), 10);
      return rating != null && Number.isFinite(target) && rating > target;
    }
    if (clause.startsWith("<")) {
      const target = Number.parseInt(clause.slice(1).trim(), 10);
      return rating != null && Number.isFinite(target) && rating < target;
    }
    const exact = Number.parseInt(clause, 10);
    return rating != null && Number.isFinite(exact) && rating === exact;
  });
}

function normalizeMissingTerm(raw: string): string {
  switch (foldAscii(raw.trim())) {
    case "desc":
    case "description":
    case "aciklama":
      return "description";
    case "year":
    case "release_year":
    case "yil":
      return "release_year";
    case "dev":
    case "developer":
    case "gelistirici":
      return "developer";
    case "genre":
    case "genres":
    case "tag":
    case "tur":
      return "genres";
    case "cover":
    case "kapak":
      return "cover";
    case "rating":
    case "rate":
    case "puan":
      return "rating";
    case "any":
    case "herhangi":
      return "any";
    default:
      return foldAscii(raw.trim());
  }
}

export function matchesLibraryGameFilters(
  copies: UnifiedGameEntry[],
  parsed: ParsedSearchQuery,
  personalTitle?: string,
  group?: GroupedGameEntry,
): boolean {
  const q = parsed.textQuery.trim().toLowerCase();
  if (
    q &&
    !personalTitle?.toLowerCase().includes(q) &&
    !copies.some(
      (c) =>
        c.title.toLowerCase().includes(q) || c.storeAppId.toLowerCase().includes(q),
    )
  ) {
    return false;
  }

  if (parsed.filters.length === 0) return true;

  const yearFilters = parsed.filters.filter((f) => f.key === "year");
  if (yearFilters.length > 0) {
    const matchesYear = copies.some((c) =>
      yearFilters.some((yf) => matchesYearFilter(c.metadata?.releaseYear, yf.value)),
    );
    if (!matchesYear) return false;
  }

  const tagFilters = parsed.filters.filter((f) => f.key === "tag");
  if (tagFilters.length > 0) {
    const tags = copies.flatMap((c) => {
      const list = [...(c.metadata?.genres ?? [])];
      if (c.metadata?.franchise) list.push(c.metadata.franchise);
      return list.map((g) => foldAscii(g));
    });
    if (tags.length === 0) return false;
    const allTagsMatch = tagFilters.every((tf) => {
      const terms = parseCommaTerms(tf.value);
      return terms.some((term) => tags.some((t) => t.includes(term)));
    });
    if (!allTagsMatch) return false;
  }

  const storeFilters = parsed.filters.filter(
    (f) => f.key === "store" || f.key === "provider",
  );
  if (storeFilters.length > 0) {
    const copyStores: StoreKind[] = copies.map((c) => c.store);
    const matchesStore = storeFilters.some((sf) =>
      sf.value
        .split(",")
        .map((p) => canonicalizeStoreKind(p))
        .filter(Boolean)
        .some((target) => copyStores.some((s) => s === target)),
    );
    if (!matchesStore) return false;
  }

  const devFilters = parsed.filters.filter((f) => f.key === "dev");
  if (devFilters.length > 0) {
    const devs = copies
      .map((c) => c.metadata?.developer)
      .filter((d): d is string => Boolean(d))
      .map((d) => foldAscii(d));
    if (devs.length === 0) return false;
    const allDevMatch = devFilters.every((df) =>
      parseCommaTerms(df.value).some((term) => devs.some((d) => d.includes(term))),
    );
    if (!allDevMatch) return false;
  }

  const pubFilters = parsed.filters.filter((f) => f.key === "pub");
  if (pubFilters.length > 0) {
    const pubs = copies
      .map((c) => c.metadata?.publisher)
      .filter((p): p is string => Boolean(p))
      .map((p) => foldAscii(p));
    if (pubs.length === 0) return false;
    const allPubMatch = pubFilters.every((pf) =>
      parseCommaTerms(pf.value).some((term) => pubs.some((p) => p.includes(term))),
    );
    if (!allPubMatch) return false;
  }

  const idFilters = parsed.filters.filter((f) => f.key === "id");
  if (idFilters.length > 0) {
    const ids = copies.map((c) => c.storeAppId.toLowerCase());
    const matchesAnyId = idFilters.some((idf) =>
      parseCommaTerms(idf.value).some((term) => ids.some((id) => id.includes(term))),
    );
    if (!matchesAnyId) return false;
  }

  const platformFilters = parsed.filters.filter((f) => f.key === "platform");
  const editionFilters = parsed.filters.filter((f) => f.key === "edition");
  const ratingFilters = parsed.filters.filter((f) => f.key === "rating");
  if (platformFilters.length || editionFilters.length || ratingFilters.length) {
    const shared = group ? unambiguousPersonalData(group) : undefined;
    const personal = new Map((group?.personal ?? []).map((copy) => [copy.gameKey, copy.data]));
    const matchesCopy = copies.some((copy) => {
      const data = shared ?? personal.get(`${copy.store}:${copy.storeAppId}`);
      const platform = foldAscii(data?.platformLabel?.trim() || defaultCopyPlatformLabel(copy));
      const edition = foldAscii(data?.edition ?? "");
      return platformFilters.every((filter) =>
        parseCommaTerms(filter.value).some((term) => platform.includes(term)),
      ) && editionFilters.every((filter) =>
        parseCommaTerms(filter.value).some((term) => edition.includes(term)),
      ) && ratingFilters.every((filter) => matchesRatingExpression(data?.rating ?? null, filter.value));
    });
    if (!matchesCopy) return false;
  }

  const missingFilters = parsed.filters.filter((f) => f.key === "missing");
  if (missingFilters.length > 0) {
    if (!group) return false;
    const missing = missingMetadataFields(group, group.primary);
    const matchesMissing = missingFilters.every((mf) => {
      const terms = parseCommaTerms(mf.value).map(normalizeMissingTerm);
      return terms.some((term) =>
        term === "any" ? missing.length > 0 : missing.some((field) => field === term),
      );
    });
    if (!matchesMissing) return false;
  }

  return true;
}

export function insertFilterToken(currentQuery: string, tokenPrefix: string): string {
  const trimmedEnd = currentQuery.trimEnd();
  if (!trimmedEnd) {
    return tokenPrefix;
  }
  const tokens = tokenizePreservingQuotes(trimmedEnd);
  const last = tokens[tokens.length - 1];
  if (last && last.toLowerCase() === tokenPrefix.toLowerCase()) {
    return `${trimmedEnd}`;
  }
  if (last && last.startsWith("#") && last.endsWith(":")) {
    return `${tokens.slice(0, -1).join(" ")}${tokens.length > 1 ? " " : ""}${tokenPrefix}`;
  }
  return `${trimmedEnd} ${tokenPrefix}`;
}

export function removeFilterToken(
  currentQuery: string,
  token: ParsedFilterToken,
): string {
  const tokens = tokenizePreservingQuotes(currentQuery);
  let removed = false;
  const remaining = tokens.filter((t) => {
    if (!removed && t === token.rawToken) {
      removed = true;
      return false;
    }
    return true;
  });
  return remaining.join(" ");
}

export function clearFilterTokens(currentQuery: string): string {
  return parseSearchQuery(currentQuery).textQuery;
}
