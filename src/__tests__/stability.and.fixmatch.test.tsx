import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState, type ComponentProps } from "react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();
const mockListen = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (eventName: string, cb: (event: { payload: unknown }) => void) =>
    mockListen(eventName, cb),
}));

import App from "../App";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { LibraryView as ControlledLibraryView } from "../components/LibraryView";
import { DEFAULT_LIBRARY_FILTERS } from "../components/library/types";
import type { GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";
import { LIBRARY_HERO_ROTATION_STORAGE_KEY } from "../utils/libraryHero";

function LibraryView(props: Omit<ComponentProps<typeof ControlledLibraryView>, "filters" | "setFilters">) {
  const [filters, setFilters] = useState(DEFAULT_LIBRARY_FILTERS);
  return <ControlledLibraryView {...props} filters={filters} setFilters={setFilters} />;
}

function ThrowingChild({ shouldThrow }: { shouldThrow: boolean }) {
  if (shouldThrow) {
    throw new Error("Simulated component crash");
  }
  return <div>Healthy View Content</div>;
}

const SAMPLE_GAME: UnifiedGameEntry = {
  title: "Nebula Runner",
  store: "epic",
  storeAppId: "nebula-app",
  buildVersion: "1.0",
  installPath: "C:\\Games\\NebulaRunner",
  installDirName: "NebulaRunner",
  executableRelPath: "Nebula.exe",
  sizeBytes: 500_000_000,
  platform: "windows",
  status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
  shelfArchives: [],
  installedGame: {
    title: "Nebula Runner",
    store: "epic",
    storeAppId: "nebula-app",
    buildVersion: "1.0",
    installPath: "C:\\Games\\NebulaRunner",
    installDirName: "NebulaRunner",
    executableRelPath: "Nebula.exe",
    sizeBytes: 500_000_000,
    platform: "windows",
  },
  metadata: null,
  archivalBlockedReason: null,
};

const SAMPLE_GROUP: GroupedGameEntry = {
  groupId: "epic:nebula-app",
  primary: SAMPLE_GAME,
  copies: [SAMPLE_GAME],
  storeBadges: [
    {
      store: "epic",
      gameKey: "epic:nebula-app",
      status: "installed",
      isPrimary: true,
    },
  ],
  hasInstalledCopy: true,
  hasArchivedCopy: false,
};

describe("Phase 2.10 Stability, StrictMode Cleanup & Fix Match Flows", () => {
  beforeEach(async () => {
    mockInvoke.mockReset();
    mockListen.mockReset();
    mockListen.mockResolvedValue(() => {});
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("ErrorBoundary catches child crash, toggles technical details, logs error, and recovers on Reload View", async () => {
    const consoleErr = vi.spyOn(console, "error").mockImplementation(() => {});
    mockInvoke.mockResolvedValue(undefined);

    let throwFlag = true;
    function Wrapper() {
      return (
        <ErrorBoundary viewName="Library">
          <ThrowingChild shouldThrow={throwFlag} />
        </ErrorBoundary>
      );
    }

    const { rerender } = render(<Wrapper />);
    expect(screen.getByRole("alert")).toHaveTextContent(/Library encountered an unexpected error/i);
    expect(mockInvoke).toHaveBeenCalledWith(
      "log_frontend_error_cmd",
      expect.objectContaining({
        source: "ErrorBoundary:Library",
        message: "Simulated component crash",
      }),
    );

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: /Technical Error Details/i }));
    expect(screen.getByText(/Simulated component crash/i)).toBeInTheDocument();

    throwFlag = false;
    rerender(<Wrapper />);
    await user.click(screen.getByRole("button", { name: /Reload View/i }));
    expect(screen.getByText("Healthy View Content")).toBeInTheDocument();

    consoleErr.mockRestore();
  });

  it("immediately unlistens delayed subscribeEvent promises if component unmounts first (StrictMode safe)", async () => {
    const unlistenFns: Array<ReturnType<typeof vi.fn>> = [];
    const resolvers: Array<(fn: () => void) => void> = [];

    mockListen.mockImplementation(
      () =>
        new Promise<() => void>((resolve) => {
          resolvers.push(resolve);
        }),
    );

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
            platform: "windows",
          };
        case "get_settings":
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: true,
          };
        case "get_unified_library":
        case "get_grouped_library_cmd":
        case "list_dedup_exclusions_cmd":
          return [];
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 0,
            totalOriginalBytes: 0,
            totalCompressedBytes: 0,
            totalSavedBytes: 0,
            verifiedOrParityCount: 0,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [];
        default:
          return 0;
      }
    });

    const { unmount } = render(<App />);
    await waitFor(() => expect(mockListen).toHaveBeenCalledTimes(17));
    unmount();

    await act(async () => {
      for (const resolve of resolvers) {
        const un = vi.fn();
        unlistenFns.push(un);
        resolve(un);
      }
      await Promise.resolve();
    });

    expect(unlistenFns).toHaveLength(17);
    for (const un of unlistenFns) {
      expect(un).toHaveBeenCalledTimes(1);
    }
  });

  it("Fix Metadata Match modal searches providers, previews candidate, and locks user match", async () => {
    const onMetadataMatched = vi.fn();
    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "search_metadata_candidates_cmd") {
        return [
          {
            provider: "steam",
            providerId: "98765",
            title: "Nebula Runner Deluxe",
            releaseYear: "2025",
            developer: "Orbit Labs",
            publisher: "Orbit Publishing",
            description: "High-speed space courier game.",
            genres: ["Action"],
            coverUrl: null,
            heroUrl: null,
            logoUrl: null,
            confidence: 0.94,
          },
        ];
      }
      if (cmd === "apply_metadata_match_cmd") {
        return {
          gameKey: args.gameKey,
          title: "Nebula Runner Deluxe",
          description: "High-speed space courier game.",
          developer: "Orbit Labs",
          publisher: "Orbit Publishing",
          franchise: null,
          releaseYear: "2025",
          genres: ["Action"],
          coverPath: null,
          heroPath: null,
          logoPath: null,
          iconPath: null,
          source: "user_locked:steam",
          matchConfidence: 0.94,
          userLocked: true,
          schemaVersion: 2,
          updatedAt: "2026-11-26T20:00:00Z",
        };
      }
      return null;
    });

    render(
      <LibraryView
        groupedGames={[SAMPLE_GROUP]}
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
        loading={false}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        metadataSyncing={false}
        linkedAccountsCount={0}
        onOpenAccountsSettings={vi.fn()}
        onRefresh={vi.fn()}
        onSyncMetadata={vi.fn()}
        onArchiveGame={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onMetadataMatched={onMetadataMatched}
      />,
    );

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: /Fix Match/i }));

    const dialog = await screen.findByRole("dialog", { name: /Fix Metadata Match/i });
    expect(dialog).toBeInTheDocument();

    const input = screen.getByPlaceholderText(/Search Steam, Epic, GOG/i);
    fireEvent.change(input, { target: { value: "Nebula Runner Deluxe" } });
    await user.click(screen.getByRole("button", { name: /^Search$/i }));

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("search_metadata_candidates_cmd", {
        query: "Nebula Runner Deluxe",
        store: "epic",
      }),
    );

    const applyBtn = await screen.findByRole("button", { name: /Apply & Lock Match/i });
    await user.click(applyBtn);

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith(
        "apply_metadata_match_cmd",
        expect.objectContaining({
          gameKey: "epic:nebula-app",
        }),
      ),
    );
    expect(onMetadataMatched).toHaveBeenCalledWith(
      expect.objectContaining({
        gameKey: "epic:nebula-app",
        userLocked: true,
        source: "user_locked:steam",
      }),
    );
  });

  it("clicking a game card opens GameDetailModal with telemetry & actions and closes on Escape", async () => {
    render(
      <LibraryView
        groupedGames={[SAMPLE_GROUP]}
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
        loading={false}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        metadataSyncing={false}
        linkedAccountsCount={0}
        onOpenAccountsSettings={vi.fn()}
        onRefresh={vi.fn()}
        onSyncMetadata={vi.fn()}
        onArchiveGame={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
      />,
    );

    const user = userEvent.setup();
    await user.click(screen.getAllByRole("button", { name: /Nebula Runner/i })[0]);

    const modal = await screen.findByRole("dialog", { name: "Nebula Runner" });
    expect(modal).toBeInTheDocument();
    expect(within(modal).getByText("nebula-app")).toBeInTheDocument();
    expect(within(modal).getByText("C:\\Games\\NebulaRunner")).toBeInTheDocument();
    expect(within(modal).getByRole("button", { name: /Open Install Folder/i })).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Nebula Runner" })).not.toBeInTheDocument();
    });
  });

  it("keeps the library spotlight off the game currently hovered or focused", () => {
    const thirdGame: UnifiedGameEntry = {
      ...SAMPLE_GAME,
      title: "Zenith",
      store: "gog",
      storeAppId: "zenith",
      installPath: "C:\\Games\\Zenith",
      installDirName: "Zenith",
      installedGame: {
        ...SAMPLE_GAME.installedGame!,
        title: "Zenith",
        store: "gog",
        storeAppId: "zenith",
        installPath: "C:\\Games\\Zenith",
        installDirName: "Zenith",
      },
    };
    const secondGame: UnifiedGameEntry = {
      ...SAMPLE_GAME,
      title: "Orbit Drift",
      store: "steam",
      storeAppId: "orbit-drift",
      installPath: "C:\\Games\\OrbitDrift",
      installDirName: "OrbitDrift",
      installedGame: {
        ...SAMPLE_GAME.installedGame!,
        title: "Orbit Drift",
        store: "steam",
        storeAppId: "orbit-drift",
        installPath: "C:\\Games\\OrbitDrift",
        installDirName: "OrbitDrift",
      },
    };
    const secondGroup: GroupedGameEntry = {
      ...SAMPLE_GROUP,
      groupId: "steam:orbit-drift",
      primary: secondGame,
      copies: [secondGame],
      storeBadges: [
        {
          store: "steam",
          gameKey: "steam:orbit-drift",
          status: "installed",
          isPrimary: true,
        },
      ],
    };
    const thirdGroup: GroupedGameEntry = {
      ...secondGroup,
      groupId: "gog:zenith",
      primary: thirdGame,
      copies: [thirdGame],
      storeBadges: [
        {
          store: "gog",
          gameKey: "gog:zenith",
          status: "installed",
          isPrimary: true,
        },
      ],
    };

    window.localStorage.setItem(LIBRARY_HERO_ROTATION_STORAGE_KEY, "sequential");
    vi.useFakeTimers();
    render(
      <LibraryView
        groupedGames={[SAMPLE_GROUP, secondGroup, thirdGroup]}
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
        loading={false}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        metadataSyncing={false}
        linkedAccountsCount={0}
        onOpenAccountsSettings={vi.fn()}
        onRefresh={vi.fn()}
        onSyncMetadata={vi.fn()}
        onArchiveGame={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
      />,
    );

    expect(screen.getByRole("region", { name: "Nebula Runner" })).toBeInTheDocument();
    act(() => {
      vi.advanceTimersByTime(10_000);
    });
    expect(screen.getByRole("region", { name: "Orbit Drift" })).toBeInTheDocument();

    const secondCard = screen.getAllByRole("button", { name: /Orbit Drift/i })[0];
    const card = secondCard.closest("article");
    expect(card).not.toBeNull();
    fireEvent.mouseEnter(card!);
    expect(screen.getByRole("region", { name: "Nebula Runner" })).toBeInTheDocument();

    fireEvent.focus(secondCard);
    expect(
      screen.queryByRole("region", { name: "Orbit Drift" }),
    ).not.toBeInTheDocument();
    cleanup();
    vi.useRealTimers();
    window.localStorage.removeItem(LIBRARY_HERO_ROTATION_STORAGE_KEY);
  });

  it("renders amber warning banner on cancelled auth and live sync progress in TopConsoleBar and AccountsSettings", async () => {
    const handlers = new Map<string, (event: { payload: unknown }) => void>();
    mockListen.mockImplementation(
      async (eventName: string, cb: (event: { payload: unknown }) => void) => {
        handlers.set(eventName, cb);
        return () => {
          handlers.delete(eventName);
        };
      },
    );
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
            platform: "windows",
          };
        case "get_settings":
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: true,
          };
        case "get_unified_library":
        case "get_grouped_library_cmd":
        case "list_dedup_exclusions_cmd":
          return [];
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 0,
            totalOriginalBytes: 0,
            totalCompressedBytes: 0,
            totalSavedBytes: 0,
            verifiedOrParityCount: 0,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [];
        case "get_oauth_urls":
          return { gogAuthUrl: "https://auth.gog.com/", epicAuthUrl: "https://epic.com/" };
        case "has_steamgriddb_key_cmd":
          return false;
        case "default_print_output_dir_cmd":
          return "C:\\Docs\\ColdShelf\\PrintStudio";
        default:
          return 0;
      }
    });

    const user = userEvent.setup();
    render(<App />);

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Settings & Accounts/i }));
    await user.click(await screen.findByRole("button", { name: /Store Accounts/i }));

    await waitFor(() => {
      expect(handlers.has("coldshelf://account-auth-result")).toBe(true);
      expect(handlers.has("coldshelf://account-sync-progress")).toBe(true);
    });

    // Emit live sync progress for Epic Games
    act(() => {
      handlers.get("coldshelf://account-sync-progress")?.({
        payload: {
          store: "epic",
          stage: "fetching_pages",
          fetchedCount: 184,
          totalEstimated: null,
          currentPage: 3,
          message: "Page 3",
        },
      });
    });

    expect(
      await screen.findByText(/Syncing Epic Games\.\.\. 184 games \(Page 3\)/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/Syncing\.\.\. 184 games/i)).toBeInTheDocument();

    // Emit cancelled auth result and verify amber warning styling (not green success)
    act(() => {
      handlers.get("coldshelf://account-auth-result")?.({
        payload: {
          store: "steam",
          status: "cancelled",
          account: null,
          message: null,
        },
      });
    });

    const warningBanner = await screen.findByText(/Sign-in window closed before authentication finished/i);
    const statusBox = warningBanner.closest("[data-tone]");
    expect(statusBox).toHaveAttribute("data-tone", "warning");
    expect(statusBox?.className).toContain("amber");

    act(() => {
      handlers.get("coldshelf://account-auth-result")?.({
        payload: {
          store: "ubisoft",
          status: "error",
          account: null,
          message: "Credential save failed",
        },
      });
    });
    const ubisoftCard = screen.getByRole("button", { name: /Sign in with Ubisoft Connect/i }).closest("section");
    if (!ubisoftCard) throw new Error("Ubisoft card not found");
    expect(within(ubisoftCard).getByRole("alert")).toHaveTextContent("Credential save failed");
  });

  it("renders single & multi-store top-right badges, switches copies and splits duplicates in GameDetailModal, and auto-focuses filtered stores", async () => {
    const steamCopy: UnifiedGameEntry = {
      title: "Horizon Odyssey",
      store: "steam",
      storeAppId: "9001",
      buildVersion: "1.4",
      installPath: "C:\\Steam\\HorizonOdyssey",
      installDirName: "HorizonOdyssey",
      executableRelPath: "Horizon.exe",
      sizeBytes: 8_000_000_000,
      platform: "windows",
      status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
      shelfArchives: [],
      installedGame: {
        title: "Horizon Odyssey",
        store: "steam",
        storeAppId: "9001",
        buildVersion: "1.4",
        installPath: "C:\\Steam\\HorizonOdyssey",
        installDirName: "HorizonOdyssey",
        executableRelPath: "Horizon.exe",
        sizeBytes: 8_000_000_000,
        platform: "windows",
      },
      metadata: null,
      archivalBlockedReason: null,
    };

    const gogCopy: UnifiedGameEntry = {
      title: "Horizon Odyssey: Definitive Edition",
      store: "gog",
      storeAppId: "1455200",
      buildVersion: "cloud",
      installPath: null,
      installDirName: null,
      executableRelPath: null,
      sizeBytes: 0,
      platform: "windows",
      status: { installed: false, archivedOnShelf: false, ownedCloudOnly: true },
      shelfArchives: [],
      installedGame: null,
      metadata: null,
      archivalBlockedReason: null,
    };

    const epicCopy: UnifiedGameEntry = {
      title: "Horizon Odyssey",
      store: "epic",
      storeAppId: "epic-horizon",
      buildVersion: "cloud",
      installPath: null,
      installDirName: null,
      executableRelPath: null,
      sizeBytes: 0,
      platform: "windows",
      status: { installed: false, archivedOnShelf: false, ownedCloudOnly: true },
      shelfArchives: [],
      installedGame: null,
      metadata: null,
      archivalBlockedReason: null,
    };

    const multiGroup: GroupedGameEntry = {
      groupId: "steam:9001",
      primary: steamCopy,
      copies: [steamCopy, gogCopy, epicCopy],
      storeBadges: [
        { store: "steam", gameKey: "steam:9001", status: "installed", isPrimary: true },
        { store: "gog", gameKey: "gog:1455200", status: "owned_cloud_only", isPrimary: false },
        { store: "epic", gameKey: "epic:epic-horizon", status: "owned_cloud_only", isPrimary: false },
      ],
      hasInstalledCopy: true,
      hasArchivedCopy: false,
    };

    const onSplitDuplicateCopy = vi.fn();

    render(
      <LibraryView
        groupedGames={[SAMPLE_GROUP, multiGroup]}
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
        loading={false}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        metadataSyncing={false}
        linkedAccountsCount={3}
        onOpenAccountsSettings={vi.fn()}
        onRefresh={vi.fn()}
        onSyncMetadata={vi.fn()}
        onArchiveGame={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
        onSplitDuplicateCopy={onSplitDuplicateCopy}
      />,
    );

    const badgeBars = screen.getAllByTestId("card-store-badges");
    expect(badgeBars).toHaveLength(2);
    expect(badgeBars[0].querySelectorAll("[data-badge-store]")).toHaveLength(3);
    expect(badgeBars[0]).toHaveAttribute(
      "title",
      "Steam (Installed) • GOG (Cloud) • Epic Games (Cloud)",
    );
    expect(badgeBars[1].querySelectorAll("[data-badge-store]")).toHaveLength(1);

    const user = userEvent.setup();
    // Filter by GOG -> Horizon Odyssey remains visible with GOG focused
    await user.click(screen.getByRole("button", { name: /^GOG$/i }));
    const visibleBadgesAfterFilter = screen.getAllByTestId("card-store-badges");
    expect(visibleBadgesAfterFilter).toHaveLength(1);

    // Click the filtered card: GameDetailModal opens with Available Copies switcher & GOG active
    await user.click(screen.getByRole("button", { name: /Horizon Odyssey: Definitive Edition/i }));
    const modal = await screen.findByRole("dialog", { name: /Horizon Odyssey: Definitive Edition/i });
    expect(within(modal).getByText("1455200")).toBeInTheDocument();

    const gogTab = within(modal).getByRole("tab", { name: /GOG/i });
    const steamTab = within(modal).getByRole("tab", { name: /Steam/i });
    expect(gogTab).toHaveAttribute("aria-selected", "true");

    // Switch to Steam copy tab -> updates install path & archive action
    await user.click(steamTab);
    expect(within(modal).getByText("9001")).toBeInTheDocument();
    expect(within(modal).getByText("C:\\Steam\\HorizonOdyssey")).toBeInTheDocument();
    expect(within(modal).getByRole("button", { name: /Archive to Cold Storage/i })).toBeInTheDocument();

    // Split Duplicate invokes callback with active copy key
    await user.click(within(modal).getByRole("button", { name: /Split Duplicate \(Show Separately\)/i }));
    expect(onSplitDuplicateCopy).toHaveBeenCalledWith("steam:9001");
  });

  it("toggling Hide Duplicate Games Across Stores persists setting and expands/collapses library entries", async () => {
    const steamCopy: UnifiedGameEntry = {
      ...SAMPLE_GAME,
      title: "Nebula Runner",
      store: "steam",
      storeAppId: "1001",
    };
    const groupedOn: GroupedGameEntry[] = [
      {
        groupId: "steam:1001",
        primary: steamCopy,
        copies: [steamCopy, SAMPLE_GAME],
        storeBadges: [
          { store: "steam", gameKey: "steam:1001", status: "installed", isPrimary: true },
          { store: "epic", gameKey: "epic:nebula-app", status: "installed", isPrimary: false },
        ],
        hasInstalledCopy: true,
        hasArchivedCopy: false,
      },
    ];
    const groupedOff: GroupedGameEntry[] = [
      {
        groupId: "steam:1001",
        primary: steamCopy,
        copies: [steamCopy],
        storeBadges: [{ store: "steam", gameKey: "steam:1001", status: "installed", isPrimary: true }],
        hasInstalledCopy: true,
        hasArchivedCopy: false,
      },
      SAMPLE_GROUP,
    ];

    let hideDupFlag = true;

    mockListen.mockImplementation(async () => () => {});
    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
            platform: "windows",
          };
        case "get_settings":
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: hideDupFlag,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
          };
        case "save_settings": {
          const next = args.settings as { hideDuplicates: boolean };
          hideDupFlag = next.hideDuplicates;
          return next;
        }
        case "get_grouped_library_cmd":
          return hideDupFlag ? groupedOn : groupedOff;
        case "list_dedup_exclusions_cmd":
          return [];
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 0,
            totalOriginalBytes: 0,
            totalCompressedBytes: 0,
            totalSavedBytes: 0,
            verifiedOrParityCount: 0,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [];
        case "get_oauth_urls":
          return { gogAuthUrl: "https://auth.gog.com/", epicAuthUrl: "https://epic.com/" };
        case "has_steamgriddb_key_cmd":
          return false;
        case "default_print_output_dir_cmd":
          return "C:\\Docs\\ColdShelf\\PrintStudio";
        default:
          return 0;
      }
    });

    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findAllByTestId("card-store-badges")).toHaveLength(1);

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Settings & Accounts/i }));

    const settingsNav = await screen.findByRole("navigation", { name: /Settings categories/i });
    await user.click(within(settingsNav).getByRole("button", { name: /Library & Metadata/i }));

    const hideSwitch = await screen.findByRole("switch", {
      name: /Hide Duplicate Games Across Stores/i,
    });
    expect(hideSwitch).toBeChecked();
    await user.click(hideSwitch);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_settings",
        expect.objectContaining({
          settings: expect.objectContaining({ hideDuplicates: false }),
        }),
      );
    });

    await user.click(within(nav).getByRole("button", { name: /Unified Library/i }));
    await waitFor(() => {
      expect(screen.getAllByTestId("card-store-badges")).toHaveLength(2);
    });
  });

  it("unifies keyboard and mouse in desktop mode and moves card focus on the very first keypress right after hover", async () => {
    const secondGame: UnifiedGameEntry = {
      ...SAMPLE_GAME,
      title: "Orbit Vanguard",
      store: "steam",
      storeAppId: "2020",
      installPath: "C:\\Steam\\OrbitVanguard",
      installDirName: "OrbitVanguard",
      installedGame: {
        ...SAMPLE_GAME.installedGame!,
        title: "Orbit Vanguard",
        store: "steam",
        storeAppId: "2020",
        installPath: "C:\\Steam\\OrbitVanguard",
        installDirName: "OrbitVanguard",
      },
    };
    const secondGroup: GroupedGameEntry = {
      groupId: "steam:2020",
      primary: secondGame,
      copies: [secondGame],
      storeBadges: [
        { store: "steam", gameKey: "steam:2020", status: "installed", isPrimary: true },
      ],
      hasInstalledCopy: true,
      hasArchivedCopy: false,
    };

    mockListen.mockImplementation(async () => () => {});
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
            platform: "windows",
          };
        case "get_settings":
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: true,
          };
        case "get_grouped_library_cmd":
          return [SAMPLE_GROUP, secondGroup];
        case "list_dedup_exclusions_cmd":
          return [];
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 0,
            totalOriginalBytes: 0,
            totalCompressedBytes: 0,
            totalSavedBytes: 0,
            verifiedOrParityCount: 0,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [];
        default:
          return 0;
      }
    });

    render(<App />);
    const secondTitle = await screen.findByRole("heading", {
      level: 3,
      name: "Orbit Vanguard",
    });
    const firstCard = screen
      .getByRole("heading", { level: 3, name: "Nebula Runner" })
      .closest("article")!;
    const secondCard = secondTitle.closest("article")!;

    // Unified HUD indicator stays "KB + Mouse" across pointermove and keydown events
    const hud = screen.getByRole("contentinfo", { name: /Console Controls HUD/i });
    expect(hud).toHaveTextContent(/KB \+ Mouse/i);
    fireEvent.pointerMove(window, { clientX: 25, clientY: 25 });
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(hud).toHaveTextContent(/KB \+ Mouse/i);

    // Immediately hover first card then press ArrowRight once -> focuses second card right away
    fireEvent.mouseEnter(firstCard);
    expect(firstCard).toHaveAttribute("data-focused", "true");
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(secondCard).toHaveAttribute("data-focused", "true");
    expect(firstCard).not.toHaveAttribute("data-focused", "true");
  });
});
