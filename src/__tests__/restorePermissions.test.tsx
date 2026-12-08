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
});
