import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();
const mockListen = vi.fn(async () => () => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => cmd === "discover_save_candidates_cmd"
    ? Promise.resolve({
      candidates: [],
      database: { origin: "bundled", revision: "test", gameCount: 0, updatedAt: null },
      matchedGame: null,
      warnings: ["unmatched_game"],
    })
    : cmd === "list_verified_save_locations_cmd"
      ? Promise.resolve([])
      : mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mockListen(),
}));

import { ArchiveWizard } from "../components/archive-wizard";
import { joinArchiveSubdir } from "../components/archive-wizard/types";
import { ArchiveProgressPanel } from "../components/archive-wizard/ArchiveProgressPanel";
import {
  classifyMediaFeasibility,
  computeEffectiveArchiveSizing,
  computeParityShards,
  estimateParityBytes,
  evaluateSmartParityDefault,
  isTightCapacityMargin,
  maxFittingParityPct,
  PARITY_SLIDER_STOPS,
  parityPctToStopIndex,
  stopIndexToParityPct,
} from "../components/archive-wizard/archiveSizing";
import type { BestFitRecommendation, GameEntry, StorageDeviceDto } from "../types/ipc";

const GIB = 1024 * 1024 * 1024;
const MIB = 1024 * 1024;

const SAMPLE_GAME: GameEntry = {
  title: "WWE 2K25",
  store: "steam",
  storeAppId: "2878960",
  buildVersion: "1.0.4",
  installPath: "C:\\Games\\WWE2K25",
  installDirName: "WWE2K25",
  executableRelPath: "WWE2K25.exe",
  sizeBytes: 105 * GIB,
  platform: "windows",
};

function makeDevice(mountPath: string, label: string, freeBytes: number, totalBytes: number): StorageDeviceDto {
  return {
    mountPath,
    label,
    fileSystem: "exFAT",
    busType: "usb",
    osDriveType: "removable",
    isRemovableMedia: true,
    partitionClass: "standard_data",
    freeBytes,
    totalBytes,
    eligibility: "eligible_removable",
    eligibilityReason: "Eligible removable USB",
    manifest: null,
    manifests: [],
    vault: null,
  };
}

function makeBestFit(compressedBytes: number, freeBytes: number): BestFitRecommendation {
  const margin = Math.max(16 * MIB, Math.floor(compressedBytes / 50));
  const req = compressedBytes + margin;
  const vol = makeDevice("F:\\", "Ventoy", freeBytes, 256 * GIB);
  const fits = freeBytes >= req;
  return {
    advisor: {
      originalBytes: 105 * GIB,
      fileCount: 4120,
      estimatedCompressedBytes: compressedBytes,
      estimatedRatio: compressedBytes / (105 * GIB),
      isMostlyIncompressible: true,
      recommendations: [],
    },
    requiredBytesWithMargin: req,
    recommendedMountPath: fits ? "F:\\" : null,
    recommendedLabel: fits ? "Ventoy" : null,
    fallbackReason: fits ? null : "Too small",
    candidates: [
      {
        volume: vol,
        fitsSingleMedium: fits,
        isRecommendedBestFit: fits,
        remainingAfterArchiveBytes: fits ? freeBytes - req : null,
      },
    ],
  };
}

