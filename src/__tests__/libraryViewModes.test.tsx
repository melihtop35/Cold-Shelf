import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { gamepadEngine, resetGamepadEngineForTests } from "../utils/gamepadEngine";

const mockInvoke = vi.fn();
const mockListen = vi.fn(async () => () => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mockListen(),
}));

import { App } from "../App";

const SAMPLE_GAMES = [
  {
    title: "Obsidian Quest",
    store: "steam",
    storeAppId: "201",
    buildVersion: "1.2.0",
    installPath: "C:\\Games\\Obsidian",
    installDirName: "Obsidian",
    executableRelPath: "obsidian.exe",
    sizeBytes: 2_500_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Obsidian Quest",
      store: "steam",
      storeAppId: "201",
      buildVersion: "1.2.0",
      installPath: "C:\\Games\\Obsidian",
      installDirName: "Obsidian",
      executableRelPath: "obsidian.exe",
      sizeBytes: 2_500_000_000,
      platform: "windows",
    },
    metadata: {
      gameKey: "steam:201",
      title: "Obsidian Quest",
      description: "A tactile action RPG.",
      developer: "Vault Works",
      publisher: "Meganss",
      releaseYear: "2025",
      genres: ["RPG", "Action"],
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "steam",
      userLocked: false,
      schemaVersion: 2,
      updatedAt: "2026-01-01T00:00:00Z",
    },
  },
  {
    title: "Vault Runner",
    store: "gog",
    storeAppId: "202",
    buildVersion: "1.0",
    installPath: null,
    installDirName: null,
    executableRelPath: null,
    sizeBytes: 1_200_000_000,
    platform: "windows",
    status: { installed: false, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "arch-202",
        store: "gog",
        storeAppId: "202",
        title: "Vault Runner",
        buildVersion: "1.0",
        mediaLabel: "USB Vault #1",
        shelfId: "S1",
        volumeCount: 1,
        originalSizeBytes: 1_200_000_000,
        compressedSizeBytes: 750_000_000,
        archivePath: "E:\\ColdShelf\\VaultRunner",
        archivedAt: "2026-01-02T00:00:00Z",
      },
    ],
    installedGame: null,
    metadata: null,
  },
];

function wrapGroups(entries: typeof SAMPLE_GAMES) {
  return entries.map((entry) => {
    const key = `${entry.store}:${entry.storeAppId}`;
    return {
      groupId: key,
      primary: entry,
      copies: [entry],
      storeBadges: [
        {
          store: entry.store,
          gameKey: key,
          status: entry.status.installed ? "installed" : "archived_on_shelf",
          isPrimary: true,
        },
      ],
      hasInstalledCopy: entry.status.installed,
      hasArchivedCopy: entry.status.archivedOnShelf,
    };
  });
}

describe("Unified Library 3 Listing Modes (grid / card / list)", () => {
  let savedSettings: Record<string, unknown>;

  beforeEach(async () => {
    await i18n.changeLanguage("en");
    resetGamepadEngineForTests();
    (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};

    savedSettings = {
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
      dynamicAmbientLighting: true,
      uiSoundEffects: false,
      printOutputDir: null,
      hideDuplicates: true,
      fuzzyDuplicateMatching: true,
      storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
      includeXboxGamePass: false,
      runInBackground: true,
      libraryViewMode: "grid",
      consoleViewMode: "slider",
      uiMode: "desktop",
      consoleFullscreen: false,
      hapticFeedbackEnabled: true,
      hapticIntensity: "balanced",
      uiSoundVolume: 0.5,
      controllerGlyphStyle: "auto",
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: { settings?: Record<string, unknown> }) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.50.0",
            coreVersion: "0.50.0",
            specVersion: "1.0",
            platform: "windows",
            isElevated: false,
          };
        case "get_settings":
          return savedSettings;
        case "save_settings":
          savedSettings = { ...savedSettings, ...(args?.settings ?? {}) };
          return savedSettings;
        case "get_cached_grouped_library_cmd":
        case "get_grouped_library_cmd":
          return wrapGroups(SAMPLE_GAMES);
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 1,
            totalOriginalBytes: 1_200_000_000,
            totalCompressedBytes: 750_000_000,
            totalSavedBytes: 450_000_000,
            verifiedOrParityCount: 1,
            healthPct: 100,
          };
        case "list_storage_devices":
        case "list_saved_print_designs_cmd":
          return [];
        case "consume_launch_restore_intent_cmd":
          return null;
        case "get_native_gamepad_state_cmd":
          return { connectedCount: 0, source: "xinput" };
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    cleanup();
    resetGamepadEngineForTests();
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("switches between grid, card, and list modes and persists libraryViewMode", async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getAllByText("Obsidian Quest").length).toBeGreaterThan(0);
    });

    const container = document.querySelector("[data-library-view-mode]");
    expect(container?.getAttribute("data-library-view-mode")).toBe("grid");

    // Switch to Card mode
    fireEvent.click(screen.getByRole("button", { name: "Card" }));
    await waitFor(() => {
      expect(
        document.querySelector('[data-library-view-mode="card"]'),
      ).not.toBeNull();
    });
    const cardEl = document.querySelector('[data-card-variant="card"]') as HTMLElement;
    expect(cardEl).not.toBeNull();
    expect(savedSettings.libraryViewMode).toBe("card");
    expect(within(cardEl).getByText("A tactile action RPG.")).toBeInTheDocument();

    // Switch to List mode
    fireEvent.click(screen.getByRole("button", { name: "List" }));
    await waitFor(() => {
      expect(
        document.querySelector('[data-library-view-mode="list"]'),
      ).not.toBeNull();
    });
    expect(document.querySelector('[data-card-variant="list"]')).not.toBeNull();
    expect(savedSettings.libraryViewMode).toBe("list");

    // Cycle back to Grid via gamepad `view` action
    act(() => {
      gamepadEngine.handleNativeAction({ action: "view", source: "xinput" });
    });
    await waitFor(() => {
      expect(
        document.querySelector('[data-library-view-mode="grid"]'),
      ).not.toBeNull();
    });
    expect(savedSettings.libraryViewMode).toBe("grid");
  });

  it("raises the library overlay above the fixed hint bar while game details are open", async () => {
    render(<App />);
    await screen.findAllByText("Obsidian Quest");
    const main = document.querySelector("main");
    expect(main).toHaveClass("z-10");

    await waitFor(() => expect(document.querySelector("[data-card-key] button")).not.toBeNull());
    const gameCard = document.querySelector("[data-card-key] button");
    if (!gameCard) throw new Error("Obsidian Quest card button was not rendered");
    fireEvent.click(gameCard);
    expect(await screen.findByRole("dialog", { name: "Obsidian Quest" })).toBeInTheDocument();
    expect(main).toHaveClass("z-40");

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(main).toHaveClass("z-10"));
  });
});
