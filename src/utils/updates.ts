export type InstallationKind = "windows" | "appimage" | "deb" | "unsupported";

export const UPDATE_CHECK_REQUEST_EVENT = "coldshelf:check-for-updates";

export interface ParsedSemVer {
  major: number;
  minor: number;
  patch: number;
  prerelease: (number | string)[];
}

function parseCoreInt(raw: string): number | null {
  if (!/^(0|[1-9]\d*)$/.test(raw)) return null;
  const num = Number(raw);
  return Number.isSafeInteger(num) ? num : null;
}

export function parseSemVer(version: string): ParsedSemVer | null {
  const trimmed = version.trim();
  const withoutV = trimmed.startsWith("v") || trimmed.startsWith("V") ? trimmed.slice(1) : trimmed;
  const match =
    /^([^+\-\s]+)(?:-([0-9A-Za-z.-]+))?(?:\+([0-9A-Za-z.-]+))?$/.exec(withoutV);
  if (!match) return null;

  const [, core, preRaw, buildRaw] = match;
  if (buildRaw !== undefined) {
    const buildIds = buildRaw.split(".");
    if (buildIds.some((id) => id.length === 0 || !/^[0-9A-Za-z-]+$/.test(id))) {
      return null;
    }
  }

  const coreParts = core.split(".");
  if (coreParts.length !== 3) return null;
  const [major, minor, patch] = coreParts.map(parseCoreInt);
  if (major === null || minor === null || patch === null) return null;

  const prerelease: (number | string)[] = [];
  if (preRaw !== undefined) {
    for (const id of preRaw.split(".")) {
      if (id.length === 0 || !/^[0-9A-Za-z-]+$/.test(id)) return null;
      if (/^\d+$/.test(id)) {
        const num = parseCoreInt(id);
        if (num === null) return null;
        prerelease.push(num);
      } else {
        prerelease.push(id);
      }
    }
  }

  return { major, minor, patch, prerelease };
}

export function isStableVersion(version: string): boolean {
  const parsed = parseSemVer(version);
  return parsed !== null && parsed.prerelease.length === 0;
}

export function compareSemVer(a: string, b: string): number | null {
  const left = parseSemVer(a);
  const right = parseSemVer(b);
  if (!left || !right) return null;

  if (left.major !== right.major) return left.major > right.major ? 1 : -1;
  if (left.minor !== right.minor) return left.minor > right.minor ? 1 : -1;
  if (left.patch !== right.patch) return left.patch > right.patch ? 1 : -1;

  const lPre = left.prerelease;
  const rPre = right.prerelease;
  if (lPre.length === 0 && rPre.length === 0) return 0;
  if (lPre.length === 0) return 1;
  if (rPre.length === 0) return -1;

  const minLen = Math.min(lPre.length, rPre.length);
  for (let i = 0; i < minLen; i += 1) {
    const l = lPre[i];
    const r = rPre[i];
    if (l === r) continue;
    const lNum = typeof l === "number";
    const rNum = typeof r === "number";
    if (lNum && rNum) return l > r ? 1 : -1;
    if (lNum && !rNum) return -1;
    if (!lNum && rNum) return 1;
    return l > r ? 1 : -1;
  }

  if (lPre.length === rPre.length) return 0;
  return lPre.length > rPre.length ? 1 : -1;
}

export function isNewerVersion(
  candidate: string,
  current: string,
  allowPrerelease = false,
): boolean {
  const parsedCandidate = parseSemVer(candidate);
  const parsedCurrent = parseSemVer(current);
  if (!parsedCandidate || !parsedCurrent) return false;
  if (!allowPrerelease && parsedCandidate.prerelease.length > 0) return false;
  const cmp = compareSemVer(candidate, current);
  return cmp !== null && cmp > 0;
}
