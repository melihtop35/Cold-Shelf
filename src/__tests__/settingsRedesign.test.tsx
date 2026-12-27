import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { ConsoleSettingsView } from "../components/console/ConsoleSettingsView";
import { ExperienceSettings } from "../components/settings/ExperienceSettings";
import { SettingsView } from "../components/settings/SettingsView";
import { mockIpc } from "../test/ipcMocks";
import type { AppSettings } from "../types/ipc";

const mockInvoke = vi.fn();
const mockListen = vi.fn(async () => () => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mockListen(),
}));

function makeSettings(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    ...mockIpc.getSettings(),
    linkedAccounts: [
      {
        store: "steam",
        linked: true,
        accountLabel: "DemoUser",
        lastSyncedAt: "2026-12-20T10:00:00Z",
        ownedCount: 12,
        authMode: "webview_session",
        statusNote: null,
        syncStatus: "complete",
        lastSyncAttemptAt: "2026-12-20T10:00:00Z",
      },
    ],
    emulatorProfiles: [
      {
        id: "dolphin-1",
        name: "Dolphin",
        preset: "dolphin",
        platformLabel: "GameCube / Wii",
        executablePath: "C:\\Emulators\\Dolphin.exe",
        corePath: null,
        workingDir: null,
        romFolders: ["C:\\ROMs\\GC"],
        fileExtensions: ["iso", "rvz"],
        launchArgs: ["{rom}"],
        recursiveScan: true,
        enabled: true,
      },
    ],
    scheduledBackupDir: "D:\\Backups",
    ...overrides,
  };
}

function SettingsHarness({ initial }: { initial: AppSettings }) {
  const [settings, setSettings] = useState(initial);
  return (
    <SettingsView
      appInfo={mockIpc.getAppInfo()}
      settings={settings}
      onSettingsSaved={setSettings}
      onUiModeChange={(uiMode) => setSettings((prev) => ({ ...prev, uiMode }))}
      onLibraryChanged={vi.fn()}
      onRefreshMetadata={vi.fn()}
      onClearMetadataCache={vi.fn().mockResolvedValue({ deletedRows: 2, clearedFiles: 4 })}
    />
  );
}

