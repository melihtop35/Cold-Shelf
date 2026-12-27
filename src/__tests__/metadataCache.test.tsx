import { DEFAULT_APPEARANCE } from "../theme/presets";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { SettingsView } from "../components/settings/SettingsView";
import { ArchiveFoldersSettings } from "../components/settings/ArchiveFoldersSettings";
import { MetadataSettings } from "../components/settings/MetadataSettings";
import type { AppSettings } from "../types/ipc";
import {
  clearArtworkCache,
  invalidateArtworkPaths,
  resolveCachedImageDataUrl,
} from "../utils/artworkCache";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

const BASE_SETTINGS: AppSettings = {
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
  archiveFolders: [],
  defaultCompressionLevel: 6,
  linkedAccounts: [],
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
  printOutputDir: null,
  hideDuplicates: true,
  fuzzyDuplicateMatching: true,
  storePriorityOrder: ["gog", "steam", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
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

describe("artworkCache invalidation and Settings clear metadata cache", () => {
  beforeEach(() => {
    clearArtworkCache();
    mockInvoke.mockReset();
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  });

  it("saves field sources without replacing other settings and surfaces save failures", async () => {
    const onSaved = vi.fn();
    mockInvoke.mockImplementation(async (cmd: string, args?: { settings?: AppSettings }) => {
      if (cmd === "save_settings") return args?.settings;
      throw new Error(`Unexpected command: ${cmd}`);
    });
    render(<MetadataSettings settings={BASE_SETTINGS} onSettingsSaved={onSaved}
      steamGridConfigured={false} onSteamGridConfiguredChange={vi.fn()} accountBusy={false}
      runAccountAction={async (fn) => fn()} />);
    fireEvent.change(screen.getByLabelText("Description"), { target: { value: "wikipedia" } });
    fireEvent.change(screen.getByLabelText("Artwork"), { target: { value: "disabled" } });
    fireEvent.click(screen.getByRole("button", { name: "Save source preferences" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Source preferences saved.");
    expect(onSaved).toHaveBeenCalledWith({
      ...BASE_SETTINGS,
      metadataFieldSources: {
        description: "wikipedia", developerPublisher: "auto", releaseYear: "auto",
        genres: "auto", artwork: "disabled", preserveExistingFieldsOnRefresh: true,
      },
    });
    mockInvoke.mockRejectedValueOnce(new Error("disk full"));
    fireEvent.click(screen.getByRole("button", { name: "Save source preferences" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(onSaved).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("does not cache null reads and re-fetches after invalidateArtworkPaths", async () => {
    mockInvoke
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce("data:image/jpeg;base64,FIRST")
      .mockResolvedValueOnce("data:image/jpeg;base64,SECOND");

    const firstNull = await resolveCachedImageDataUrl("C:\\cache\\cover.jpg");
    expect(firstNull).toBeNull();

    const firstValid = await resolveCachedImageDataUrl("C:\\cache\\cover.jpg");
    expect(firstValid).toBe("data:image/jpeg;base64,FIRST");

    const cachedHit = await resolveCachedImageDataUrl("C:\\cache\\cover.jpg");
    expect(cachedHit).toBe("data:image/jpeg;base64,FIRST");
    expect(mockInvoke).toHaveBeenCalledTimes(2);

    invalidateArtworkPaths(["C:\\cache\\cover.jpg"]);
    const refreshed = await resolveCachedImageDataUrl("C:\\cache\\cover.jpg");
    expect(refreshed).toBe("data:image/jpeg;base64,SECOND");
    expect(mockInvoke).toHaveBeenCalledTimes(3);
  });

  it("triggers onClearMetadataCache and displays cleared counts in SettingsView", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_oauth_urls") return { gogAuthUrl: "", epicAuthUrl: "" };
      if (cmd === "has_steamgriddb_key_cmd") return false;
      if (cmd === "list_dedup_exclusions_cmd") return [];
      if (cmd === "default_print_output_dir_cmd") return "C:\\Print";
      return null;
    });

    const onClear = vi.fn().mockResolvedValue({ deletedRows: 16, clearedFiles: 42 });
    render(
      <SettingsView
        settings={BASE_SETTINGS}
        onSettingsSaved={vi.fn()}
        onLibraryChanged={vi.fn()}
        onRefreshMetadata={vi.fn()}
        onClearMetadataCache={onClear}
      />,
    );

    const btnLibrary = screen.getByRole("button", { name: /Library & Metadata/i });
    fireEvent.click(btnLibrary);

    const btn = await screen.findByRole("button", { name: /Clear Cache & Re-match/i });
    fireEvent.click(btn);

    await waitFor(() => expect(onClear).toHaveBeenCalledWith(true));
    expect(
      await screen.findByText(/Cleared 16 metadata record\(s\) and 42 cached artwork file\(s\)/i),
    ).toBeInTheDocument();
  });

  it("persists added archive folders and removes only the setting", async () => {
    const folder = "C:\\Users\\Me\\Nextcloud\\GAMES";
    mockInvoke.mockImplementation(async (cmd: string, args?: { settings?: AppSettings }) => {
      if (cmd === "pick_archive_output_dir_cmd") return folder;
      if (cmd === "inspect_archive_folder_cmd") return { mountPath: folder };
      if (cmd === "save_settings") return args?.settings;
      return null;
    });
    function SettingsHarness() {
      const [settings, setSettings] = useState(BASE_SETTINGS);
      return <ArchiveFoldersSettings settings={settings} onSettingsSaved={setSettings} />;
    }
    render(<SettingsHarness />);
    fireEvent.click(screen.getByRole("button", { name: /Add folder/i }));
    expect(await screen.findByText(folder)).toBeInTheDocument();
    expect(mockInvoke).toHaveBeenCalledWith(
      "save_settings",
      expect.objectContaining({ settings: expect.objectContaining({ archiveFolders: [folder] }) }),
    );
    fireEvent.click(screen.getByRole("button", { name: /^Remove$/i }));
    await waitFor(() => expect(screen.queryByText(folder)).not.toBeInTheDocument());
    expect(mockInvoke).toHaveBeenCalledWith(
      "save_settings",
      expect.objectContaining({ settings: expect.objectContaining({ archiveFolders: [] }) }),
    );
  });
});
