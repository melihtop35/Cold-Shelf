import { DEFAULT_APPEARANCE } from "../theme/presets";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GameDetailModal } from "../components/GameDetailModal";
import { EmulatorProfilesSettings } from "../components/settings/EmulatorProfilesSettings";
import type {
  AppSettings,
  EmulatorPreset,
  EmulatorProfile,
  GroupedGameEntry,
  UnifiedGameEntry,
} from "../types/ipc";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invoke(cmd, args),
}));
vi.mock("../hooks/useLocalActivity", () => ({
  useLocalActivity: () => ({ snapshot: { games: {}, error: null }, error: null }),
}));

const PRESETS: EmulatorPreset[] = [
  {
    id: "dolphin",
    name: "Dolphin",
    defaultPlatformLabel: "GameCube / Wii",
    consolePlatforms: ["Nintendo GameCube", "Wii"],
    supportedHostPlatforms: ["windows", "linux"],
    defaultExtensions: ["rvz", "iso", "m3u"],
    defaultArgs: ["-b", "-e", "{rom}"],
    requiresCore: false,
    supportsFolderGames: false,
    requiresUserFirmware: false,
    supportTier: "supported",
  },
  {
    id: "pcsx2",
    name: "PCSX2",
    defaultPlatformLabel: "PlayStation 2",
    consolePlatforms: ["PlayStation 2"],
    supportedHostPlatforms: ["windows", "linux"],
    defaultExtensions: ["chd", "iso"],
    defaultArgs: ["-batch", "--", "{rom}"],
    requiresCore: false,
    supportsFolderGames: false,
    requiresUserFirmware: true,
    supportTier: "supported",
  },
  {
    id: "retroarch",
    name: "RetroArch",
    defaultPlatformLabel: "Multi-System (libretro)",
    consolePlatforms: ["Multi-System (libretro core)"],
    supportedHostPlatforms: ["windows", "linux"],
    defaultExtensions: ["chd", "zip"],
    defaultArgs: ["-L", "{core}", "{rom}"],
    requiresCore: true,
    supportsFolderGames: false,
    requiresUserFirmware: false,
    supportTier: "supported",
  },
  {
    id: "xenia",
    name: "Xenia",
    defaultPlatformLabel: "Xbox 360",
    consolePlatforms: ["Xbox 360"],
    supportedHostPlatforms: ["windows"],
    defaultExtensions: ["iso", "xiso", "xex"],
    defaultArgs: ["{rom}"],
    requiresCore: false,
    supportsFolderGames: true,
    requiresUserFirmware: false,
    supportTier: "experimental",
  },
];

