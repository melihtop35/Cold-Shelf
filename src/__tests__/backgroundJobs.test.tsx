import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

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

const SAMPLE_GAME = {
  title: "Portal 2",
  store: "steam" as const,
  storeAppId: "620",
  buildVersion: "14289103",
  installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
  installDirName: "Portal 2",
  executableRelPath: "portal2.exe",
  sizeBytes: 12_000_000_000,
  platform: "windows" as const,
};

const SAMPLE_UNIFIED = [
  {
    ...SAMPLE_GAME,
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: SAMPLE_GAME,
    metadata: null,
  },
];

function wrapGroups(entries: typeof SAMPLE_UNIFIED) {
  return entries.map((entry) => ({
    groupId: `${entry.store}:${entry.storeAppId}`,
    primary: entry,
    copies: [entry],
    storeBadges: [
      {
        store: entry.store,
        gameKey: `${entry.store}:${entry.storeAppId}`,
        status: "installed" as const,
        isPrimary: true,
      },
    ],
    hasInstalledCopy: true,
    hasArchivedCopy: false,
  }));
}

function setupAppInvokeMock(extraImpl?: (cmd: string, args?: unknown) => unknown) {
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const custom = extraImpl?.(cmd, args);
    if (custom !== undefined) return custom;
    switch (cmd) {
      case "list_restore_operations_cmd":
        return [];
      case "get_app_info":
        return {
          name: "ColdShelf",
          version: "0.33.0",
          coreVersion: "0.33.0",
          specVersion: "1.0",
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
          storePriorityOrder: ["steam", "gog", "epic", "amazon", "ea", "ubisoft", "xbox", "playstation", "manual"],
          includeXboxGamePass: false,
          runInBackground: true,
        };
      case "get_grouped_library_cmd":
      case "get_cached_grouped_library_cmd":
        return wrapGroups(SAMPLE_UNIFIED);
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
        return [
          {
            mountPath: "E:\\",
            label: "USB_ARCHIVE",
            fileSystem: "exFAT",
            busType: "usb",
            osDriveType: "removable",
            isRemovableMedia: true,
            partitionClass: "standard_data",
            freeBytes: 64_000_000_000,
            totalBytes: 128_000_000_000,
            eligibility: "eligible_removable",
            eligibilityReason: "Eligible external removable storage (Usb)",
            manifest: null,
            vault: null,
          },
        ];
      case "recommend_best_fit_cmd":
        return {
          advisor: {
            originalBytes: 12_000_000_000,
            fileCount: 500,
            estimatedCompressedBytes: 7_000_000_000,
            estimatedRatio: 0.58,
            isMostlyIncompressible: false,
            recommendations: [
              {
                preset: "single_drive",
                label: "USB Drive",
                unitsRequired: 1,
                fitsComfortably: true,
                isOptical: false,
              },
            ],
          },
          requiredBytesWithMargin: 7_350_000_000,
          recommendedMountPath: "E:\\",
          recommendedLabel: "USB_ARCHIVE",
          fallbackReason: null,
          candidates: [
            {
              volume: {
                mountPath: "E:\\",
                label: "USB_ARCHIVE",
                fileSystem: "exFAT",
                busType: "usb",
                osDriveType: "removable",
                isRemovableMedia: true,
                partitionClass: "standard_data",
                freeBytes: 64_000_000_000,
                totalBytes: 128_000_000_000,
                eligibility: "eligible_removable",
                eligibilityReason: "Eligible external removable storage (Usb)",
                manifest: null,
                vault: null,
              },
              fitsSingleMedium: true,
              isRecommendedBestFit: true,
              remainingAfterArchiveBytes: 56_650_000_000,
            },
          ],
        };
      case "plan_vault_bundles_cmd":
        return {
          targetMountPath: "E:\\",
          targetLabel: "USB_ARCHIVE",
          availableFreeBytes: 64_000_000_000,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      case "start_archive_job":
        return { jobId: "arch-job-42" };
      case "start_restore_job":
        return { jobId: "rest-job-77" };
      case "inspect_coldshelf_media":
        return {
          spec_version: "1.0",
          archive_id: "arch-hl2",
          created_at: "2026-12-01T00:00:00Z",
          created_by: "coldshelf-core/0.33.0",
          game: {
            title: "Half-Life 2",
            store: "steam",
            store_app_id: "220",
            build_version: "8942100",
            original_install_dir: "Half-Life 2",
            platform: "windows",
          },
          archive: {
            original_size_bytes: 5_000_000_000,
            compressed_size_bytes: 3_000_000_000,
            file_count: 100,
            compression_algo: "zstd",
            compression_level: 6,
            checksum_algo: "blake3",
            stream_blake3: "0".repeat(64),
            read_only: true,
          },
          volume: { index: 1, total: 1, media_preset: "single_drive", chunks: [] },
          store_manifest: { format: "steam_acf", snapshot_files: [], metadata: {} },
        };
      case "resolve_restore_target_cmd":
        return {
          store: "steam",
          gameFolderName: "Half-Life 2",
          recommendedDir: "C:\\Steam\\steamapps\\common\\Half-Life 2",
          reason: "steam_library",
          candidates: [],
        };
      case "start_metadata_enrichment_cmd":
        return 0;
      case "list_archive_extras_cmd":
        return [];
      default:
        return null;
    }
  });
}

