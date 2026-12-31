import { DEFAULT_APPEARANCE } from "../theme/presets";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { AccountsSettings } from "../components/settings/AccountsSettings";
import {
  DEFAULT_STORE_PRIORITY_ORDER,
  type AppSettings,
  type LinkedAccountInfo,
} from "../types/ipc";
import { classifyLinkedAccountState, STALE_SYNC_THRESHOLD_MS } from "../utils/accountSyncStatus";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(async () => () => undefined),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mocks.invoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mocks.listen(),
}));

function makeSettings(linkedAccounts: LinkedAccountInfo[]): AppSettings {
  return {
    language: "en",
    steamPaths: [],
    gogPaths: [],
    epicPaths: [],
    amazonPaths: [],
    eaPaths: [],
    ubisoftPaths: [],
    manualGames: [],
    emulatorProfiles: [],
    tempDir: "C:\\Temp\\coldshelf",
    archiveFolders: [],
    defaultCompressionLevel: 6,
    linkedAccounts,
    dynamicAmbientLighting: true,
    uiSoundEffects: true,
    printOutputDir: null,
    hideDuplicates: true,
    fuzzyDuplicateMatching: true,
    storePriorityOrder: [...DEFAULT_STORE_PRIORITY_ORDER],
    includeXboxGamePass: false,
    runInBackground: true,
    localPlaytimeTracking: true,
    scheduledBackupDir: null,
    scheduledBackupRetention: { enabled: false, maxCount: null, maxAgeDays: null },
    periodicVerification: { enabled: false, intervalDays: 30, maxArchivesPerRun: 3, includeParityScan: false },
    libraryViewMode: "grid",
    consoleViewMode: "slider",
    uiMode: "desktop",
    consoleFullscreen: false,
    hapticFeedbackEnabled: true,
    hapticIntensity: "balanced",
    uiSoundVolume: 0.5,
    controllerGlyphStyle: "auto",
    appearance: DEFAULT_APPEARANCE,
  };
}

function AccountsHarness({ initialAccounts }: { initialAccounts: LinkedAccountInfo[] }) {
  const [settings, setSettings] = useState<AppSettings>(() => makeSettings(initialAccounts));
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountError, setAccountError] = useState<string | null>(null);
  const onLibraryChanged = vi.fn();

  async function runAccountAction(fn: () => Promise<void>) {
    setAccountBusy(true);
    setAccountError(null);
    try {
      await fn();
      onLibraryChanged();
    } catch (err) {
      setAccountError(err instanceof Error ? err.message : String(err));
    } finally {
      setAccountBusy(false);
    }
  }

  return (
    <AccountsSettings
      settings={settings}
      oauthUrls={null}
      accountBusy={accountBusy}
      accountError={accountError}
      runAccountAction={runAccountAction}
      onSettingsSaved={setSettings}
      onLibraryChanged={onLibraryChanged}
    />
  );
}

