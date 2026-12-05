import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { gamepadEngine, resetGamepadEngineForTests } from "../utils/gamepadEngine";
import { clearConsoleScreenshotCache } from "../utils/consoleScreenshots";

const mockInvoke = vi.fn();
const mockListen = vi.fn(async () => () => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mockListen(),
}));

import { App } from "../App";

const GAMES = [
  {
    title: "Cyber Arena",
    store: "steam",
    storeAppId: "301",
    buildVersion: "2.0",
    installPath: "C:\\Games\\CyberArena",
    installDirName: "CyberArena",
    executableRelPath: "cyber.exe",
    sizeBytes: 4_000_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Cyber Arena",
      store: "steam",
      storeAppId: "301",
      buildVersion: "2.0",
      installPath: "C:\\Games\\CyberArena",
      installDirName: "CyberArena",
      executableRelPath: "cyber.exe",
      sizeBytes: 4_000_000_000,
      platform: "windows",
    },
    metadata: null,
  },
  {
    title: "Disc Legend",
    store: "gog",
    storeAppId: "302",
    buildVersion: "1.0",
    installPath: null,
    installDirName: null,
    executableRelPath: null,
    sizeBytes: 1_500_000_000,
    platform: "windows",
    status: { installed: false, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "arch-302",
        store: "gog",
        storeAppId: "302",
        title: "Disc Legend",
        buildVersion: "1.0",
        mediaLabel: "USB Vault #2",
        shelfId: "S2",
        volumeCount: 1,
        originalSizeBytes: 1_500_000_000,
        compressedSizeBytes: 900_000_000,
        archivePath: "F:\\ColdShelf\\DiscLegend",
        archivedAt: "2026-01-03T00:00:00Z",
      },
    ],
    installedGame: null,
    metadata: null,
  },
];

