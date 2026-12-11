import { act, cleanup, render, screen } from "@testing-library/react";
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

import { MiniProgressBar } from "../components/MiniProgressBar";
import { ArchiveWizard } from "../components/archive-wizard";
import type { GameEntry, StorageDeviceDto } from "../types/ipc";

const GIB = 1024 * 1024 * 1024;

const SAMPLE_GAME: GameEntry = {
  title: "Portal 2",
  store: "steam",
  storeAppId: "620",
  buildVersion: "1.0",
  installPath: "C:\\Games\\Portal 2",
  installDirName: "Portal 2",
  executableRelPath: "portal2.exe",
  sizeBytes: 12 * GIB,
  platform: "windows",
};

const SAMPLE_DEVICE: StorageDeviceDto = {
  mountPath: "F:\\",
  label: "Ventoy",
  fileSystem: "exFAT",
  busType: "usb",
  osDriveType: "removable",
  isRemovableMedia: true,
  partitionClass: "standard_data",
  freeBytes: 100 * GIB,
  totalBytes: 128 * GIB,
  eligibility: "eligible_removable",
  eligibilityReason: "Eligible removable USB",
  manifest: null,
  manifests: [],
  vault: null,
};

describe("MiniProgressBar & dynamic backend task-progress", () => {
  beforeEach(async () => {
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    await i18n.changeLanguage("en");
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
  });

  afterEach(() => {
    cleanup();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("renders determinate progress with percentage and shimmer, and active indeterminate bar when total is unknown", () => {
    const { rerender } = render(
      <MiniProgressBar label="Sizing games" detail="Portal 2" current={3} total={10} />,
    );
    const bar = screen.getByRole("progressbar", { name: "Sizing games" });
    expect(bar).toHaveAttribute("aria-valuenow", "30");
    expect(screen.getByText(/30% \(3\/10\) · Portal 2/)).toBeInTheDocument();
    expect(bar.querySelector(".cold-progress-shimmer")).not.toBeNull();

    rerender(<MiniProgressBar label="Scanning files" detail="128 files scanned" />);
    const indet = screen.getByRole("progressbar", { name: "Scanning files" });
    expect(indet).not.toHaveAttribute("aria-valuenow");
    expect(indet.querySelector(".cold-progress-indeterminate")).not.toBeNull();
    expect(screen.queryByText(/0%/)).not.toBeInTheDocument();
  });

  it("streams live coldshelf://task-progress events in ArchiveWizard while advising and planning vault bundles", async () => {
    let resolveAdvise!: (val: unknown) => void;
    let resolveVaultPlan!: (val: unknown) => void;

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "recommend_best_fit_cmd") {
        return new Promise((res) => {
          resolveAdvise = res;
        });
      }
      if (cmd === "plan_vault_bundles_cmd") {
        return new Promise((res) => {
          resolveVaultPlan = res;
        });
      }
      return Promise.resolve(null);
    });

    render(
      <ArchiveWizard
        games={[SAMPLE_GAME]}
        devices={[SAMPLE_DEVICE]}
        selectedGame={SAMPLE_GAME}
        defaultCompressionLevel={6}
        onSelectGame={() => {}}
        onBackToLibrary={() => {}}
        onArchivedSuccess={() => {}}
      />,
    );

    // Initial fallback indeterminate bar while advising starts
    expect(
      await screen.findByRole("progressbar", {
        name: /Analyzing game files and best-fit media/i,
      }),
    ).toBeInTheDocument();

    // Stream live sampling_compression progress event
    await act(async () => {
      eventHandlers.get("coldshelf://task-progress")?.({
        payload: {
          task: "advise_media",
          stage: "sampling_compression",
          currentItem: "pak01_dir.vpk",
          current: 4,
          total: 10,
          done: false,
        },
      });
    });

    const samplingBar = await screen.findByRole("progressbar", {
      name: /Sampling compression ratio/i,
    });
    expect(samplingBar).toHaveAttribute("aria-valuenow", "40");
    expect(screen.getByText(/40% \(4\/10\) · pak01_dir\.vpk/)).toBeInTheDocument();

    // Finish advising -> now companion vault planning begins
    await act(async () => {
      resolveAdvise({
        advisor: {
          originalBytes: 12 * GIB,
          fileCount: 400,
          estimatedCompressedBytes: 8 * GIB,
          estimatedRatio: 0.67,
          isMostlyIncompressible: false,
          recommendations: [],
        },
        requiredBytesWithMargin: 9 * GIB,
        recommendedMountPath: "F:\\",
        recommendedLabel: "Ventoy",
        fallbackReason: null,
        candidates: [
          {
            volume: SAMPLE_DEVICE,
            fitsSingleMedium: true,
            isRecommendedBestFit: true,
            remainingAfterArchiveBytes: 91 * GIB,
          },
        ],
      });
    });

    // Stream live vault sizing_games event
    await act(async () => {
      eventHandlers.get("coldshelf://task-progress")?.({
        payload: {
          task: "plan_vault",
          stage: "sizing_games",
          currentItem: "Half-Life 2",
          current: 2,
          total: 5,
          done: false,
        },
      });
    });

    const vaultSizingBar = await screen.findByRole("progressbar", {
      name: /Sizing games & vault fit/i,
    });
    expect(vaultSizingBar).toHaveAttribute("aria-valuenow", "40");
    expect(screen.getByText(/40% \(2\/5\) · Half-Life 2/)).toBeInTheDocument();

    await act(async () => {
      resolveVaultPlan({
        targetMountPath: "F:\\",
        targetLabel: "Ventoy",
        availableFreeBytes: 100 * GIB,
        anchorGameKey: "steam:620",
        scenarios: [],
        allFittingCandidates: [],
      });
    });

    expect(
      screen.queryByRole("progressbar", { name: /Sizing games & vault fit/i }),
    ).not.toBeInTheDocument();
  });
});
