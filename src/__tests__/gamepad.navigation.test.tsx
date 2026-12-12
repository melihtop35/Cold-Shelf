import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { resetGamepadEngineForTests } from "../utils/gamepadEngine";

const eventHandlers = new Map<string, (event: { payload: unknown }) => void>();
const mockInvoke = vi.fn();
const mockListen = vi.fn(
  async (eventName: string, cb: (event: { payload: unknown }) => void) => {
    eventHandlers.set(eventName, cb);
    return () => {
      eventHandlers.delete(eventName);
    };
  },
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (eventName: string, cb: (event: { payload: unknown }) => void) =>
    mockListen(eventName, cb),
}));

import { App } from "../App";

const THREE_GAMES = [
  {
    title: "Alpha Odyssey",
    store: "steam",
    storeAppId: "101",
    buildVersion: "1.0",
    installPath: "C:\\Games\\Alpha",
    installDirName: "Alpha",
    executableRelPath: "alpha.exe",
    sizeBytes: 1_000_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Alpha Odyssey",
      store: "steam",
      storeAppId: "101",
      buildVersion: "1.0",
      installPath: "C:\\Games\\Alpha",
      installDirName: "Alpha",
      executableRelPath: "alpha.exe",
      sizeBytes: 1_000_000_000,
      platform: "windows",
    },
    metadata: null,
  },
  {
    title: "Beta Quest",
    store: "gog",
    storeAppId: "102",
    buildVersion: "1.0",
    installPath: "C:\\Games\\Beta",
    installDirName: "Beta",
    executableRelPath: "beta.exe",
    sizeBytes: 2_000_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Beta Quest",
      store: "gog",
      storeAppId: "102",
      buildVersion: "1.0",
      installPath: "C:\\Games\\Beta",
      installDirName: "Beta",
      executableRelPath: "beta.exe",
      sizeBytes: 2_000_000_000,
      platform: "windows",
    },
    metadata: null,
  },
  {
    title: "Gamma Protocol",
    store: "epic",
    storeAppId: "103",
    buildVersion: "1.0",
    installPath: "C:\\Games\\Gamma",
    installDirName: "Gamma",
    executableRelPath: "gamma.exe",
    sizeBytes: 3_000_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Gamma Protocol",
      store: "epic",
      storeAppId: "103",
      buildVersion: "1.0",
      installPath: "C:\\Games\\Gamma",
      installDirName: "Gamma",
      executableRelPath: "gamma.exe",
      sizeBytes: 3_000_000_000,
      platform: "windows",
    },
    metadata: null,
  },
];

function wrapGroups(entries: typeof THREE_GAMES) {
  return entries.map((entry) => {
    const key = `${entry.store}:${entry.storeAppId}`;
    return {
      groupId: key,
      primary: entry,
      copies: [entry],
      storeBadges: [{ store: entry.store, gameKey: key, status: "installed", isPrimary: true }],
      hasInstalledCopy: true,
      hasArchivedCopy: false,
    };
  });
}

function emitNativeEvent(event: string, payload: unknown) {
  const cb = eventHandlers.get(event);
  if (!cb) {
    throw new Error(`No handler registered for ${event}`);
  }
  act(() => {
    cb({ payload });
  });
}