describe("Background archive & restore job visibility", () => {
  beforeEach(async () => {
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: { invoke: mockInvoke },
      configurable: true,
    });
    await i18n.changeLanguage("en");
  });

  afterEach(() => {
    cleanup();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("keeps live archive progress visible in TopConsoleBar and BackgroundJobsDock when drawer is closed and re-opens right to live status", async () => {
    setupAppInvokeMock();
    render(<App />);

    // Open Portal 2 Archive drawer directly from the hero action button
    fireEvent.click(
      await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i }),
    );

    const drawer = await screen.findByRole("dialog", { name: /Archive Wizard/i });
    await within(drawer).findByText(/E:\\ColdShelf\\steam\\portal-2/i);

    // Start archiving
    fireEvent.click(
      within(drawer).getByRole("button", { name: /Start Cold Storage Archive/i }),
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("start_archive_job", expect.anything());
    });

    // Drawer button now offers minimizing to background
    const hideBtn = await within(drawer).findByRole("button", {
      name: /Hide to Background \[Esc\]/i,
    });
    fireEvent.click(hideBtn);

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    // Emit live archive progress while drawer is closed
    await act(async () => {
      eventHandlers.get("coldshelf://archive-progress")?.({
        payload: {
          jobId: "arch-job-42",
          phase: "compressing_archive",
          currentFile: "pak01_dir.vpk",
          bytesProcessed: 450,
          totalBytes: 1000,
          bytesPerSec: 100,
          etaSeconds: 5,
          currentVolume: 1,
          totalVolumes: 1,
        },
      });
    });

    // Both TopConsoleBar pill and BackgroundJobsDock show 45% live status
    expect(screen.getByRole("button", { name: /Archiving 45%/i })).toBeTruthy();
    const dock = screen.getByRole("region", { name: /Background operations/i });
    expect(within(dock).getByText("Portal 2")).toBeTruthy();
    expect(within(dock).getByText("45%")).toBeTruthy();

    // Click dock card -> re-opens Archive drawer showing live 45% progress & Cancel
    fireEvent.click(within(dock).getByRole("button", { name: /Portal 2/i }));
    const reopenedDrawer = await screen.findByRole("dialog");
    expect(within(reopenedDrawer).getByText("45%")).toBeTruthy();
    expect(within(reopenedDrawer).getByText(/pak01_dir\.vpk/i)).toBeTruthy();
    expect(within(reopenedDrawer).getAllByRole("button", { name: /Cancel/i }).length).toBeGreaterThanOrEqual(1);

    // Minimize again and finish the job in the background
    fireEvent.click(
      within(reopenedDrawer).getByRole("button", { name: /Hide to Background \[Esc\]/i }),
    );
    await act(async () => {
      eventHandlers.get("coldshelf://job-finished")?.({
        payload: {
          jobId: "arch-job-42",
          result: {
            archiveId: "arch-p2",
            volumeCount: 1,
            originalSizeBytes: 12_000_000_000,
            compressedSizeBytes: 7_000_000_000,
            streamBlake3: "abcd1234",
            outputPaths: ["E:\\ColdShelf\\portal-2"],
            manifest: { archive: { compression_level: 6 } },
          },
        },
      });
    });

    const dockAfterFinish = screen.getByRole("region", { name: /Background operations/i });
    expect(within(dockAfterFinish).getByText(/Archive Completed/i)).toBeTruthy();

    // Clicking the completed card opens the drawer showing the completion summary
    fireEvent.click(within(dockAfterFinish).getByRole("button", { name: /Portal 2/i }));
    const completedDrawer = await screen.findByRole("dialog");
    expect(
      await within(completedDrawer).findByText(/Archive Completed Successfully/i),
    ).toBeTruthy();
  });

  it("keeps background restore progress visible in dock and header pill and re-opens RestoreWizard on click", async () => {
    setupAppInvokeMock((cmd) => {
      if (cmd === "list_storage_devices") {
        return [
          {
            mountPath: "E:\\",
            label: "HL2_USB",
            fileSystem: "exFAT",
            busType: "usb",
            osDriveType: "removable",
            isRemovableMedia: true,
            partitionClass: "standard_data",
            freeBytes: 10_000_000_000,
            totalBytes: 32_000_000_000,
            eligibility: "eligible_removable",
            eligibilityReason: "Eligible",
            manifest: {
              archiveId: "arch-hl2",
              gameTitle: "Half-Life 2",
              store: "steam",
              buildVersion: "8942100",
              volumeIndex: 1,
              totalVolumes: 1,
              originalSizeBytes: 5_000_000_000,
              compressedSizeBytes: 3_000_000_000,
              archivePath: "E:\\ColdShelf\\hl2",
            },
            vault: null,
          },
        ];
      }
      return undefined;
    });

    render(<App />);

    // Open Media view and click Restore to SSD on the mounted device
    fireEvent.click(await screen.findByRole("button", { name: /Storage & Cold Media/i }));
    fireEvent.click(await screen.findByRole("button", { name: /Restore to SSD/i }));

    const drawer = await screen.findByRole("dialog");
    expect(await within(drawer).findByText("Half-Life 2")).toBeTruthy();

    fireEvent.click(within(drawer).getByRole("checkbox", { name: /I understand existing files may be replaced/i }));
    fireEvent.click(within(drawer).getByRole("button", { name: /Verify & Restore to SSD/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("start_restore_job", expect.anything());
    });

    // Minimize drawer to background
    fireEvent.click(
      await within(drawer).findByRole("button", { name: /Hide to Background \[Esc\]/i }),
    );
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    await act(async () => {
      eventHandlers.get("coldshelf://restore-progress")?.({
        payload: {
          jobId: "rest-job-77",
          phase: "extracting_archive",
          currentFile: "hl2.exe",
          bytesProcessed: 600,
          totalBytes: 1000,
          bytesPerSec: 200,
          etaSeconds: 2,
          currentVolume: 1,
          totalVolumes: 1,
        },
      });
    });

    // Click TopConsoleBar restore pill to reopen RestoreWizard at 60%
    const topBarPill = screen.getByRole("button", { name: /Restoring 60%/i });
    fireEvent.click(topBarPill);

    const reopened = await screen.findByRole("dialog");
    expect(within(reopened).getByText("60%")).toBeTruthy();
    expect(within(reopened).getByText(/hl2\.exe/i)).toBeTruthy();
  });
});