describe("archiveSizing math & psychological feasibility", () => {
  it("classifies optical disc counts into psychological feasibility tiers", () => {
    expect(classifyMediaFeasibility(false, 1)).toEqual({ tier: "optimal", disabled: false });
    expect(classifyMediaFeasibility(true, 1)).toEqual({ tier: "ideal", disabled: false });
    expect(classifyMediaFeasibility(true, 2)).toEqual({ tier: "ideal", disabled: false });
    expect(classifyMediaFeasibility(true, 3)).toEqual({ tier: "acceptable", disabled: false });
    expect(classifyMediaFeasibility(true, 4)).toEqual({ tier: "acceptable", disabled: false });
    expect(classifyMediaFeasibility(true, 5)).toEqual({ tier: "caution", disabled: false });
    expect(classifyMediaFeasibility(true, 8)).toEqual({ tier: "caution", disabled: false });
    expect(classifyMediaFeasibility(true, 9)).toEqual({ tier: "impractical", disabled: true });
    expect(classifyMediaFeasibility(true, 151)).toEqual({ tier: "impractical", disabled: true });
  });

  it("matches Rust Reed-Solomon shard math and smart parity default thresholds", () => {
    expect(computeParityShards(10)).toBe(2);
    expect(computeParityShards(15)).toBe(3);
    expect(estimateParityBytes(1600, 10)).toBe(200);

    // Tight drive: 100 GiB payload, 114 GiB free -> fits without parity (~102 GiB), does NOT fit with 12.5% parity (~114.8 GiB)
    const tight = makeBestFit(100 * GIB, 114 * GIB);
    const tightDecision = evaluateSmartParityDefault(tight, 0, 10);
    expect(tightDecision.autoEnable).toBe(false);
    expect(tightDecision.reason).toBe("tight_space");

    // Spacious drive: 100 GiB payload, 200 GiB free -> auto-enables parity
    const spacious = makeBestFit(100 * GIB, 200 * GIB);
    const spaciousDecision = evaluateSmartParityDefault(spacious, 0, 10);
    expect(spaciousDecision.autoEnable).toBe(true);
    expect(spaciousDecision.reason).toBe("auto_enabled");

    // Adding 15 GiB of extras to a 46 GiB archive pushes 1x BD-R DL (47500 MiB) to 2x BD-R DL
    const medium = makeBestFit(46 * GIB, 200 * GIB);
    const withoutExtras = computeEffectiveArchiveSizing(medium, 0, false, 10);
    const bd50Before = withoutExtras.recommendations.find((r) => r.preset === "bd50")!;
    expect(bd50Before.unitsRequired).toBe(1);

    const withExtras = computeEffectiveArchiveSizing(medium, 15 * GIB, false, 10);
    const bd50After = withExtras.recommendations.find((r) => r.preset === "bd50")!;
    expect(bd50After.unitsRequired).toBe(2);
  });

  it("maps parity slider stops 1-to-1 to shard counts and finds max fitting parity level", () => {
    expect(PARITY_SLIDER_STOPS).toEqual([10, 15, 25, 30, 35, 40, 50]);
    expect(PARITY_SLIDER_STOPS.map((p) => computeParityShards(p))).toEqual([2, 3, 4, 5, 6, 7, 8]);
    expect(parityPctToStopIndex(10)).toBe(0);
    expect(parityPctToStopIndex(15)).toBe(1);
    expect(stopIndexToParityPct(0)).toBe(10);
    expect(stopIndexToParityPct(1)).toBe(15);

    // 96 GiB compressed + 111 GiB free -> 12.5% (12 GiB + margin ~110.16 GiB) fits, 18.75% (18 GiB + margin ~116.28 GiB) overflows
    expect(maxFittingParityPct(96 * GIB, 0, 111 * GIB)).toBe(10);
    // Tight 100 GiB + 114 GiB free -> none fit
    expect(maxFittingParityPct(100 * GIB, 0, 114 * GIB)).toBeNull();
  });
});