describe("settings redesign", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    mockInvoke.mockReset();
    mockListen.mockClear();
    window.__TAURI_INTERNALS__ = {};

    mockInvoke.mockImplementation(async (cmd: string, args?: { settings?: AppSettings }) => {
      switch (cmd) {
        case "save_settings":
          return args?.settings;
        case "get_oauth_urls":
          return { gogAuthUrl: "", epicAuthUrl: "" };
        case "has_steamgriddb_key_cmd":
          return false;
        case "list_dedup_exclusions_cmd":
          return [];
        case "default_print_output_dir_cmd":
          return "C:\\Print";
        case "default_save_backups_dir_cmd":
          return "C:\\SaveBackups";
        case "get_autostart_cmd":
          return false;
        case "list_emulator_presets_cmd":
          return [];
        case "scheduled_application_restore_cmd":
          return false;
        case "application_restore_result_cmd":
          return null;
        case "get_scheduled_backup_status_cmd":
          return { availableBackups: [] };
        case "get_periodic_verification_status_cmd":
          return { running: false, entries: [], healthyCount: 0, verifiedNoParityCount: 0, unavailableCount: 0, missingVolumesCount: 0, repairableCount: 0, unrepairableCount: 0, failedCount: 0, deferredCount: 0 };
        case "update_installation_kind":
          return "unsupported";
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
  });

  it("organizes desktop settings into 8 distinct sidebar categories with badges and clean separation", async () => {
    render(<SettingsHarness initial={makeSettings()} />);

    const nav = screen.getByRole("navigation", { name: "Settings categories" });

    // Default General category only shows general settings, not backups or paths or duplicate hider
    expect(within(nav).getByRole("button", { name: "General" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("combobox", { name: "Language" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Start with the computer" })).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: /Dynamic Ambient Lighting/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: /Hide Duplicate Games/i })).not.toBeInTheDocument();
    expect(screen.queryByText("Application backup")).not.toBeInTheDocument();

    // Dynamic badges appear for linked accounts and emulator profiles
    expect(within(nav).getByRole("button", { name: /Store Accounts/i })).toHaveTextContent("1");
    expect(within(nav).getByRole("button", { name: /Emulators/i })).toHaveTextContent("1");

    // Appearance & Input
    fireEvent.click(within(nav).getByRole("button", { name: "Appearance & Input" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Appearance & Input" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: /Dynamic Ambient Lighting/i })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: /Controller Haptic Feedback/i })).toBeInTheDocument();
    expect(screen.queryByLabelText(/Steam Library Roots/i)).not.toBeInTheDocument();

    // Library & Metadata
    fireEvent.click(within(nav).getByRole("button", { name: "Library & Metadata" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Library & Metadata" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: /Hide Duplicate Games/i })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: /Include Xbox Game Pass/i })).toBeInTheDocument();
    expect(screen.getByText(/SteamGridDB Cover Art Key/i)).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /Clear Cache & Re-match/i })).toHaveLength(1);

    // Store Accounts (no metadata key form mixed in)
    fireEvent.click(within(nav).getByRole("button", { name: /Store Accounts/i }));
    expect(await screen.findByRole("button", { name: /Sync All Linked Accounts/i })).toBeInTheDocument();
    expect(screen.queryByText(/SteamGridDB Cover Art Key/i)).not.toBeInTheDocument();

    // Emulators
    fireEvent.click(within(nav).getByRole("button", { name: /Emulators/i }));
    expect(await screen.findByTestId("emulator-profiles-section")).toBeInTheDocument();

    // Folders & Paths
    fireEvent.click(within(nav).getByRole("button", { name: "Folders & Paths" }));
    expect(await screen.findByLabelText(/Steam Library Roots/i)).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: /Dynamic Ambient Lighting/i })).not.toBeInTheDocument();

    // Backups & Integrity
    fireEvent.click(within(nav).getByRole("button", { name: "Backups & Integrity" }));
    expect(await screen.findByTestId("periodic-verification-settings")).toBeInTheDocument();

    // About & Diagnostics
    fireEvent.click(within(nav).getByRole("button", { name: "About & Diagnostics" }));
    expect(await screen.findByRole("button", { name: /Open Diagnostics Log/i })).toBeInTheDocument();
    expect(screen.getByText("App Version")).toBeInTheDocument();
    expect(screen.getByText("Core Engine")).toBeInTheDocument();
    expect(screen.getByText("Archive Spec")).toBeInTheDocument();
    expect(screen.getByText("Platform")).toBeInTheDocument();
    expect(screen.getByText("Software Updates")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Visit meganss.com.tr/i })).toBeInTheDocument();

    // Content pane establishes container query context without artificial max-w-4xl clamp
    const aboutHeading = screen.getByRole("heading", { level: 2, name: "About & Diagnostics" });
    const contentPane = aboutHeading.closest(".\\@container");
    expect(contentPane).not.toBeNull();
    expect(contentPane?.className).not.toContain("max-w-4xl");
  });

  it("supports instant search and jumps to matching categories in English and Turkish", async () => {
    render(<SettingsHarness initial={makeSettings()} />);

    const searchInput = screen.getByRole("searchbox", { name: "Search settings..." });

    fireEvent.change(searchInput, { target: { value: "Game Pass" } });
    expect(screen.getByRole("heading", { level: 2, name: "Search results" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Include Xbox Game Pass Games/i }));
    expect(await screen.findByRole("heading", { level: 2, name: "Library & Metadata" })).toBeInTheDocument();
    expect(searchInput).toHaveValue("");

    fireEvent.change(searchInput, { target: { value: "SteamGridDB" } });
    fireEvent.click(screen.getByRole("button", { name: /SteamGridDB Cover Art Key/i }));
    expect(await screen.findByRole("heading", { level: 2, name: "Library & Metadata" })).toBeInTheDocument();

    // Empty search state
    fireEvent.change(searchInput, { target: { value: "nonexistent-xyz-setting" } });
    expect(screen.getByText(/No settings matched/i)).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "Clear search" })[0]);
    expect(searchInput).toHaveValue("");

    // Turkish search
    await act(async () => {
      await i18n.changeLanguage("tr");
    });
    const trSearch = await screen.findByRole("searchbox", { name: "Ayarlarda ara..." });
    fireEvent.change(trSearch, { target: { value: "yedek" } });
    expect(screen.getAllByRole("button", { name: /Yedekler ve Bütünlük/i }).length).toBeGreaterThan(0);

    fireEvent.change(trSearch, { target: { value: "emülatör" } });
    fireEvent.click(screen.getByRole("button", { name: /Öykünücü Profilleri/i }));
    expect(await screen.findByTestId("emulator-profiles-section")).toBeInTheDocument();
  });

  it("persists ExperienceSettings controls immediately on change", () => {
    const onUpdateSettings = vi.fn();
    render(<ExperienceSettings settings={makeSettings()} onUpdateSettings={onUpdateSettings} />);

    fireEvent.click(screen.getByRole("switch", { name: /Dynamic Ambient Lighting/i }));
    expect(onUpdateSettings).toHaveBeenCalledWith({ dynamicAmbientLighting: false });

    fireEvent.click(screen.getByRole("switch", { name: /UI Sound Effects/i }));
    expect(onUpdateSettings).toHaveBeenCalledWith({ uiSoundEffects: false });

    fireEvent.change(screen.getByRole("slider", { name: "UI Sound Volume" }), {
      target: { value: "80" },
    });
    expect(onUpdateSettings).toHaveBeenCalledWith({ uiSoundVolume: 0.8 });

    fireEvent.click(screen.getByRole("switch", { name: /Controller Haptic Feedback/i }));
    expect(onUpdateSettings).toHaveBeenCalledWith({ hapticFeedbackEnabled: false });

    fireEvent.click(screen.getByRole("radio", { name: "PlayStation" }));
    expect(onUpdateSettings).toHaveBeenCalledWith({ controllerGlyphStyle: "playstation" });
  });

  it("shows dirty state, discards edits, and saves StorePathsSettings cleanly", async () => {
    render(<SettingsHarness initial={makeSettings({ steamPaths: ["C:\\Steam"] })} />);

    const nav = screen.getByRole("navigation", { name: "Settings categories" });
    fireEvent.click(within(nav).getByRole("button", { name: "Folders & Paths" }));

    const steamInput = await screen.findByLabelText(/Steam Library Roots/i);
    expect(steamInput).toHaveValue("C:\\Steam");

    fireEvent.change(steamInput, { target: { value: "D:\\SteamLibrary" } });
    expect(screen.getByText("You have unsaved folder or path changes.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(steamInput).toHaveValue("C:\\Steam");
    expect(screen.queryByText("You have unsaved folder or path changes.")).not.toBeInTheDocument();

    fireEvent.change(steamInput, { target: { value: "E:\\Games\\Steam" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Settings" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_settings",
        expect.objectContaining({
          settings: expect.objectContaining({ steamPaths: ["E:\\Games\\Steam"] }),
        }),
      );
    });
    expect(await screen.findByText("Settings saved.")).toBeInTheDocument();
  });

  it("defaults ConsoleSettingsView to Display & Input and switches across its 4 categories", async () => {
    render(
      <ConsoleSettingsView
        appInfo={mockIpc.getAppInfo()}
        settings={makeSettings({ uiMode: "console" })}
        gamepadEnabled={false}
        onUpdateSettings={vi.fn()}
        onSettingsSaved={vi.fn()}
        onToggleFullscreen={vi.fn()}
        onExitConsoleMode={vi.fn()}
        onRefreshLibrary={vi.fn()}
      />,
    );

    const nav = screen.getByRole("navigation", { name: "Console settings categories" });
    expect(within(nav).getByRole("button", { name: "Display & Input" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(screen.getByRole("button", { name: "Desktop Mode" })).toBeInTheDocument();
    expect(screen.getByText("Detected Controller")).toBeInTheDocument();
    expect(screen.queryByText("Application backup")).not.toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Theme & Scale" }));
    expect(await screen.findByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "System & Language" }));
    expect(await screen.findByRole("switch", { name: "Start with the computer" })).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Storage & Backups" }));
    expect(await screen.findByText("Archive folders")).toBeInTheDocument();
  });
});
