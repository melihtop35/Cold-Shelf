import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
import { LibraryView } from "../components/LibraryView";
import type { UnifiedGameEntry } from "../types/ipc";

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

describe("Phase 2.10 Stability, StrictMode Cleanup & Fix Match Flows", () => {
  beforeEach(async () => {
    mockInvoke.mockReset();
    mockListen.mockReset();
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
          };
        case "get_unified_library":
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
    await waitFor(() => expect(mockListen).toHaveBeenCalledTimes(4));
    unmount();

    await act(async () => {
      for (const resolve of resolvers) {
        const un = vi.fn();
        unlistenFns.push(un);
        resolve(un);
      }
      await Promise.resolve();
    });

    expect(unlistenFns).toHaveLength(4);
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
        games={[SAMPLE_GAME]}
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
        games={[SAMPLE_GAME]}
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
            tempDir: "C:\\Temp",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: false,
            uiSoundEffects: false,
            printOutputDir: null,
          };
        case "get_unified_library":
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
  });
});