describe("ArchiveWizard redesigned UX", () => {
  beforeEach(async () => {
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    await i18n.changeLanguage("en");
    mockInvoke.mockReset();
    mockListen.mockClear();
  });

  afterEach(() => {
    cleanup();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("uses saved local folders for single-game archives and temporary folders for vault planning", async () => {
    const saved = "C:\\Users\\Me\\Nextcloud\\GAMES";
    const temporary = "C:\\Users\\Me\\Nextcloud\\Other";
    const device = makeDevice("F:\\", "USB", 200 * GIB, 256 * GIB);
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "recommend_best_fit_cmd") return makeBestFit(40 * GIB, 200 * GIB);
      if (cmd === "inspect_archive_folder_cmd") {
        return { ...device, mountPath: args?.path, eligibility: "blocked_internal_fixed" };
      }
      if (cmd === "pick_archive_output_dir_cmd") return temporary;
      if (cmd === "pick_archive_extra_files_cmd") return [{ path: "C:\\saves\\slot.sav", fileName: "slot.sav", sizeBytes: 12, isDir: false, fileCount: 1, category: "file" }];
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: args?.targetMountPath,
          targetLabel: "Local",
          availableFreeBytes: 200 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      if (cmd === "start_archive_job") return { jobId: "job-local" };
      return null;
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[device]}
        archiveFolders={[saved]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );
    await screen.findByRole("button", { name: saved });
    fireEvent.click(screen.getByRole("button", { name: /Multi-Game Vault/i }));
    fireEvent.click(screen.getByRole("button", { name: /Choose a folder for this vault/i }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith(
      "plan_vault_bundles_cmd",
      expect.objectContaining({ targetMountPath: temporary }),
    ));
    fireEvent.click(screen.getByRole("button", { name: /Single Game/i }));
    fireEvent.click(await screen.findByRole("button", { name: saved }));
    fireEvent.click(screen.getByText(`Save files: ${SAMPLE_GAME.title}`));
    fireEvent.click(screen.getByRole("button", { name: "Choose save files" }));
    await screen.findByText("C:\\saves\\slot.sav");
    fireEvent.click(screen.getByRole("button", { name: /Start Cold Storage Archive/i }));
    expect(await screen.findByText(/Confirm each selected game's save paths/i)).toBeInTheDocument();
    expect(mockInvoke).not.toHaveBeenCalledWith("start_archive_job", expect.anything());
    fireEvent.click(screen.getByRole("checkbox", { name: /reviewed these paths/i }));
    fireEvent.click(screen.getByRole("button", { name: /Start Cold Storage Archive/i }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith(
      "start_archive_job",
      expect.objectContaining({
        request: expect.objectContaining({
          outputDir: `${saved}\\steam\\wwe-2k25`,
          preserveMissing: true,
          savePaths: ["C:\\saves\\slot.sav"],
        }),
      }),
    ));
    expect(mockInvoke).not.toHaveBeenCalledWith("save_settings", expect.anything());
  });

  it("blocks a selected local folder when its volume lacks enough space", async () => {
    const folder = "C:\\Nextcloud\\GAMES";
    const usb = makeDevice("F:\\", "USB", 200 * GIB, 256 * GIB);
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "recommend_best_fit_cmd") return makeBestFit(40 * GIB, 200 * GIB);
      if (cmd === "inspect_archive_folder_cmd") {
        return { ...usb, mountPath: folder, freeBytes: 10 * GIB, eligibility: "blocked_internal_fixed" };
      }
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\", targetLabel: "USB", availableFreeBytes: 200 * GIB,
          anchorGameKey: null, scenarios: [], allFittingCandidates: [],
        };
      }
      return null;
    });
    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]} devices={[usb]} archiveFolders={[folder]} selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6} onSelectGame={() => {}} onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );
    await screen.findByText(/Auto-Enabled/i);
    fireEvent.click(await screen.findByRole("button", { name: folder }));
    expect(screen.getByRole("button", { name: /Start Cold Storage Archive/i })).toBeDisabled();
  });

  it("requires confirmation for each vault game's own selected saves", async () => {
      const second = { ...SAMPLE_GAME, title: "Another Game", storeAppId: "123", sizeBytes: GIB };
      const device = makeDevice("F:\\", "USB", 300 * GIB, 400 * GIB);
      let picked = 0;
      mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "recommend_best_fit_cmd") return makeBestFit(40 * GIB, 300 * GIB);
        if (cmd === "plan_vault_bundles_cmd") return {
          targetMountPath: args?.targetMountPath, targetLabel: "USB", availableFreeBytes: 300 * GIB,
          anchorGameKey: null, scenarios: [], allFittingCandidates: [],
        };
        if (cmd === "pick_archive_extra_files_cmd") {
          const path = `C:\\saves\\${++picked}.sav`;
          return [{ path, fileName: `${picked}.sav`, sizeBytes: 12, isDir: false, fileCount: 1, category: "file" }];
        }
        if (cmd === "start_vault_archive_job") return { jobId: "vault-job" };
        return null;
      });
      render(<ArchiveWizard games={[SAMPLE_GAME, second]} devices={[device]} archiveFolders={[]}
        selectedGame={SAMPLE_GAME} defaultCompressionLevel={6} onSelectGame={() => {}}
        onBackToLibrary={() => {}} onArchivedSuccess={() => {}} />);
      fireEvent.click(screen.getByRole("button", { name: /Multi-Game Vault/i }));
      for (const game of [SAMPLE_GAME, second]) {
        const box = screen.getByRole("checkbox", { name: new RegExp(game.title) });
        if (!(box as HTMLInputElement).checked) fireEvent.click(box);
        const summary = await screen.findByText(`Save files: ${game.title}`);
        fireEvent.click(summary);
        const section = within(summary.parentElement!);
        fireEvent.click(section.getByRole("button", { name: "Choose save files" }));
        await section.findByText(`C:\\saves\\${picked}.sav`);
      }
      const first = within(screen.getByText(`Save files: ${SAMPLE_GAME.title}`).parentElement!);
      const last = within(screen.getByText(`Save files: ${second.title}`).parentElement!);
      fireEvent.click(first.getByRole("checkbox"));
      fireEvent.click(screen.getByRole("button", { name: /Pack Multi-Game Vault/i }));
      expect(await screen.findByText(/Confirm each selected game's save paths/i)).toBeInTheDocument();
      expect(mockInvoke).not.toHaveBeenCalledWith("start_vault_archive_job", expect.anything());
      fireEvent.click(last.getByRole("checkbox"));
      fireEvent.click(screen.getByRole("button", { name: /Pack Multi-Game Vault/i }));
      await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("start_vault_archive_job", expect.objectContaining({
        request: expect.objectContaining({ savePaths: { "steam:2878960": ["C:\\saves\\1.sav"], "steam:123": ["C:\\saves\\2.sav"] } }),
      })));
  });

  it("enforces psychological tiers, hides optical preset by default, handles tight-space parity, and recalculates extras live", async () => {
    const tightBestFit = makeBestFit(100 * GIB, 114 * GIB);
    const startRequests: unknown[] = [];

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "recommend_best_fit_cmd":
          return tightBestFit;
        case "plan_vault_bundles_cmd":
          return {
            targetMountPath: "F:\\",
            targetLabel: "Ventoy",
            availableFreeBytes: 114 * GIB,
            anchorGameKey: null,
            scenarios: [],
            allFittingCandidates: [],
          };
        case "pick_archive_output_dir_cmd":
          return "F:\\CustomArchives\\WWE2K25";
        case "pick_archive_extra_files_cmd":
          return [
            {
              path: "C:\\Docs\\manual.pdf",
              fileName: "manual.pdf",
              sizeBytes: 5 * GIB,
              isDir: false,
              fileCount: 1,
              category: "manual",
            },
          ];
        case "pick_archive_extra_folder_cmd":
          return {
            path: "C:\\Saves\\Profile1",
            fileName: "Profile1",
            sizeBytes: 3 * GIB,
            isDir: true,
            fileCount: 12,
            category: "folder",
          };
        case "start_archive_job":
          startRequests.push(args?.request);
          return { jobId: "job-123" };
        default:
          return null;
      }
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[makeDevice("F:\\", "Ventoy", 114 * GIB, 256 * GIB)]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    // Wait for advisor & smart parity tight-space evaluation
    await screen.findByText(/Tight Space — Off/i);
    expect(screen.getByTestId("estimated-total-size")).toBeInTheDocument();

    // Requirement 2: Media Capacity Preset dropdown is hidden in default Removable Drive mode
    expect(screen.queryByLabelText(/Media Capacity Preset/i)).not.toBeInTheDocument();

    // Requirement 1: Impractical discs (23x DVD-R, 151x CD-R) are rendered disabled
    const dvdBtn = screen.getByRole("button", { name: /24x DVD-R/i });
    const cdBtn = screen.getByRole("button", { name: /CD-R \(700 MB\)/i });
    expect(dvdBtn).toBeDisabled();
    expect(cdBtn).toBeDisabled();

    // Clicking disabled button does not open optical ISO preset
    fireEvent.click(dvdBtn);
    expect(screen.queryByLabelText(/Media Capacity Preset/i)).not.toBeInTheDocument();

    // Requirement 3: Destination folder "Change" button works outside Advanced
    expect(screen.getByText("F:\\ColdShelf\\steam\\wwe-2k25")).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /^Change$/i }));
    });
    expect(await screen.findByText("F:\\CustomArchives\\WWE2K25")).toBeInTheDocument();

    // Requirement 4: Toggling Bit-Rot Recovery Protection on updates total size & shows overflow warning
    const parityCheckbox = screen.getByRole("checkbox", { name: /Bit-Rot Recovery Protection/i });
    expect(parityCheckbox).not.toBeChecked();
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("100 GiB");

    fireEvent.click(parityCheckbox);
    expect(parityCheckbox).toBeChecked();
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("113 GiB");
    expect(screen.getByText(/causes the archive to overflow the selected drive/i)).toBeInTheDocument();
    expect(screen.getByText(/Cannot start archive/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Start Cold Storage Archive/i })).toBeDisabled();

    // Turn parity back off -> start button re-enables
    fireEvent.click(parityCheckbox);
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("100 GiB");
    expect(screen.getByRole("button", { name: /Start Cold Storage Archive/i })).toBeEnabled();

    // Requirement 5: Expand Extras, add file + folder, verify live size recalculation
    fireEvent.click(screen.getByRole("button", { name: /Include Extras/i }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Choose Files/i }));
    });
    expect(await screen.findByText("manual.pdf")).toBeInTheDocument();
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("105 GiB");

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Add Folder/i }));
    });
    expect(await screen.findByText("Profile1")).toBeInTheDocument();
    expect(screen.getByText(/12 files/i)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Note for Profile1"), { target: { value: "Copy to Documents" } });
    fireEvent.change(screen.getByLabelText("Note for manual.pdf"), { target: { value: "Original manual" } });
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("108 GiB");

    // Requirement 1 & 2: Clicking acceptable 3x BD-R DL selects ISO mode & reveals optical presets
    const bd50Btn = screen.getByRole("button", { name: /BD-R DL \(50 GB\)/i });
    expect(bd50Btn).toBeEnabled();
    fireEvent.click(bd50Btn);
    const presetSelect = await screen.findByLabelText(/Media Capacity Preset/i);
    expect((presetSelect as HTMLSelectElement).value).toBe("bd50");

    // Switching back to Removable Drive resets preset to single_drive & hides preset dropdown
    fireEvent.click(screen.getByRole("button", { name: /Removable Drive \(tar\.zst chunks\)/i }));
    expect(screen.queryByLabelText(/Media Capacity Preset/i)).not.toBeInTheDocument();

    // Submit archive job and verify payload
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Start Cold Storage Archive/i }));
    });
    await waitFor(() => expect(startRequests).toHaveLength(1));
    expect(startRequests[0]).toMatchObject({
      outputDir: "F:\\CustomArchives\\WWE2K25",
      mediaPreset: "single_drive",
      emitIso: false,
      extraFiles: ["C:\\Docs\\manual.pdf", "C:\\Saves\\Profile1"],
      extraNotes: { "C:\\Docs\\manual.pdf": "Original manual", "C:\\Saves\\Profile1": "Copy to Documents" },
    });
  });

  it("auto-enables Bit-Rot Recovery Protection when drive has enough free space", async () => {
    const spaciousBestFit = makeBestFit(40 * GIB, 200 * GIB);
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "recommend_best_fit_cmd") return spaciousBestFit;
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\",
          targetLabel: "Ventoy",
          availableFreeBytes: 200 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      return null;
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[makeDevice("F:\\", "Ventoy", 200 * GIB, 256 * GIB)]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    await screen.findByText(/Auto-Enabled/i);
    const parityCheckbox = screen.getByRole("checkbox", { name: /Bit-Rot Recovery Protection/i });
    expect(parityCheckbox).toBeChecked();
    // 40 GiB + 12.5% (5 GiB) = 45 GiB
    expect(screen.getByTestId("estimated-total-size").textContent).toBe("45.00 GiB");
    expect(screen.getByText(/Recovers up to 2 corrupted shards out of 16/i)).toBeInTheDocument();

    // Verify Smart Bundle Suggestions initially receive parityRedundancyPct: 10
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("plan_vault_bundles_cmd", {
        targetMountPath: "F:\\",
        anchorGameKey: "steam:2878960",
        compressionLevel: 6,
        parityRedundancyPct: 10,
      });
    });

    // Unchecking parity re-plans Smart Bundle Suggestions without parity
    fireEvent.click(parityCheckbox);
    expect(parityCheckbox).not.toBeChecked();
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("plan_vault_bundles_cmd", {
        targetMountPath: "F:\\",
        anchorGameKey: "steam:2878960",
        compressionLevel: 6,
        parityRedundancyPct: null,
      });
    });
  });

  it("turns slider red and hard-blocks archiving when increasing parity overflows the selected drive", async () => {
    const wweBestFit = makeBestFit(96 * GIB, 111 * GIB);
    const startRequests: unknown[] = [];

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "recommend_best_fit_cmd") return wweBestFit;
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\",
          targetLabel: "Ventoy",
          availableFreeBytes: 111 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      if (cmd === "start_archive_job") {
        startRequests.push(args?.request);
        return { jobId: "job-wwe" };
      }
      return null;
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[makeDevice("F:\\", "Ventoy", 111 * GIB, 256 * GIB)]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    await screen.findByText(/Auto-Enabled/i);
    const slider = screen.getByRole("slider");
    const startBtn = screen.getByRole("button", { name: /Start Cold Storage Archive/i });

    // 12.5% (index 0) fits -> green slider & enabled start button
    expect(slider).toHaveAttribute("data-overflow", "false");
    expect(slider.className).toContain("accent-emerald-500");
    expect(startBtn).toBeEnabled();

    // Drag up to 18.75% (index 1) -> overflows -> red slider, safe max hint, disabled start button
    fireEvent.change(slider, { target: { value: "1" } });
    expect(slider).toHaveAttribute("data-overflow", "true");
    expect(slider.className).toContain("accent-rose-500");
    expect(screen.getByText(/Highest fitting level for this drive: \+12\.5%/i)).toBeInTheDocument();
    expect(startBtn).toBeDisabled();

    // Even direct form submit is blocked when overflowing
    const form = startBtn.closest("form");
    expect(form).not.toBeNull();
    fireEvent.submit(form!);
    expect(startRequests).toHaveLength(0);

    // Dragging back down to 12.5% (index 0) turns slider green and re-enables start
    fireEvent.change(slider, { target: { value: "0" } });
    expect(slider).toHaveAttribute("data-overflow", "false");
    expect(slider.className).toContain("accent-emerald-500");
    expect(startBtn).toBeEnabled();
  });

  it("renders archive ETA dynamically in hours, minutes, and seconds instead of raw seconds", async () => {
    await i18n.changeLanguage("tr");
    render(
      <ArchiveProgressPanel
        activeJobId="job-1"
        progress={{
          jobId: "job-1",
          phase: "archiving",
          currentFile: "bakedfile01.cak",
          bytesProcessed: 1024 * 1024 * 1024,
          totalBytes: 102 * 1024 * 1024 * 1024,
          bytesPerSec: 10 * 1024 * 1024,
          etaSeconds: 9747,
          currentVolume: 1,
          totalVolumes: 1,
        }}
        error={null}
        singleResult={null}
        vaultResult={null}
      />,
    );

    expect(screen.getByText(/Kalan 2 sa 42 dk 27 sn/)).toBeInTheDocument();
    expect(screen.queryByText(/9747sn/)).not.toBeInTheDocument();
  });

  it("refreshes connected drives inside the wizard and immediately updates fit and start eligibility", async () => {
    const initialTightBestFit = makeBestFit(100 * GIB, 80 * GIB);
    const updatedDevices = [makeDevice("F:\\", "Ventoy", 150 * GIB, 256 * GIB)];

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "recommend_best_fit_cmd") return initialTightBestFit;
      if (cmd === "list_storage_devices") return updatedDevices;
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\",
          targetLabel: "Ventoy",
          availableFreeBytes: 150 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      return null;
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[makeDevice("F:\\", "Ventoy", 80 * GIB, 256 * GIB)]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    await screen.findByText(/Not enough free space/i);
    const startBtn = screen.getByRole("button", { name: /Start Cold Storage Archive/i });
    expect(startBtn).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent(/Cannot start archive/i);

    const refreshDrivesBtn = screen.getByRole("button", { name: /Refresh Drives/i });
    fireEvent.click(refreshDrivesBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("list_storage_devices", undefined);
    });
    await waitFor(() => {
      expect(startBtn).toBeEnabled();
    });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByText(/Fits \(/i)).toBeInTheDocument();
  });

  it("warns on tight free-space margin after parity and renders live generating_parity progress", async () => {
    // 100 GiB compressed + 12.5 GiB parity = 112.5 GiB; margin = 2.25 GiB -> req ~114.75 GiB.
    // Free = 115.5 GiB -> fits, remaining ~0.75 GiB < 5% comfortable headroom (~5.6 GiB) -> tight margin warning.
    expect(isTightCapacityMargin(115.5 * GIB, 114.75 * GIB, 112.5 * GIB)).toBe(true);
    expect(isTightCapacityMargin(125 * GIB, 114.75 * GIB, 112.5 * GIB)).toBe(false);

    const tightFit = makeBestFit(100 * GIB, 115.5 * GIB);
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "recommend_best_fit_cmd") return tightFit;
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\",
          targetLabel: "Ventoy",
          availableFreeBytes: 115.5 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      return null;
    });

    const { rerender } = render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[makeDevice("F:\\", "Ventoy", 115.5 * GIB, 256 * GIB)]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    const parityCheckbox = await screen.findByRole("checkbox");
    fireEvent.click(parityCheckbox);

    await waitFor(() => {
      expect(screen.getByRole("status")).toHaveTextContent(/Critical free-space margin/i);
    });
    expect(screen.getByRole("button", { name: /Start Cold Storage Archive/i })).toBeEnabled();

    rerender(
      <ArchiveProgressPanel
        activeJobId="job-parity"
        progress={{
          jobId: "job-parity",
          phase: "generating_parity",
          currentFile: "RS 16+2",
          bytesProcessed: 50 * GIB,
          totalBytes: 112.5 * GIB,
          bytesPerSec: 120 * MIB,
          etaSeconds: 533,
          currentVolume: 1,
          totalVolumes: 1,
        }}
        error={null}
        singleResult={null}
        vaultResult={null}
      />,
    );

    expect(screen.getByText(/Generating recovery parity shards/i)).toBeInTheDocument();
    expect(screen.getByText(/RS 16\+2/)).toBeInTheDocument();
    expect(screen.getByText(/44%/)).toBeInTheDocument();
  });

  it("separates archive paths by store and adopts backend collision suggestions across copies", async () => {
    expect(joinArchiveSubdir("E:\\", "10 Second Ninja X", "steam")).toBe(
      "E:\\ColdShelf\\steam\\10-second-ninja-x",
    );
    expect(joinArchiveSubdir("E:\\", "10 Second Ninja X", "amazon")).toBe(
      "E:\\ColdShelf\\amazon\\10-second-ninja-x",
    );
    expect(joinArchiveSubdir("C:\\Nextcloud\\GAMES", "10 Second Ninja X", "amazon", false)).toBe(
      "C:\\Nextcloud\\GAMES\\amazon\\10-second-ninja-x",
    );
    expect(joinArchiveSubdir("E:\\ColdShelf", "10 Second Ninja X", "steam", true)).toBe(
      "E:\\ColdShelf\\steam\\10-second-ninja-x",
    );

    const amazonCopy: GameEntry = {
      ...SAMPLE_GAME,
      title: "10 Second Ninja X",
      store: "amazon",
      storeAppId: "amzn1.adg.product.a8748d85",
      installPath: "C:\\Amazon\\10 Second Ninja X",
      installDirName: "10 Second Ninja X",
      sizeBytes: 405 * MIB,
    };
    const steamCopy: GameEntry = {
      ...SAMPLE_GAME,
      title: "10 Second Ninja X",
      store: "steam",
      storeAppId: "435790",
      installPath: "C:\\Steam\\10 Second Ninja X",
      installDirName: "10 Second Ninja X",
      sizeBytes: 405 * MIB,
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "recommend_best_fit_cmd") return makeBestFit(350 * MIB, 200 * GIB);
      if (cmd === "plan_vault_bundles_cmd") {
        return {
          targetMountPath: "F:\\",
          targetLabel: "Ventoy",
          availableFreeBytes: 200 * GIB,
          anchorGameKey: null,
          scenarios: [],
          allFittingCandidates: [],
        };
      }
      if (cmd === "suggest_archive_output_dir_cmd") {
        const req = args as { store: string; storeAppId: string } | undefined;
        if (req?.store === "steam") {
          return `F:\\ColdShelf\\steam\\10-second-ninja-x-${req.storeAppId}`;
        }
        return "F:\\ColdShelf\\amazon\\10-second-ninja-x";
      }
      return null;
    });

    const { rerender } = render(
      <ArchiveWizard
        games={[steamCopy, amazonCopy]}
        devices={[makeDevice("F:\\", "Ventoy", 200 * GIB, 256 * GIB)]}
        selectedGame={steamCopy}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    expect(
      await screen.findByText("F:\\ColdShelf\\steam\\10-second-ninja-x-435790"),
    ).toBeInTheDocument();

    rerender(
      <ArchiveWizard
        games={[steamCopy, amazonCopy]}
        devices={[makeDevice("F:\\", "Ventoy", 200 * GIB, 256 * GIB)]}
        selectedGame={amazonCopy}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    expect(
      await screen.findByText("F:\\ColdShelf\\amazon\\10-second-ninja-x"),
    ).toBeInTheDocument();
  });
});