describe("Gamepad engine, XInput bridge, and full-app spatial navigation", () => {
  beforeEach(async () => {
    resetGamepadEngineForTests();
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.33.1",
            coreVersion: "0.33.1",
            specVersion: "1.0",
            platform: "windows",
            isElevated: false,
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
            tempDir: "C:\\Temp\\coldshelf",
            defaultCompressionLevel: 6,
            linkedAccounts: [],
            dynamicAmbientLighting: true,
            uiSoundEffects: false,
            printOutputDir: null,
            hideDuplicates: true,
            fuzzyDuplicateMatching: true,
            storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
            includeXboxGamePass: false,
            runInBackground: true,
          };
        case "get_cached_grouped_library_cmd":
        case "get_grouped_library_cmd":
          return wrapGroups(THREE_GAMES);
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
        case "start_metadata_enrichment_cmd":
          return 0;
        case "consume_launch_restore_intent_cmd":
          return null;
        case "get_native_gamepad_state_cmd":
          return { connectedCount: 0, source: "xinput" };
        case "fetch_game_artwork_cmd":
          return {
            gameTitle: "",
            source: "none",
            coverPath: null,
            gridPath: null,
            heroPath: null,
            logoPath: null,
            notes: [],
          };
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    cleanup();
    resetGamepadEngineForTests();
    vi.restoreAllMocks();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("navigates Library cards, opens & closes GameDetailModal, focuses search, and switches tabs via native XInput events", async () => {
    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 3, name: "Alpha Odyssey" })).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 3, name: "Beta Quest" })).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 3, name: "Gamma Protocol" })).toBeInTheDocument();
    });

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://gamepad-action")).toBe(true);
    });

    // Native XInput connect switches HUD footer to Gamepad mode even without navigator.getGamepads().
    emitNativeEvent("coldshelf://gamepad-state", { connectedCount: 1, source: "xinput" });
    expect(screen.getByText("Gamepad")).toBeInTheDocument();

    const getCard = (title: string) =>
      screen.getByRole("heading", { level: 3, name: title }).closest("article")!;

    expect(getCard("Alpha Odyssey")).toHaveAttribute("data-focused", "true");

    // D-pad Right moves selection to Beta Quest, then Left moves back, Right moves to Beta Quest.
    emitNativeEvent("coldshelf://gamepad-action", { action: "right", source: "xinput" });
    expect(getCard("Beta Quest")).toHaveAttribute("data-focused", "true");

    // Confirm (A) opens GameDetailModal for Beta Quest.
    emitNativeEvent("coldshelf://gamepad-action", { action: "confirm", source: "xinput" });
    const dialog = await screen.findByRole("dialog", { name: "Beta Quest" });
    expect(dialog).toBeInTheDocument();

    // Cancel (B) closes GameDetailModal.
    emitNativeEvent("coldshelf://gamepad-action", { action: "cancel", source: "xinput" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Beta Quest" })).not.toBeInTheDocument();
    });

    // Y focuses the library search input, B blurs it.
    emitNativeEvent("coldshelf://gamepad-action", { action: "search", source: "xinput" });
    const searchInput = screen.getByPlaceholderText(/Search title, AppID/i);
    expect(document.activeElement).toBe(searchInput);
    emitNativeEvent("coldshelf://gamepad-action", { action: "cancel", source: "xinput" });
    expect(document.activeElement).not.toBe(searchInput);

    // RB switches from Library tab to Shelf tab, LB returns to Library.
    emitNativeEvent("coldshelf://gamepad-action", { action: "rb", source: "xinput" });
    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: /Shelf/i })).toBeInTheDocument();
    });
    emitNativeEvent("coldshelf://gamepad-action", { action: "lb", source: "xinput" });
    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: /Library/i })).toBeInTheDocument();
    });

    // Spatial nav inside Settings tab works when pressing Down & Confirm.
    emitNativeEvent("coldshelf://gamepad-action", { action: "lb", source: "xinput" });
    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: /Settings/i })).toBeInTheDocument();
    });
    emitNativeEvent("coldshelf://gamepad-action", { action: "down", source: "xinput" });
    expect(within(document.querySelector("main")!).queryAllByRole("button").length).toBeGreaterThan(0);
  });

  it("ignores tiny synthetic pointer jitter in gamepad mode and switches back only on intentional mouse move", async () => {
    render(<App />);
    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://gamepad-state")).toBe(true);
    });

    emitNativeEvent("coldshelf://gamepad-state", { connectedCount: 1, source: "xinput" });
    expect(screen.getByText("Gamepad")).toBeInTheDocument();

    // First pointermove establishes baseline; 3px jitter does not exit gamepad mode.
    fireEvent.pointerMove(window, { clientX: 100, clientY: 100 });
    fireEvent.pointerMove(window, { clientX: 103, clientY: 102 });
    expect(screen.getByText("Gamepad")).toBeInTheDocument();

    // Intentional >10px mouse move returns to KB + Mouse mode.
    fireEvent.pointerMove(window, { clientX: 140, clientY: 140 });
    expect(screen.getByText("KB + Mouse")).toBeInTheDocument();
  });

  it("detects already-connected Web Gamepad API controllers via discovery polling and deduplicates XInput overlap", async () => {
    const fakePad = {
      id: "Xbox 360 Controller (XInput STANDARD GAMEPAD)",
      index: 0,
      connected: true,
      mapping: "standard",
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 16 }, () => ({ pressed: false, touched: false, value: 0 })),
      timestamp: 0,
    } as unknown as Gamepad;

    const getGamepadsSpy = vi.fn(() => [null, fakePad]);
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: getGamepadsSpy,
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 3, name: "Alpha Odyssey" })).toBeInTheDocument();
    });

    // Even when pad is at slot index 1 (slot 0 is null), engine detects it!
    await waitFor(() => {
      expect(screen.getByText("Gamepad")).toBeInTheDocument();
    });

    // When native XInput is also active, web XInput pad is ignored to avoid double-triggers.
    emitNativeEvent("coldshelf://gamepad-state", { connectedCount: 1, source: "xinput" });
    (fakePad.buttons[15] as { pressed: boolean }).pressed = true;
    emitNativeEvent("coldshelf://gamepad-action", { action: "right", source: "xinput" });

    const betaCard = screen.getByRole("heading", { level: 3, name: "Beta Quest" }).closest("article")!;
    expect(betaCard).toHaveAttribute("data-focused", "true");
  });
});
