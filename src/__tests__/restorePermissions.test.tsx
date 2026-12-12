import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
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
  invoke: (cmd: string, args?: unknown) => cmd === "list_restore_operations_cmd" ? Promise.resolve([]) : mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (eventName: string, cb: (event: { payload: unknown }) => void) =>
    mockListen(eventName, cb),
}));

import { App } from "../App";
import { RestoreWizard } from "../components/RestoreWizard";

describe("RestoreWizard Windows permission recovery & elevated relaunch", () => {
  beforeEach(async () => {
    resetGamepadEngineForTests();
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  });

  afterEach(() => {
    cleanup();
    resetGamepadEngineForTests();
    vi.restoreAllMocks();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("shows UAC elevation banner for non-writable Program Files target and triggers relaunch_as_admin_cmd", async () => {
    let finishSaveInspection!: (sets: { source: string; isDirectory: boolean; fileCount: number }[]) => void;
    const saveInspection = new Promise<{ source: string; isDirectory: boolean; fileCount: number }[]>((resolve) => {
      finishSaveInspection = resolve;
    });
    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      switch (cmd) {
        case "inspect_coldshelf_media":
          return {
            spec_version: "1.0",
            archive_id: "arch-child",
            created_at: "2026-12-04T00:00:00Z",
            created_by: "coldshelf-core/0.33.1",
            game: {
              title: "Child of Light",
              store: "ubisoft",
              store_app_id: "609",
              build_version: "1.0",
              executable_rel_path: "ChildOfLight.exe",
              original_install_dir: "Child of Light",
              platform: "windows",
            },
            archive: {
              original_size_bytes: 2_000_000_000,
              compressed_size_bytes: 1_200_000_000,
              file_count: 100,
              compression_algo: "zstd",
              compression_level: 6,
              checksum_algo: "blake3",
              stream_blake3: "0".repeat(64),
              read_only: false,
            },
            volume: {
              index: 1,
              total: 1,
              media_preset: "single_drive",
              chunks: [],
            },
            store_manifest: {
              format: "ubisoft_connect",
              snapshot_files: [],
              metadata: {},
            },
          };
        case "list_archive_extras_cmd":
          return [];
        case "list_save_sets_cmd":
          return saveInspection;
        case "create_original_save_directory_cmd":
          return "C:\\Documents\\Child of Light";
        case "preview_save_restore_cmd":
          return { source: "C:\\Documents\\Child of Light", target: "C:\\Documents\\Child of Light", files: ["slot.sav"], conflicts: [], steamCloudPath: false, token: "verified" };
        case "restore_save_set_cmd":
          return { safetyDirectory: null, restoredFiles: 1 };
        case "resolve_restore_target_cmd":
          return {
            store: "ubisoft",
            gameFolderName: "Child of Light",
            recommendedDir: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Child of Light",
            candidates: [
              {
                libraryRoot: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games",
                suggestedGameDir: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Child of Light",
                source: "ubisoft_registry",
                exists: true,
                freeBytes: 100_000_000_000,
                isRecommended: true,
                requiresElevation: true,
              },
            ],
            reason: "store_library_found",
          };
        case "check_restore_target_writable_cmd":
          return !String(args.destinationDir ?? "").toLowerCase().includes("program files");
        case "relaunch_as_admin_cmd":
          return null;
        case "pick_restore_target_dir_cmd":
          return "D:\\Games";
        default:
          return null;
      }
    });

    render(
      <RestoreWizard
        initialSourcePath={"E:\\ColdShelf\\child-of-light"}
        isElevated={false}
        platform="windows"
      />,
    );

    await waitFor(() => {
      expect(screen.getByText("Admin required")).toBeInTheDocument();
      expect(
        screen.getByText("Administrator permission required for this folder"),
      ).toBeInTheDocument();
    });
    expect(await screen.findByText(/Game restoration does not restore saves/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: /I understand existing files may be replaced/ }));
    expect(screen.getByRole("button", { name: "Verify & Restore to SSD" })).toBeDisabled();
    await act(async () => finishSaveInspection([{ source: "C:\\Documents\\Child of Light", isDirectory: true, fileCount: 1 }]));
    expect(await screen.findByText(/C:\\Documents\\Child of Light/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Verify & Restore to SSD" })).toBeDisabled();
    fireEvent.click(screen.getByRole("radio", { name: /C:\\Documents\\Child of Light/ }));
    fireEvent.click(screen.getByRole("button", { name: "Use original folder (create if missing)" }));
    await screen.findByText("Existing files to replace: 0");
    expect(screen.getByRole("button", { name: "Verify & Restore to SSD" })).toBeDisabled();
    expect(mockInvoke).not.toHaveBeenCalledWith("restore_save_set_cmd", expect.anything());
    fireEvent.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm save restore" }));
    await screen.findByText(/Restored 1 file/);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Verify & Restore to SSD" })).toBeEnabled();
    });
    expect(mockInvoke).toHaveBeenCalledWith("list_save_sets_cmd", {
      path: "E:\\ColdShelf\\child-of-light",
      expectedArchiveId: "arch-child",
    });

    fireEvent.click(screen.getByRole("button", { name: "Restart as Administrator" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("relaunch_as_admin_cmd", {
        restoreSource: "E:\\ColdShelf\\child-of-light",
        restoreDest: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Child of Light",
      });
    });

    // Choosing another writable folder clears the elevation warning and appends game folder name.
    fireEvent.click(screen.getByRole("button", { name: "Choose Another Folder" }));
    await waitFor(() => {
      const targetInput = screen.getByLabelText("Target SSD Destination Folder") as HTMLInputElement;
      expect(targetInput.value).toBe("D:\\Games\\Child of Light");
      expect(
        screen.queryByText("Administrator permission required for this folder"),
      ).not.toBeInTheDocument();
    });
  });

  it("shows recovery controls on Windows os error 5 job error even if pre-check passed", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "check_restore_target_writable_cmd":
          return true;
        case "start_restore_job":
          return { jobId: "job-err-5" };
        default:
          return null;
      }
    });

    render(
      <RestoreWizard
        initialSourcePath=""
        initialTargetDir={"D:\\ProtectedGame"}
        isElevated={false}
        platform="windows"
      />,
    );

    const sourceInput = screen.getByLabelText("Archive Volume 1 Folder or Disk1.iso");
    fireEvent.change(sourceInput, { target: { value: "E:\\ColdShelf\\child-of-light" } });

    fireEvent.click(screen.getByRole("checkbox", { name: /I understand existing files may be replaced/ }));
    fireEvent.click(screen.getByRole("button", { name: "Verify & Restore to SSD" }));
    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://job-error")).toBe(true);
    });

    act(() => {
      eventHandlers.get("coldshelf://job-error")!({
        payload: {
          jobId: "job-err-5",
          error: "I/O error: Erişim engellendi. (os error 5)",
        },
      });
    });

    await waitFor(() => {
      expect(screen.getByText(/os error 5/i)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Restart as Administrator" })).toBeInTheDocument();
    });
  });

  it("restores drawer pre-filled after elevated relaunch via consume_launch_restore_intent_cmd", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.33.1",
            coreVersion: "0.33.1",
            specVersion: "1.0",
            platform: "windows",
            isElevated: true,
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
        case "consume_launch_restore_intent_cmd":
          return {
            sourcePath: "E:\\ColdShelf\\child-of-light",
            destinationDir: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Child of Light",
          };
        case "get_cached_grouped_library_cmd":
        case "get_grouped_library_cmd":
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
        case "start_metadata_enrichment_cmd":
          return 0;
        case "get_native_gamepad_state_cmd":
          return { connectedCount: 0, source: "xinput" };
        case "list_archive_extras_cmd":
          return [];
        case "inspect_coldshelf_media":
          return null;
        default:
          return null;
      }
    });

    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Restore Wizard/i })).toBeInTheDocument();
      const targetInput = screen.getByLabelText("Target SSD Destination Folder") as HTMLInputElement;
      expect(targetInput.value).toBe(
        "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\Child of Light",
      );
      expect(screen.getByText("Admin")).toBeInTheDocument();
    });
  });

  it("ensures every button and clickable option inside RestoreWizard has pointer cursor and hover emphasis", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "inspect_coldshelf_media":
          return {
            spec_version: "1.0",
            archive_id: "arch-hover",
            created_at: "2026-12-08T00:00:00Z",
            created_by: "coldshelf-core/0.56.3",
            game: {
              title: "Portal 2",
              store: "steam",
              store_app_id: "620",
              build_version: "1.0",
              executable_rel_path: "portal2.exe",
              original_install_dir: "Portal 2",
              platform: "windows",
            },
            archive: {
              original_size_bytes: 1_000_000_000,
              compressed_size_bytes: 500_000_000,
              file_count: 50,
              compression_algo: "zstd",
              compression_level: 6,
              checksum_algo: "blake3",
              stream_blake3: "0".repeat(64),
              read_only: false,
            },
            volume: { index: 1, total: 1, media_preset: "single_drive", chunks: [] },
            store_manifest: { format: "steam_acf", snapshot_files: [], metadata: {} },
          };
        case "list_archive_extras_cmd":
          return [
            {
              relativePath: "manual.txt",
              fileName: "manual.txt",
              sizeBytes: 120,
              category: "manual",
              note: null,
            },
            {
              relativePath: "guide.txt",
              fileName: "guide.txt",
              sizeBytes: 240,
              category: "manual",
              note: null,
            },
          ];
        case "read_archive_extra_preview_cmd":
          return { mimeType: "text/plain", textContent: "Manual content", dataUrl: null };
        case "resolve_restore_target_cmd":
          return {
            store: "steam",
            gameFolderName: "Portal 2",
            recommendedDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
            candidates: [
              {
                libraryRoot: "D:\\SteamLibrary\\steamapps\\common",
                suggestedGameDir: "D:\\SteamLibrary\\steamapps\\common\\Portal 2",
                source: "steam_library",
                exists: true,
                freeBytes: 50_000_000_000,
                isRecommended: true,
                requiresElevation: false,
              },
            ],
            reason: "store_library_found",
          };
        case "check_restore_target_writable_cmd":
          return true;
        default:
          return null;
      }
    });

    const { container } = render(
      <RestoreWizard
        initialSourcePath="E:\\ColdShelf\\portal2"
        isElevated={true}
        platform="windows"
      />,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Browse Box Manual & Extras/i })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /D:\\SteamLibrary/i })).toBeInTheDocument();
    });

    const buttons = Array.from(container.querySelectorAll("button"));
    expect(buttons.length).toBeGreaterThanOrEqual(8);
    for (const button of buttons) {
      expect(button.className).toMatch(/\bcursor-pointer\b/);
      expect(button.className).toMatch(/(?:^|\s)(?:enabled:)?hover:/);
      if (button.disabled) {
        expect(button.className).toMatch(/\bdisabled:cursor-not-allowed\b/);
      }
    }

    const toggleInputs = Array.from(
      container.querySelectorAll('input[type="checkbox"], input[type="radio"]'),
    );
    expect(toggleInputs.length).toBeGreaterThanOrEqual(3);
    for (const input of toggleInputs) {
      expect(input.className).toMatch(/\bcursor-pointer\b/);
      const label = input.closest("label");
      expect(label).not.toBeNull();
      expect(label!.className).toMatch(/\bcursor-pointer\b/);
      expect(label!.className).toMatch(/\bhover:/);
    }
  });
});