describe("Phase 2.20 account sync reliability", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    mocks.invoke.mockReset();
    mocks.listen.mockClear();
  });

  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
  });

  it("classifies complete, stale, partial, failed, expired, unverified, and legacy account states", () => {
    const now = Date.parse("2026-12-11T12:00:00Z");
    const freshIso = new Date(now - 2 * 60 * 60 * 1000).toISOString();
    const staleIso = new Date(now - STALE_SYNC_THRESHOLD_MS - 60_000).toISOString();

    expect(
      classifyLinkedAccountState(
        {
          store: "steam",
          linked: true,
          accountLabel: "User",
          lastSyncedAt: freshIso,
          ownedCount: 10,
          authMode: "webview_session",
          statusNote: null,
          syncStatus: "complete",
          lastSyncAttemptAt: freshIso,
        },
        now,
      ).status,
    ).toBe("complete");

    const stale = classifyLinkedAccountState(
      {
        store: "gog",
        linked: true,
        accountLabel: "User",
        lastSyncedAt: staleIso,
        ownedCount: 15,
        authMode: "webview_session",
        statusNote: null,
        syncStatus: "complete",
        lastSyncAttemptAt: staleIso,
      },
      now,
    );
    expect(stale.status).toBe("stale");
    expect(stale.isStale).toBe(true);

    const partial = classifyLinkedAccountState(
      {
        store: "playstation",
        linked: true,
        accountLabel: "PSN",
        lastSyncedAt: null,
        ownedCount: 3,
        authMode: "npsso_beta",
        statusNote: "Console catalog only",
        syncStatus: "partial",
        lastSyncAttemptAt: freshIso,
      },
      now,
    );
    expect(partial.status).toBe("partial");
    expect(partial.showLastAttempt).toBe(true);

    const expired = classifyLinkedAccountState(
      {
        store: "ea",
        linked: true,
        accountLabel: "EAUser",
        lastSyncedAt: freshIso,
        ownedCount: 9,
        authMode: "webview_session",
        statusNote: "Session expired",
        syncStatus: "expired",
        lastSyncAttemptAt: new Date(now).toISOString(),
      },
      now,
    );
    expect(expired.status).toBe("expired");
    expect(expired.needsReconnect).toBe(true);
    expect(expired.showLastAttempt).toBe(true);

    expect(
      classifyLinkedAccountState(
        {
          store: "epic",
          linked: true,
          accountLabel: "EpicUser",
          lastSyncedAt: null,
          ownedCount: 4,
          authMode: "oauth2",
          statusNote: null,
          syncStatus: "complete",
          lastSyncAttemptAt: freshIso,
        },
        now,
      ).status,
    ).toBe("unverified");

    // Legacy settings.json without syncStatus falls back cleanly from statusNote/timestamps.
    expect(
      classifyLinkedAccountState(
        {
          store: "gog",
          linked: true,
          accountLabel: "OldGog",
          lastSyncedAt: freshIso,
          ownedCount: 5,
          authMode: "oauth2",
          statusNote: "GOG sign-in must be renewed for the web session.",
        } as LinkedAccountInfo,
        now,
      ).status,
    ).toBe("expired");
  });

  it("renders status pills, last complete sync vs last attempt, cached retention note, and provider limitations", () => {
    const oldComplete = "2026-11-20T10:00:00Z";
    const recentAttempt = "2026-12-11T10:00:00Z";

    render(
      <AccountsHarness
        initialAccounts={[
          {
            store: "steam",
            linked: true,
            accountLabel: "SteamArchivist",
            lastSyncedAt: new Date().toISOString(),
            ownedCount: 42,
            authMode: "webview_session",
            statusNote: null,
            syncStatus: "complete",
            lastSyncAttemptAt: new Date().toISOString(),
          },
          {
            store: "gog",
            linked: true,
            accountLabel: "GogArchivist",
            lastSyncedAt: oldComplete,
            ownedCount: 19,
            authMode: "webview_session",
            statusNote: "Session expired or missing (HTTP 401); sign in again. Cached library retained.",
            syncStatus: "expired",
            lastSyncAttemptAt: recentAttempt,
          },
        ]}
      />,
    );

    expect(screen.getByTestId("account-sync-status-steam")).toHaveAttribute(
      "data-sync-status",
      "complete",
    );
    expect(screen.getByTestId("account-sync-status-gog")).toHaveAttribute(
      "data-sync-status",
      "expired",
    );
    expect(screen.getByText("Connected (19 owned)")).toBeInTheDocument();
    expect(
      screen.getByText(/Cached library retained \(not replaced with incomplete data\)\./),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reconnect GOG" })).toBeInTheDocument();
    expect(screen.getAllByText(/Last attempt:/).length).toBe(1);
    expect(screen.getByText(/expires within 24 hours/)).toBeInTheDocument();
  });

  it("updates single-store failure and bulk sync mixed outcomes while preserving last complete sync", async () => {
    const attemptIso = new Date().toISOString();
    const previousSync = new Date(Date.now() - 60 * 60 * 1000).toISOString();

    mocks.invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "sync_single_account_cmd") {
        return {
          store: "epic",
          linked: true,
          accountLabel: "EpicPlayer",
          lastSyncedAt: previousSync,
          ownedCount: 30,
          authMode: "oauth2",
          statusNote: "Synchronization failed (Request timed out); cached library retained.",
          syncStatus: "failed",
          lastSyncAttemptAt: attemptIso,
        } satisfies LinkedAccountInfo;
      }
      if (cmd === "sync_all_accounts") {
        return [
          {
            store: "epic",
            linked: true,
            accountLabel: "EpicPlayer",
            lastSyncedAt: attemptIso,
            ownedCount: 31,
            authMode: "oauth2",
            statusNote: null,
            syncStatus: "complete",
            lastSyncAttemptAt: attemptIso,
          },
          {
            store: "amazon",
            linked: true,
            accountLabel: "AmazonPlayer",
            lastSyncedAt: previousSync,
            ownedCount: 14,
            authMode: "oauth2_device",
            statusNote: "Amazon API sync fallback (HTTP 503); using cached and local Amazon Games catalog.",
            syncStatus: "partial",
            lastSyncAttemptAt: attemptIso,
          },
        ] satisfies LinkedAccountInfo[];
      }
      return [];
    });

    render(
      <AccountsHarness
        initialAccounts={[
          {
            store: "epic",
            linked: true,
            accountLabel: "EpicPlayer",
            lastSyncedAt: previousSync,
            ownedCount: 30,
            authMode: "oauth2",
            statusNote: null,
            syncStatus: "complete",
            lastSyncAttemptAt: previousSync,
          },
          {
            store: "amazon",
            linked: true,
            accountLabel: "AmazonPlayer",
            lastSyncedAt: previousSync,
            ownedCount: 14,
            authMode: "oauth2_device",
            statusNote: null,
            syncStatus: "complete",
            lastSyncAttemptAt: previousSync,
          },
        ]}
      />,
    );

    const epicCard = screen.getByRole("heading", { name: "Epic Games", level: 3 }).closest("section")!;
    fireEvent.click(within(epicCard).getByRole("button", { name: "Sync Now" }));

    await waitFor(() => {
      expect(screen.getByTestId("account-sync-status-epic")).toHaveAttribute(
        "data-sync-status",
        "failed",
      );
    });
    expect(within(epicCard).getByText("Connected (30 owned)")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Epic Games sync failed; cached library was retained.",
    );

    fireEvent.click(screen.getByRole("button", { name: "Sync All Linked Accounts" }));
    await waitFor(() => {
      expect(screen.getByTestId("account-sync-status-epic")).toHaveAttribute(
        "data-sync-status",
        "complete",
      );
      expect(screen.getByTestId("account-sync-status-amazon")).toHaveAttribute(
        "data-sync-status",
        "partial",
      );
    });
    expect(screen.getByRole("status")).toHaveTextContent(
      "Bulk sync finished with warnings or failed stores; cached libraries were retained.",
    );
  });

  it("allows signing out while sync is in flight and never resurrects the signed-out account", async () => {
    let resolveSync!: (value: LinkedAccountInfo) => void;
    const pendingSync = new Promise<LinkedAccountInfo>((resolve) => {
      resolveSync = resolve;
    });

    const steamAccount: LinkedAccountInfo = {
      store: "steam",
      linked: true,
      accountLabel: "SteamUser",
      lastSyncedAt: "2026-12-10T12:00:00Z",
      ownedCount: 55,
      authMode: "webview_session",
      statusNote: null,
      syncStatus: "complete",
      lastSyncAttemptAt: "2026-12-10T12:00:00Z",
    };
    const gogAccount: LinkedAccountInfo = {
      store: "gog",
      linked: true,
      accountLabel: "GogUser",
      lastSyncedAt: "2026-12-10T12:00:00Z",
      ownedCount: 20,
      authMode: "webview_session",
      statusNote: null,
      syncStatus: "complete",
      lastSyncAttemptAt: "2026-12-10T12:00:00Z",
    };

    let serverAccounts = [steamAccount, gogAccount];
    mocks.invoke.mockImplementation(async (cmd: string, args?: { store?: string }) => {
      if (cmd === "sync_single_account_cmd") {
        return pendingSync;
      }
      if (cmd === "unlink_account") {
        serverAccounts = serverAccounts.filter((a) => a.store !== args?.store);
        return undefined;
      }
      if (cmd === "get_linked_accounts") {
        return serverAccounts;
      }
      return [];
    });

    render(<AccountsHarness initialAccounts={[steamAccount, gogAccount]} />);

    const steamCard = screen.getByRole("heading", { name: "Steam", level: 3 }).closest("section")!;
    fireEvent.click(within(steamCard).getByRole("button", { name: "Sync Now" }));

    const signOutBtn = within(steamCard).getByRole("button", { name: "Sign Out" });
    expect(signOutBtn).not.toBeDisabled();
    fireEvent.click(signOutBtn);

    await waitFor(() => {
      expect(within(steamCard).getByText("Not Connected")).toBeInTheDocument();
    });
    expect(screen.getByRole("status")).toHaveTextContent(
      "Signed out of Steam and cancelled any in-flight sync.",
    );

    // Simulate a late-resolving sync response after sign-out: Steam must stay signed out, GOG intact.
    await act(async () => {
      resolveSync({ ...steamAccount, ownedCount: 99 });
      await pendingSync;
    });

    expect(within(steamCard).getByText("Not Connected")).toBeInTheDocument();
    const gogCard = screen.getByRole("heading", { name: "GOG", level: 3 }).closest("section")!;
    expect(within(gogCard).getByText("Connected (20 owned)")).toBeInTheDocument();
  });
});
