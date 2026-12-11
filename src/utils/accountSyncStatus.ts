import type { AccountSyncStatus, LinkedAccountInfo, StoreKind } from "../types/ipc";

export const STALE_SYNC_THRESHOLD_MS = 7 * 24 * 60 * 60 * 1000;

export type AccountDisplayStatus =
  | "complete"
  | "stale"
  | "partial"
  | "failed"
  | "expired"
  | "unverified";

export interface ClassifiedAccountSyncState {
  status: AccountDisplayStatus;
  tone: "emerald" | "amber" | "rose" | "zinc";
  isStale: boolean;
  hasCompleteSync: boolean;
  needsReconnect: boolean;
  showLastAttempt: boolean;
}

const EXPIRED_NOTE_RE = /expired|renew|sign in again|reconnect|missing/i;
const FAILED_NOTE_RE = /failed/i;

function parseIsoMs(iso: string | null | undefined): number | null {
  if (!iso) return null;
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : null;
}

function classifyCompletedTimestamp(
  lastSyncedAt: string | null | undefined,
  nowMs: number,
): Pick<ClassifiedAccountSyncState, "status" | "tone" | "isStale" | "hasCompleteSync"> {
  const syncedMs = parseIsoMs(lastSyncedAt);
  if (syncedMs === null) {
    return {
      status: "unverified",
      tone: "amber",
      isStale: false,
      hasCompleteSync: false,
    };
  }
  const isStale = nowMs - syncedMs >= STALE_SYNC_THRESHOLD_MS;
  return {
    status: isStale ? "stale" : "complete",
    tone: isStale ? "amber" : "emerald",
    isStale,
    hasCompleteSync: true,
  };
}

export function classifyLinkedAccountState(
  account: LinkedAccountInfo,
  nowMs: number = Date.now(),
): ClassifiedAccountSyncState {
  const hasCompleteSync = parseIsoMs(account.lastSyncedAt) !== null;
  const attemptMs = parseIsoMs(account.lastSyncAttemptAt);
  const syncedMs = parseIsoMs(account.lastSyncedAt);
  const syncStatus: AccountSyncStatus = account.syncStatus ?? "unknown";

  let status: AccountDisplayStatus;
  let tone: "emerald" | "amber" | "rose" | "zinc";
  let isStale = false;
  let needsReconnect = false;

  switch (syncStatus) {
    case "expired":
      status = "expired";
      tone = "rose";
      needsReconnect = true;
      break;
    case "failed":
      status = "failed";
      tone = "rose";
      break;
    case "partial":
      status = "partial";
      tone = "amber";
      break;
    case "complete": {
      const completed = classifyCompletedTimestamp(account.lastSyncedAt, nowMs);
      status = completed.status;
      tone = completed.tone;
      isStale = completed.isStale;
      break;
    }
    case "unknown":
    default: {
      const note = account.statusNote?.trim() ?? "";
      if (note.length > 0) {
        if (EXPIRED_NOTE_RE.test(note)) {
          status = "expired";
          tone = "rose";
          needsReconnect = true;
        } else if (FAILED_NOTE_RE.test(note)) {
          status = "failed";
          tone = "rose";
        } else {
          status = "partial";
          tone = "amber";
        }
      } else {
        const completed = classifyCompletedTimestamp(account.lastSyncedAt, nowMs);
        status = completed.status;
        tone = completed.tone;
        isStale = completed.isStale;
      }
      break;
    }
  }

  const showLastAttempt =
    attemptMs !== null &&
    (syncedMs === null ||
      attemptMs !== syncedMs ||
      status === "partial" ||
      status === "failed" ||
      status === "expired");

  return {
    status,
    tone,
    isStale,
    hasCompleteSync,
    needsReconnect,
    showLastAttempt,
  };
}

export function getProviderLimitationKey(store: StoreKind): string {
  switch (store) {
    case "steam":
      return "views.settings.accounts.providerLimitations.steam";
    case "gog":
      return "views.settings.accounts.providerLimitations.gog";
    case "epic":
      return "views.settings.accounts.providerLimitations.epic";
    case "amazon":
      return "views.settings.accounts.providerLimitations.amazon";
    case "ea":
      return "views.settings.accounts.providerLimitations.ea";
    case "ubisoft":
      return "views.settings.accounts.providerLimitations.ubisoft";
    case "xbox":
      return "views.settings.accounts.providerLimitations.xbox";
    case "playstation":
      return "views.settings.accounts.providerLimitations.playstation";
    case "manual":
    default:
      return "views.settings.accounts.providerLimitations.steam";
  }
}