function wrapGroups() {
  return GAMES.map((entry) => {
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

describe("Play-First Console Mode", () => {
  let savedSettings: Record<string, unknown>;

  beforeEach(async () => {
    await i18n.changeLanguage("en");
    clearConsoleScreenshotCache();
    mockInvoke.mockClear();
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
          return wrapGroups();
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 1,
            totalOriginalBytes: 1_500_000_000,
            totalCompressedBytes: 900_000_000,
            totalSavedBytes: 600_000_000,
            verifiedOrParityCount: 1,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [
            {
              mountPath: "F:\\",
              label: "COLD_USB",
              fileSystem: "exFAT",
              busType: "usb",
              osDriveType: "removable",
              isRemovableMedia: true,
              partitionClass: "standard_data",
              freeBytes: 10_000_000_000,
              totalBytes: 32_000_000_000,
              eligibility: "eligible_removable",
              eligibilityReason: "Ready",
              manifest: {
                archiveId: "arch-302",
                archivePath: "F:\\ColdShelf\\DiscLegend",
                gameTitle: "Disc Legend",
                store: "gog",
                buildVersion: "1.0",
                volumeIndex: 1,
                totalVolumes: 1,
                originalSizeBytes: 1_500_000_000,
                compressedSizeBytes: 900_000_000,
              },
              vault: null,
            },
          ];
        case "open_game_in_store_cmd":
          return "requested";
        case "inspect_coldshelf_media":
          return {
            specVersion: "1.0",
            archiveId: "arch-302",
            createdAt: "2026-01-03T00:00:00Z",
            mediaLabel: "USB Vault #2",
            mediaPreset: "single_drive",
            volumeIndex: 1,
            totalVolumes: 1,
            compression: "zstd",
            compressionLevel: 6,
            originalSizeBytes: 1_500_000_000,
            compressedSizeBytes: 900_000_000,
            fileCount: 120,
            chunkCount: 1,
            chunks: [],
            game: {
              title: "Disc Legend",
              store: "gog",
              store_app_id: "302",
              build_version: "1.0",
              install_dir_name: "DiscLegend",
              platform: "windows",
            },
          };
        case "resolve_restore_target_cmd":
          return {
            recommendedPath: "C:\\Games\\DiscLegend",
            candidates: [],
          };
        case "list_archive_extras_cmd":
        case "list_saved_print_designs_cmd":
        case "fetch_console_screenshots_cmd":
          return [];
        case "consume_launch_restore_intent_cmd":
          return null;
        case "get_native_gamepad_state_cmd":
          return { connectedCount: 1, source: "xinput" };
        default:
          return null;
      }
    });
  });

  it("starts fetching screenshots for the whole library in desktop mode", async () => {
    render(<App />);
    await screen.findAllByText("Cyber Arena");
    await waitFor(() => {
      const calls = mockInvoke.mock.calls.filter(([cmd]) => cmd === "fetch_console_screenshots_cmd");
      expect(calls.map(([, args]) => args.storeAppId).sort()).toEqual(["301", "302"]);
    });
    expect(screen.queryByTestId("console-shell")).not.toBeInTheDocument();
  });

  afterEach(() => {
    cleanup();
    resetGamepadEngineForTests();
    vi.restoreAllMocks();
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("keeps the latest gamepad focus during rapid moves and scroll-induced hover", async () => {
    render(<App />);
    await screen.findAllByText("Cyber Arena");
    fireEvent.click(screen.getByTestId("enter-console-mode"));
    await screen.findByTestId("console-shell");
    const cards = Array.from(document.querySelectorAll<HTMLElement>("[data-console-card-key]"));
    expect(cards).toHaveLength(2);
    act(() => cards[0].querySelector("button")!.focus());
    const frames = new Map<number, FrameRequestCallback>();
    let nextFrame = 0;
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.set(++nextFrame, callback);
      return nextFrame;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation((id) => { frames.delete(id); });
    act(() => {
      gamepadEngine.handleNativeAction({ action: "right", source: "xinput" });
      gamepadEngine.handleNativeAction({ action: "left", source: "xinput" });
    });
    expect(cards[0]).toHaveAttribute("data-focused", "true");
    fireEvent.mouseEnter(cards[1]);
    expect(cards[0]).toHaveAttribute("data-focused", "true");
    act(() => {
      for (const callback of Array.from(frames.values())) callback(performance.now());
    });
    expect(cards[0]).toHaveAttribute("data-focused", "true");
    vi.spyOn(cards[0], "getBoundingClientRect").mockReturnValue({
      x: 10, y: -300, left: 10, top: -300, right: 110, bottom: -100,
      width: 100, height: 200, toJSON: () => ({}),
    });
    vi.spyOn(cards[1], "getBoundingClientRect").mockReturnValue({
      x: 10, y: 100, left: 10, top: 100, right: 110, bottom: 300,
      width: 100, height: 200, toJSON: () => ({}),
    });
    act(() => gamepadEngine.handleNativeAction({ action: "right", source: "xinput" }));
    expect(cards[1]).toHaveAttribute("data-focused", "true");
  });

  it.each(["slider", "grid"] as const)("toggles between the first and last game in %s view", async (mode) => {
    render(<App />);
    await screen.findAllByText("Cyber Arena");
    fireEvent.click(screen.getByTestId("enter-console-mode"));
    await screen.findByTestId("console-shell");
    if (mode === "grid") {
      act(() => gamepadEngine.handleNativeAction({ action: "view", source: "xinput" }));
      await waitFor(() => expect(document.querySelector('[data-console-browser-mode="grid"]')).not.toBeNull());
    }
    const cards = Array.from(document.querySelectorAll<HTMLElement>("[data-console-card-key]"));
    expect(cards).toHaveLength(2);
    const scrollIntoView = vi.fn();
    cards[0].scrollIntoView = scrollIntoView;
    act(() => cards[1].querySelector("button")!.focus());
    expect(cards[1]).toHaveAttribute("data-focused", "true");
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
    expect(cards[0]).toHaveAttribute("data-focused", "true");
    await waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith(
      expect.objectContaining({ behavior: "auto" }),
    ));
    expect(screen.getByText("Start / End")).toBeInTheDocument();
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
    expect(cards[1]).toHaveAttribute("data-focused", "true");
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down_repeat", source: "xinput" }));
    expect(cards[1]).toHaveAttribute("data-focused", "true");
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
    expect(cards[0]).toHaveAttribute("data-focused", "true");
  });

  it.each(["slider", "grid"] as const)("returns to the first game when it is offscreen in %s view", async (mode) => {
    render(<App />);
    await screen.findAllByText("Cyber Arena");
    fireEvent.click(screen.getByTestId("enter-console-mode"));
    await screen.findByTestId("console-shell");
    if (mode === "grid") {
      act(() => gamepadEngine.handleNativeAction({ action: "view", source: "xinput" }));
      await waitFor(() => expect(document.querySelector('[data-console-browser-mode="grid"]')).not.toBeNull());
    }
    const cards = Array.from(document.querySelectorAll<HTMLElement>("[data-console-card-key]"));
    act(() => cards[0].querySelector("button")!.focus());
    const rect = vi.spyOn(cards[0], "getBoundingClientRect").mockReturnValue({
      x: 10, y: -300, left: 10, top: -300, right: 110, bottom: -100,
      width: 100, height: 200, toJSON: () => ({}),
    });
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
    expect(cards[0]).toHaveAttribute("data-focused", "true");
    rect.mockReturnValue({
      x: 10, y: 100, left: 10, top: 100, right: 110, bottom: 300,
      width: 100, height: 200, toJSON: () => ({}),
    });
    if (mode === "slider") {
      const rail = document.querySelector<HTMLElement>('[data-console-browser-mode="slider"]')!;
      rail.scrollLeft = 100;
      act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
      expect(cards[0]).toHaveAttribute("data-focused", "true");
      rail.scrollLeft = 0;
    }
    act(() => gamepadEngine.handleNativeAction({ action: "dpad_down", source: "xinput" }));
    expect(cards[1]).toHaveAttribute("data-focused", "true");
  });

  it("routes native right-stick horizontal input to the slider rail", async () => {
    render(<App />);
    await screen.findAllByText("Cyber Arena");
    fireEvent.click(screen.getByTestId("enter-console-mode"));
    await screen.findByTestId("console-shell");
    const rail = document.querySelector<HTMLElement>('[data-console-browser-mode="slider"]')!;
    const scrollBy = vi.fn();
    rail.scrollBy = scrollBy;
    let frame: FrameRequestCallback = () => {};
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frame = callback;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    act(() => gamepadEngine.handleNativeScroll({ axisX: 0, axisY: 1, source: "xinput" }));
    expect(scrollBy).not.toHaveBeenCalled();
    act(() => {
      gamepadEngine.handleNativeScroll({ axisX: 1, axisY: 0, source: "xinput" });
      frame(performance.now() + 16);
    });
    expect(scrollBy).toHaveBeenCalledWith(expect.objectContaining({ left: expect.any(Number) }));
  });

  it("enters focused play-first Console Mode, omits Print/Archive authoring, supports 2 views, plug&play media, quick drawer, and launches games", async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getAllByText("Cyber Arena").length).toBeGreaterThan(0);
    });

    // Enter Console Mode from Desktop TopConsoleBar
    fireEvent.click(screen.getByTestId("enter-console-mode"));
    await waitFor(() => {
      expect(screen.getByTestId("console-shell")).toBeInTheDocument();
    });

    // Strictly play-focused navigation: Games, Plug & Play, Settings — NO Print Studio or Physical Shelf authoring
    expect(document.querySelector('[data-console-tab="games"]')).not.toBeNull();
    expect(document.querySelector('[data-console-tab="media"]')).not.toBeNull();
    expect(document.querySelector('[data-console-tab="settings"]')).not.toBeNull();
    expect(screen.queryByText("Print Box Art Studio")).not.toBeInTheDocument();
    expect(screen.queryByText("Archive / Vault Wizard")).not.toBeInTheDocument();

    // Opens in bespoke Vault Stage Slider independently of Desktop's grid layout,
    // and cycles only between the 2 console views (slider <-> grid) via `view`
    await waitFor(() => {
      expect(document.querySelector('[data-console-browser-mode="slider"]')).not.toBeNull();
    });
    expect(savedSettings.libraryViewMode).toBe("grid");
    const focusedGameKey = document
      .querySelector('[data-focused="true"]')
      ?.getAttribute("data-console-card-key");
    expect(focusedGameKey).toBeTruthy();

    act(() => {
      gamepadEngine.handleNativeAction({ action: "view", source: "xinput" });
    });
    await waitFor(() => {
      expect(document.querySelector('[data-console-browser-mode="grid"]')).not.toBeNull();
    });
    act(() => {
      gamepadEngine.handleNativeAction({ action: "view", source: "xinput" });
    });
    await waitFor(() => {
      expect(document.querySelector('[data-console-browser-mode="slider"]')).not.toBeNull();
    });

    // D-Pad cycles the mini store filter and sort without touching game focus
    act(() => {
      gamepadEngine.handleNativeAction({ action: "dpad_right", source: "xinput" });
    });
    await waitFor(() => {
      expect(
        document.querySelector('[data-console-store-filter="steam"]')?.getAttribute("aria-pressed"),
      ).toBe("true");
    });
    act(() => {
      gamepadEngine.handleNativeAction({ action: "dpad_left", source: "xinput" });
    });
    await waitFor(() => {
      expect(
        document.querySelector('[data-console-store-filter="all"]')?.getAttribute("aria-pressed"),
      ).toBe("true");
    });
    act(() => {
      gamepadEngine.handleNativeAction({ action: "dpad_up", source: "xinput" });
    });
    await waitFor(() => {
      expect(screen.getByTestId("console-sort-toggle")).toHaveTextContent("Size");
    });
    act(() => {
      gamepadEngine.handleNativeAction({ action: "dpad_up", source: "xinput" });
    });
    expect(
      document
        .querySelector('[data-focused="true"]')
        ?.getAttribute("data-console-card-key"),
    ).toBe(focusedGameKey);

    // Mini Store filter narrows games cleanly to GOG only and resets back to All Stores
    const gogFilterBtn = document.querySelector('[data-console-store-filter="gog"]') as HTMLButtonElement;
    expect(gogFilterBtn).not.toBeNull();
    fireEvent.click(gogFilterBtn);
    await waitFor(() => {
      expect(screen.queryByRole("heading", { level: 3, name: "Cyber Arena" })).toBeNull();
      expect(screen.getAllByText("Disc Legend").length).toBeGreaterThan(0);
    });
    fireEvent.click(document.querySelector('[data-console-store-filter="all"]') as HTMLButtonElement);
    await waitFor(() => {
      expect(screen.getAllByText("Cyber Arena").length).toBeGreaterThan(0);
    });

    // Pressing Y / search opens Console On-Screen Keyboard and typing filters live
    act(() => {
      gamepadEngine.handleNativeAction({ action: "search", source: "xinput" });
    });
    const kbDialog = await screen.findByRole("dialog", { name: "Console Search Keyboard" });
    fireEvent.click(within(kbDialog).getByRole("button", { name: "C" }));
    fireEvent.click(within(kbDialog).getByRole("button", { name: "Y" }));
    await waitFor(() => {
      expect(within(kbDialog).getByTestId("console-keyboard-value")).toHaveTextContent("cy");
    });
    fireEvent.click(within(kbDialog).getByRole("button", { name: "Done" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Console Search Keyboard" })).not.toBeInTheDocument();
    });
    expect(screen.queryByRole("heading", { level: 3, name: "Disc Legend" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    await waitFor(() => {
      expect(screen.getAllByText("Disc Legend").length).toBeGreaterThan(0);
    });

    // Play installed game directly with A/confirm
    act(() => {
      gamepadEngine.handleNativeAction({ action: "confirm", source: "xinput" });
    });
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "open_game_in_store_cmd",
        expect.objectContaining({ store: "steam", appId: "301", installed: true }),
      );
    });

    // Navigate via RB to Plug & Play tab and see detected ColdShelf archive ready to install
    act(() => {
      gamepadEngine.handleNativeAction({ action: "rb", source: "xinput" });
    });
    await waitFor(() => {
      expect(screen.getByText("ColdShelf Media & Archive Installer")).toBeInTheDocument();
    });
    expect(screen.getByText("Disc Legend")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Install to SSD" })).toBeInTheDocument();

    // Open Control Center drawer with Start/Menu button
    act(() => {
      gamepadEngine.handleNativeAction({ action: "menu", source: "xinput" });
    });
    await waitFor(() => {
      expect(screen.getByText("Control Center")).toBeInTheDocument();
    });

    // Return to Desktop Mode from Quick Drawer
    const drawerDialog = screen.getByRole("dialog", { name: "Control Center" });
    fireEvent.click(within(drawerDialog).getByRole("button", { name: "Desktop Mode" }));
    await waitFor(() => {
      expect(screen.queryByTestId("console-shell")).not.toBeInTheDocument();
    });
    expect(savedSettings.uiMode).toBe("desktop");
  });
});