function baseSettings(emulatorProfiles: EmulatorProfile[] = []): AppSettings {
  return {
    language: "en",
    steamPaths: [],
    gogPaths: [],
    epicPaths: [],
    amazonPaths: [],
    eaPaths: [],
    ubisoftPaths: [],
    manualGames: [],
    emulatorProfiles,
    tempDir: "/tmp/coldshelf",
    archiveFolders: [],
    defaultCompressionLevel: 6,
    linkedAccounts: [],
    dynamicAmbientLighting: true,
    uiSoundEffects: true,
    printOutputDir: null,
    hideDuplicates: true,
    fuzzyDuplicateMatching: true,
    storePriorityOrder: [
      "gog",
      "steam",
      "epic",
      "amazon",
      "ea",
      "ubisoft",
      "xbox",
      "playstation",
      "manual",
    ],
    includeXboxGamePass: false,
    runInBackground: true,
    localPlaytimeTracking: true,
    scheduledBackupDir: null,
    scheduledBackupRetention: { enabled: false, maxCount: null, maxAgeDays: null },
    periodicVerification: {
      enabled: false,
      intervalDays: 30,
      maxArchivesPerRun: 3,
      includeParityScan: false,
    },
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

describe("Phase 2.24 Emulator Profiles & Per-Game Launch UI", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    invoke.mockReset();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    delete window.__TAURI_INTERNALS__;
  });

  it("shows legal-use notice, preset OS/firmware/core fields, scan preview, and saves/deletes profiles", async () => {
    const user = userEvent.setup();
    const onSettingsSaved = vi.fn();
    const onLibraryChanged = vi.fn();

    invoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "list_emulator_presets_cmd") return PRESETS;
      if (cmd === "pick_archive_output_dir_cmd") return "D:\\Roms\\GameCube";
      if (cmd === "preview_emulator_profile_scan_cmd") {
        return {
          profileId: "dolphin-1",
          executableExists: true,
          coreRequired: false,
          coreExists: false,
          platformSupported: true,
          discoveredCount: 2,
          sampleTitles: ["Metroid Prime", "Super Mario Sunshine"],
          folderStatuses: [
            { folderPath: "D:\\Roms\\GameCube", exists: true, discoveredCount: 2 },
          ],
          warnings: [],
        };
      }
      if (cmd === "save_settings") {
        return (args as { settings: AppSettings }).settings;
      }
      return null;
    });

    const { rerender } = render(
      <EmulatorProfilesSettings
        settings={baseSettings()}
        platform="linux"
        onSettingsSaved={onSettingsSaved}
        onLibraryChanged={onLibraryChanged}
      />,
    );

    expect(screen.getByTestId("emulator-legal-notice")).toHaveTextContent(
      /never bundles, downloads, or distributes copyrighted games, ROMs, BIOS\/firmware/i,
    );

    await user.click(screen.getByRole("button", { name: "Add Emulator Profile" }));

    const presetSelect = screen.getByLabelText("Emulator Preset");
    // Xenia shows unsupported OS warning on Linux
    await user.selectOptions(presetSelect, "xenia");
    expect(screen.getByRole("alert")).toHaveTextContent(/Xenia is not supported on linux/i);

    // PCSX2 shows user firmware note
    await user.selectOptions(presetSelect, "pcsx2");
    expect(screen.getByText(/requires user-supplied console firmware or BIOS/i)).toBeInTheDocument();

    // RetroArch reveals libretro core input
    await user.selectOptions(presetSelect, "retroarch");
    expect(screen.getByLabelText("libretro Core Path")).toBeInTheDocument();

    // Switch to Dolphin, fill executable + ROM folder, preview discovery, and save
    await user.selectOptions(presetSelect, "dolphin");
    await user.type(screen.getByLabelText("Emulator Executable"), "C:\\Emulators\\Dolphin.exe");
    await user.click(screen.getByRole("button", { name: "Add ROM Folder" }));
    expect(screen.getByText("D:\\Roms\\GameCube")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Test Profile & Preview Discovery" }));
    const preview = await screen.findByTestId("emulator-scan-preview");
    expect(preview).toHaveTextContent("Discovery Preview: 2 game(s) found");
    expect(preview).toHaveTextContent("Metroid Prime, Super Mario Sunshine");

    await user.click(screen.getByRole("button", { name: "Save Profile" }));
    await waitFor(() => expect(onSettingsSaved).toHaveBeenCalledTimes(1));
    const savedSettings = onSettingsSaved.mock.calls[0][0] as AppSettings;
    expect(savedSettings.emulatorProfiles).toHaveLength(1);
    expect(savedSettings.emulatorProfiles[0].preset).toBe("dolphin");
    expect(onLibraryChanged).toHaveBeenCalled();

    // Rerender with saved profile and verify delete works
    rerender(
      <EmulatorProfilesSettings
        settings={savedSettings}
        platform="windows"
        onSettingsSaved={onSettingsSaved}
        onLibraryChanged={onLibraryChanged}
      />,
    );
    expect(screen.getByTestId(`emulator-profile-card-${savedSettings.emulatorProfiles[0].id}`)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(onSettingsSaved).toHaveBeenCalledTimes(2));
    expect((onSettingsSaved.mock.calls[1][0] as AppSettings).emulatorProfiles).toHaveLength(0);
  });

  it("handles emulator ROM launch, reveal-in-folder, single_file_rom guard, and per-game launch config in GameDetailModal", async () => {
    const user = userEvent.setup();
    const profile: EmulatorProfile = {
      id: "pcsx2-1",
      name: "PCSX2",
      preset: "pcsx2",
      platformLabel: "PlayStation 2",
      executablePath: "C:\\Emulators\\pcsx2.exe",
      corePath: null,
      workingDir: null,
      romFolders: ["D:\\Roms\\PS2"],
      fileExtensions: ["chd"],
      launchArgs: ["-batch", "--", "{rom}"],
      recursiveScan: true,
      enabled: true,
    };

    const romEntry: UnifiedGameEntry = {
      title: "Gran Turismo 4",
      store: "manual",
      storeAppId: "emu-pcsx2-1-abcdef123456",
      buildVersion: "PlayStation 2",
      installPath: "D:\\Roms\\PS2\\Gran Turismo 4 (USA).chd",
      installDirName: "PS2",
      executableRelPath: null,
      sizeBytes: 3_200_000_000,
      platform: "windows",
      status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
      shelfArchives: [],
      installedGame: null,
      metadata: null,
      archivalBlockedReason: "single_file_rom",
      emulatorGame: {
        profileId: "pcsx2-1",
        profileName: "PCSX2",
        preset: "pcsx2",
        platformLabel: "PlayStation 2",
        romPath: "D:\\Roms\\PS2\\Gran Turismo 4 (USA).chd",
        isSingleFileRom: true,
        requiresUserFirmware: true,
        hasCustomOverride: false,
      },
    };

    const group: GroupedGameEntry = {
      groupId: "manual:emu-pcsx2-1-abcdef123456",
      primary: romEntry,
      copies: [romEntry],
      storeBadges: [
        {
          store: "manual",
          gameKey: "manual:emu-pcsx2-1-abcdef123456",
          status: "installed",
          isPrimary: true,
        },
      ],
      hasInstalledCopy: true,
      hasArchivedCopy: false,
    };

    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_settings") return baseSettings([profile]);
      if (cmd === "get_emulator_game_config_cmd") return null;
      if (cmd === "open_game_in_store_cmd") return "emulatorLaunch";
      if (cmd === "reveal_path_in_folder_cmd") return null;
      if (cmd === "preview_emulator_launch_cmd") {
        return {
          profileId: "pcsx2-1",
          profileName: "PCSX2",
          preset: "pcsx2",
          executable: "C:\\Emulators\\pcsx2.exe",
          args: ["-fullscreen", "D:\\Roms\\PS2\\Gran Turismo 4 (USA).chd"],
          workingDir: "C:\\Emulators",
          romPath: "D:\\Roms\\PS2\\Gran Turismo 4 (USA).chd",
          corePath: null,
          usesOverride: true,
        };
      }
      if (cmd === "save_emulator_game_config_cmd") {
        return {
          gameKey: "manual:emu-pcsx2-1-abcdef123456",
          profileId: null,
          customArgs: ["-fullscreen", "{rom}"],
          corePathOverride: null,
          workingDirOverride: null,
          romPathOverride: null,
        };
      }
      if (cmd === "clear_emulator_game_config_cmd") return true;
      return null;
    });

    render(
      <GameDetailModal
        group={group}
        platform="windows"
        onClose={() => {}}
        onArchiveGame={() => {}}
        onRestoreArchivePath={() => {}}
        onPrintBoxArt={() => {}}
        onFixMatch={() => {}}
      />,
    );

    expect(screen.getByText("PCSX2 · PlayStation 2")).toBeInTheDocument();
    expect(
      screen.getByText(/Single-file ROM in a shared folder/i),
    ).toBeInTheDocument();

    // Play launches via emulatorLaunch
    await user.click(screen.getByRole("button", { name: "Play in PCSX2" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      /Emulator launch requested with verified profile settings/i,
    );

    // Open folder reveals single-file ROM rather than executing it
    await user.click(screen.getByRole("button", { name: "Open Install Folder" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("reveal_path_in_folder_cmd", {
        path: "D:\\Roms\\PS2\\Gran Turismo 4 (USA).chd",
      }),
    );

    // Open per-game launch config, edit args, preview, save, and reset
    await user.click(screen.getByRole("button", { name: "Launch Config" }));
    const argsBox = await screen.findByLabelText(/Custom Arguments/i);
    await user.type(argsBox, "-fullscreen\n{rom}");

    await user.click(screen.getByRole("button", { name: "Preview Command" }));
    const launchPreview = await screen.findByTestId("emulator-launch-preview");
    expect(launchPreview).toHaveTextContent("C:\\Emulators\\pcsx2.exe");
    expect(launchPreview).toHaveTextContent("-fullscreen");

    await user.click(screen.getByRole("button", { name: "Save Launch Config" }));
    expect(await screen.findByText("Per-game emulator launch configuration saved.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Reset to Defaults" }));
    expect(await screen.findByText("Reset to emulator profile defaults.")).toBeInTheDocument();
  });
});
