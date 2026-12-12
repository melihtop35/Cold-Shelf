import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import type { BestFitRecommendation, GameEntry, StorageDeviceDto, VaultBundlePlan } from "../types/ipc";
import {
  buildBestFitCacheKey,
  buildGamesSignature,
  buildStorageSignature,
  buildVaultPlanCacheKey,
  createArchivePlannerCache,
} from "../utils/archivePlannerCache";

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

const GAME_A: GameEntry = {
  title: "Portal 2",
  store: "steam",
  storeAppId: "620",
  buildVersion: "14289103",
  installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
  installDirName: "Portal 2",
  executableRelPath: "portal2.exe",
  sizeBytes: 12_000_000_000,
  platform: "windows",
};

const GAME_B: GameEntry = {
  title: "Half-Life 2",
  store: "steam",
  storeAppId: "220",
  buildVersion: "8942100",
  installPath: "C:\\Steam\\steamapps\\common\\Half-Life 2",
  installDirName: "Half-Life 2",
  executableRelPath: "hl2.exe",
  sizeBytes: 7_500_000_000,
  platform: "windows",
};

const USB_DEVICE: StorageDeviceDto = {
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
  manifests: [],
  vault: null,
};

function makeBestFitFor(game: GameEntry, device: StorageDeviceDto): BestFitRecommendation {
  const compressed = Math.round(game.sizeBytes * 0.6);
  return {
    advisor: {
      originalBytes: game.sizeBytes,
      fileCount: 300,
      estimatedCompressedBytes: compressed,
      estimatedRatio: 0.6,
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
    requiredBytesWithMargin: compressed + 32 * 1024 * 1024,
    recommendedMountPath: device.mountPath,
    recommendedLabel: device.label,
    fallbackReason: null,
    candidates: [
      {
        volume: device,
        fitsSingleMedium: true,
        isRecommendedBestFit: true,
        remainingAfterArchiveBytes: device.freeBytes - compressed,
      },
    ],
  };
}

function makePlanFor(anchorGameKey: string | null, device: StorageDeviceDto): VaultBundlePlan {
  const anchorGame = anchorGameKey === "steam:220" ? GAME_B : GAME_A;
  const companion = anchorGameKey === "steam:220" ? GAME_A : GAME_B;
  return {
    targetMountPath: device.mountPath,
    targetLabel: device.label,
    availableFreeBytes: device.freeBytes,
    anchorGameKey,
    scenarios: [
      {
        id: `bundle-${anchorGame.storeAppId}`,
        kind: "best_fit",
        reasonBadge: "Best Fit",
        title: `${anchorGame.title} + ${companion.title} Bundle`,
        description: "Paired collection",
        suggestedVaultLabel: `Vault - ${anchorGame.title}`,
        games: [
          {
            game: anchorGame,
            estimatedBytes: Math.round(anchorGame.sizeBytes * 0.6),
            isAnchor: true,
            affinityTag: "Source",
          },
          {
            game: companion,
            estimatedBytes: Math.round(companion.sizeBytes * 0.6),
            isAnchor: false,
            affinityTag: "Valve",
          },
        ],
        totalEstimatedBytes: 11_700_000_000,
        remainingFreeBytes: device.freeBytes - 11_700_000_000,
        utilizationPct: 18,
      },
    ],
    allFittingCandidates: [],
  };
}

describe("ArchivePlannerCache unit behavior", () => {
  it("deduplicates in-flight fetches, honors signatures, evicts LRU, and prevents stale write-back after invalidation", async () => {
    const cache = createArchivePlannerCache(2);
    const storageSig = buildStorageSignature([USB_DEVICE]);
    const gamesSig = buildGamesSignature([GAME_A, GAME_B]);

    const keyA = buildVaultPlanCacheKey({
      targetMountPath: "E:\\",
      anchorGameKey: "steam:620",
      compressionLevel: 6,
      parityRedundancyPct: 10,
      storageSignature: storageSig,
      gamesSignature: gamesSig,
    });
    const keyB = buildVaultPlanCacheKey({
      targetMountPath: "E:\\",
      anchorGameKey: "steam:220",
      compressionLevel: 6,
      parityRedundancyPct: 10,
      storageSignature: storageSig,
      gamesSignature: gamesSig,
    });
    const keyC = buildVaultPlanCacheKey({
      targetMountPath: "E:\\",
      anchorGameKey: null,
      compressionLevel: 6,
      parityRedundancyPct: 10,
      storageSignature: storageSig,
      gamesSignature: gamesSig,
    });

    // In-flight deduplication: two concurrent calls trigger fetcher only once
    let resolveFetch!: (v: VaultBundlePlan) => void;
    const fetcher = vi.fn(
      () =>
        new Promise<VaultBundlePlan>((res) => {
          resolveFetch = res;
        }),
    );

    const p1 = cache.getOrFetchVaultPlan(keyA, fetcher);
    const p2 = cache.getOrFetchVaultPlan(keyA, fetcher);
    expect(fetcher).toHaveBeenCalledTimes(1);
    resolveFetch(makePlanFor("steam:620", USB_DEVICE));
    await Promise.all([p1, p2]);
    expect(cache.getVaultPlan(keyA)).toBeDefined();

    // LRU capacity (2): inserting B and C evicts oldest (A unless touched)
    cache.setVaultPlan(keyB, makePlanFor("steam:220", USB_DEVICE));
    expect(cache.getVaultPlan(keyA)).toBeDefined(); // touch A so B becomes LRU
    cache.setVaultPlan(keyC, makePlanFor(null, USB_DEVICE));
    expect(cache.getVaultPlan(keyA)).toBeDefined();
    expect(cache.getVaultPlan(keyB)).toBeUndefined();

    // Storage signature changes when freeBytes changes
    const tighterUsb = { ...USB_DEVICE, freeBytes: 30_000_000_000 };
    expect(buildStorageSignature([tighterUsb])).not.toBe(storageSig);
    expect(
      buildBestFitCacheKey({ game: GAME_A, compressionLevel: 6, storageSignature: storageSig }),
    ).not.toBe(
      buildBestFitCacheKey({
        game: GAME_A,
        compressionLevel: 6,
        storageSignature: buildStorageSignature([tighterUsb]),
      }),
    );

    // Epoch guard: invalidateAll() prevents an older in-flight promise from writing back
    let resolveStale!: (v: VaultBundlePlan) => void;
    const stalePromise = cache.getOrFetchVaultPlan(
      keyB,
      () =>
        new Promise<VaultBundlePlan>((res) => {
          resolveStale = res;
        }),
    );
    cache.invalidateAll();
    resolveStale(makePlanFor("steam:220", USB_DEVICE));
    await stalePromise;
    expect(cache.getVaultPlan(keyB)).toBeUndefined();
  });
});

describe("ArchiveWizard planner cache integration inside App", () => {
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

  it("reuses cached Smart Bundle & advisor results across drawer open/close, game switches, and language changes, and recalculates on media change", async () => {
    let currentDevice = { ...USB_DEVICE };
    const recommendCalls: string[] = [];
    const planCalls: Array<string | null> = [];

    const unified = [GAME_A, GAME_B].map((g) => ({
      ...g,
      status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
      shelfArchives: [],
      installedGame: g,
      metadata: null,
    }));

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.33.1",
            coreVersion: "0.33.1",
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
          return unified.map((entry) => ({
            groupId: `${entry.store}:${entry.storeAppId}`,
            primary: entry,
            copies: [entry],
            storeBadges: [
              {
                store: entry.store,
                gameKey: `${entry.store}:${entry.storeAppId}`,
                status: "installed",
                isPrimary: true,
              },
            ],
            hasInstalledCopy: true,
            hasArchivedCopy: false,
          }));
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
          return [currentDevice];
        case "recommend_best_fit_cmd": {
          const gamePath = String(args?.gamePath ?? "");
          recommendCalls.push(gamePath);
          const g = gamePath.includes("Half-Life 2") ? GAME_B : GAME_A;
          return makeBestFitFor(g, currentDevice);
        }
        case "plan_vault_bundles_cmd": {
          const anchor = (args?.anchorGameKey as string | null | undefined) ?? null;
          planCalls.push(anchor);
          return makePlanFor(anchor, currentDevice);
        }
        case "start_metadata_enrichment_cmd":
          return 0;
        default:
          return null;
      }
    });

    render(<App />);

    // 1. Open Archive Wizard for Portal 2 -> calculates once
    fireEvent.click(
      await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i }),
    );
    let drawer = await screen.findByRole("dialog", { name: /Archive Wizard/i });
    expect(await within(drawer).findByText("Portal 2 + Half-Life 2 Bundle")).toBeTruthy();
    expect(recommendCalls).toEqual([GAME_A.installPath]);
    expect(planCalls).toEqual(["steam:620"]);

    // 2. Close drawer and reopen for Portal 2 -> 0 extra IPC calls!
    fireEvent.click(within(drawer).getByRole("button", { name: /Close \[Esc\]/i }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    fireEvent.click(screen.getByRole("button", { name: /Archive to Cold Storage: Portal 2/i }));
    drawer = await screen.findByRole("dialog", { name: /Archive Wizard/i });
    expect(await within(drawer).findByText("Portal 2 + Half-Life 2 Bundle")).toBeTruthy();
    expect(recommendCalls).toHaveLength(1);
    expect(planCalls).toHaveLength(1);

    // 3. Switch to Half-Life 2 inside drawer -> calculates Half-Life 2 once
    const gameSelect = within(drawer).getByRole("combobox");
    fireEvent.change(gameSelect, { target: { value: "steam:220" } });
    expect(await within(drawer).findByText("Half-Life 2 + Portal 2 Bundle")).toBeTruthy();
    expect(recommendCalls).toHaveLength(2);
    expect(planCalls).toEqual(["steam:620", "steam:220"]);

    // 4. Switch back to Portal 2 -> uses cached Portal 2 result, 0 extra calls!
    fireEvent.change(gameSelect, { target: { value: "steam:620" } });
    expect(await within(drawer).findByText("Portal 2 + Half-Life 2 Bundle")).toBeTruthy();
    expect(recommendCalls).toHaveLength(2);
    expect(planCalls).toHaveLength(2);

    // 5. Switch UI language EN -> TR -> 0 extra recalculations!
    fireEvent.click(within(drawer).getByRole("button", { name: /Arşiv Sihirbazı|Close \[Esc\]/i }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await act(async () => {
      await i18n.changeLanguage("tr");
    });
    await screen.findByRole("button", { name: /Soğuk Depolamaya Arşivle: Portal 2/i });
    fireEvent.click(screen.getByRole("button", { name: /Soğuk Depolamaya Arşivle: Portal 2/i }));
    drawer = await screen.findByRole("dialog");
    expect(await within(drawer).findByText("Portal 2 + Half-Life 2 Bundle")).toBeTruthy();
    expect(recommendCalls).toHaveLength(2);
    expect(planCalls).toHaveLength(2);

    // 6. Media mounted / capacity change -> invalidates cache and recalculates fresh!
    currentDevice = { ...USB_DEVICE, freeBytes: 40_000_000_000 };
    await act(async () => {
      eventHandlers.get("coldshelf://media-mounted")?.({
        payload: currentDevice,
      });
    });

    await waitFor(() => {
      expect(recommendCalls).toHaveLength(3);
      expect(planCalls).toHaveLength(3);
    });
  });
});
