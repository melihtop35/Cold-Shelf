import { StrictMode } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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

const SAMPLE_UNIFIED_GAMES = [
  {
    title: "Portal 2",
    store: "steam",
    storeAppId: "620",
    buildVersion: "14289103",
    installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
    installDirName: "Portal 2",
    executableRelPath: "portal2.exe",
    sizeBytes: 12_000_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
    shelfArchives: [],
    installedGame: {
      title: "Portal 2",
      store: "steam",
      storeAppId: "620",
      buildVersion: "14289103",
      installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
      installDirName: "Portal 2",
      executableRelPath: "portal2.exe",
      sizeBytes: 12_000_000_000,
      platform: "windows",
    },
    metadata: null,
  },
  {
    title: "10 Second Ninja X",
    store: "amazon",
    storeAppId: "ninja-10s",
    buildVersion: "1.0.2",
    installPath: "C:\\Amazon Games\\Library\\10 Second Ninja X",
    installDirName: "10 Second Ninja X",
    executableRelPath: "Ninja.exe",
    sizeBytes: 250_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "arch-ninja-001",
        store: "amazon",
        storeAppId: "ninja-10s",
        title: "10 Second Ninja X",
        buildVersion: "1.0.2",
        mediaLabel: "USB_8GB",
        shelfId: "SHELF-A1",
        volumeCount: 1,
        originalSizeBytes: 250_000_000,
        compressedSizeBytes: 140_000_000,
        archivePath: "G:\\ColdShelf\\10-second-ninja-x",
        archivedAt: "2026-11-26T12:00:00Z",
      },
    ],
    installedGame: {
      title: "10 Second Ninja X",
      store: "amazon",
      storeAppId: "ninja-10s",
      buildVersion: "1.0.2",
      installPath: "C:\\Amazon Games\\Library\\10 Second Ninja X",
      installDirName: "10 Second Ninja X",
      executableRelPath: "Ninja.exe",
      sizeBytes: 250_000_000,
      platform: "windows",
    },
    metadata: null,
  },
];

function wrapSingletonGroups(entries: typeof SAMPLE_UNIFIED_GAMES) {
  return entries.map((entry) => {
    const key = `${entry.store}:${entry.storeAppId}`;
    const status = entry.status.installed
      ? "installed"
      : entry.status.archivedOnShelf
        ? "archived_on_shelf"
        : "owned_cloud_only";
    return {
      groupId: key,
      primary: entry,
      copies: [entry],
      storeBadges: [{ store: entry.store, gameKey: key, status, isPrimary: true }],
      hasInstalledCopy: entry.status.installed,
      hasArchivedCopy: entry.status.archivedOnShelf,
    };
  });
}

describe("ColdShelf UI User Flows & Tauri IPC Contracts", () => {
  beforeEach(async () => {
    eventHandlers.clear();
    mockInvoke.mockReset();
    mockListen.mockClear();
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};

    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      switch (cmd) {
        case "list_restore_operations_cmd":
          return [];
        case "get_app_info":
          return {
            name: "ColdShelf",
            version: "0.1.0",
            coreVersion: "0.1.0",
            specVersion: "1.2",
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
            tempDir: "C:\\Temp\\coldshelf",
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
          };
        case "save_settings":
          return args.settings;
        case "get_unified_library":
          return SAMPLE_UNIFIED_GAMES;
        case "get_grouped_library_cmd":
          return wrapSingletonGroups(SAMPLE_UNIFIED_GAMES);
        case "list_dedup_exclusions_cmd":
          return [];
        case "unmerge_duplicate_copy_cmd":
          return [String(args.gameKey ?? "")];
        case "reset_dedup_exclusions_cmd":
          return 0;
        case "link_playstation_npsso_cmd":
          return {
            store: "playstation",
            linked: true,
            accountLabel: "PSN-Beta-User",
            lastSyncedAt: "2026-12-02T16:00:00Z",
            ownedCount: 3,
            authMode: "npsso_beta",
            statusNote: "PlayStation (Beta): console catalog only; results may be incomplete and cached titles were retained.",
            syncStatus: "partial",
          };
        case "start_metadata_enrichment_cmd":
          return 2;
        case "get_game_metadata_cmd":
          return null;
        case "read_local_image_data_url_cmd":
          return null;
        case "fetch_game_artwork_cmd":
          return {
            gameTitle: String(args.title ?? ""),
            source: "none",
            coverPath: null,
            gridPath: null,
            heroPath: null,
            logoPath: null,
            notes: [],
          };
        case "get_catalog_stats_cmd":
          return {
            archivedCount: 1,
            totalOriginalBytes: 250_000_000,
            totalCompressedBytes: 140_000_000,
            totalSavedBytes: 110_000_000,
            verifiedOrParityCount: 1,
            healthPct: 100,
          };
        case "list_storage_devices":
          return [
            {
              mountPath: "C:\\",
              label: "System NVMe",
              fileSystem: "NTFS",
              busType: "nvme",
              osDriveType: "fixed",
              isRemovableMedia: false,
              partitionClass: "standard_data",
              freeBytes: 500_000_000_000,
              totalBytes: 1_000_000_000_000,
              eligibility: "blocked_internal_fixed",
              eligibilityReason: "Internal fixed bus",
              manifest: null,
              vault: null,
            },
            {
              mountPath: "E:\\",
              label: "USB-128",
              fileSystem: "exFAT",
              busType: "usb",
              osDriveType: "removable",
              isRemovableMedia: true,
              partitionClass: "standard_data",
              freeBytes: 100_000_000_000,
              totalBytes: 120_000_000_000,
              eligibility: "eligible_removable",
              eligibilityReason: "Removable USB target",
              manifest: null,
              vault: null,
            },
          ];
        case "plan_vault_bundles_cmd":
          return {
            targetMountPath: "E:\\",
            targetLabel: "USB-128",
            availableFreeBytes: 100_000_000_000,
            anchorGameKey: (args.anchorGameKey as string | null) ?? null,
            scenarios: [
              {
                id: "companion-franchise",
                kind: "franchise",
                reasonBadge: "franchise",
                title: "Portal + Ninja Collection",
                description: "Bundles related games into remaining USB drive space.",
                suggestedVaultLabel: "Vault #01 - Collection",
                games: [
                  {
                    game: SAMPLE_UNIFIED_GAMES[0].installedGame!,
                    estimatedBytes: 7_500_000_000,
                    isAnchor: true,
                    affinityTag: "anchor",
                  },
                  {
                    game: SAMPLE_UNIFIED_GAMES[1].installedGame!,
                    estimatedBytes: 150_000_000,
                    isAnchor: false,
                    affinityTag: "indie",
                  },
                ],
                totalEstimatedBytes: 7_650_000_000,
                remainingFreeBytes: 92_350_000_000,
                utilizationPct: 7.7,
              },
            ],
            allFittingCandidates: [],
          };
        case "start_vault_archive_job":
          return { jobId: "vault-job-1" };
        case "inspect_archive_extra_paths_cmd":
          return ((args.paths as string[]) ?? []).map((p) => ({
            path: p,
            fileName: p.split(/[\\/]/).filter(Boolean).pop() ?? p,
            sizeBytes: 1_024_000,
            isDir: false,
            fileCount: 1,
            category: "manual",
          }));
        case "recommend_best_fit_cmd":
          return {
            advisor: {
              originalBytes: 12_000_000_000,
              fileCount: 400,
              estimatedCompressedBytes: 7_500_000_000,
              estimatedRatio: 0.625,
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
            requiredBytesWithMargin: 8_400_000_000,
            recommendedMountPath: "E:\\",
            recommendedLabel: "USB-128",
            fallbackReason: null,
            candidates: [],
          };
        case "inspect_coldshelf_media":
          return {
            spec_version: "1.0",
            archive_id: "arch-ninja-001",
            created_at: "2026-11-26T12:00:00Z",
            created_by: "coldshelf-core/0.1.0",
            game: {
              title: "10 Second Ninja X",
              store: "amazon",
              store_app_id: "ninja-10s",
              build_version: "1.0.2",
              original_install_dir: "10 Second Ninja X",
              platform: "windows",
            },
            archive: {
              original_size_bytes: 250_000_000,
              compressed_size_bytes: 140_000_000,
              file_count: 120,
              compression_algo: "zstd",
              compression_level: 6,
              checksum_algo: "blake3",
              stream_blake3: "a".repeat(64),
              read_only: true,
            },
            volume: {
              index: 1,
              total: 1,
              media_preset: "single_drive",
              chunks: [],
            },
            store_manifest: {
              format: "amazon_sqlite",
              snapshot_files: [],
              metadata: {},
            },
          };
        case "list_archive_extras_cmd":
          return [
            {
              relativePath: ".coldshelf/extras/manual_notes.txt",
              fileName: "manual_notes.txt",
              sizeBytes: 24,
              mimeType: "text/plain; charset=utf-8",
              blake3: "b".repeat(64),
            },
          ];
        case "read_archive_extra_preview_cmd":
          return {
            relativePath: ".coldshelf/extras/manual_notes.txt",
            mimeType: "text/plain; charset=utf-8",
            sizeBytes: 24,
            textContent: "Secret Level Code: UP-DOWN",
            dataUrl: null,
          };
        case "has_steamgriddb_key_cmd":
          return false;
        case "get_oauth_urls":
          return {
            gogAuthUrl: "https://auth.gog.com/",
            epicAuthUrl: "https://www.epicgames.com/id/login",
          };
        case "default_print_output_dir_cmd":
          return "C:\\Users\\Demo\\Documents\\ColdShelf\\PrintStudio";
        case "next_catalog_number_cmd":
          return "#003";
        case "list_saved_print_designs_cmd":
          return [];
        case "generate_qr_matrix_cmd":
          return { side: 5, modules: Array(25).fill(true) };
        case "extract_box_art_palette_cmd":
          return {
            surface: "#090A0D",
            surfaceAlt: "#12151C",
            accent: "#F59E0B",
            textPrimary: "#F3F5F8",
            textMuted: "#9CA3AF",
            badgeBg: "#F59E0B",
            badgeText: "#090A0D",
          };
        case "resolve_single_game_metadata_cmd":
          return {
            gameKey: `${String(args.store)}:${String(args.storeAppId)}`,
            title: String(args.title),
            description: "Hydrated studio description",
            developer: "ColdShelf Test Studio",
            publisher: "ColdShelf Pub",
            franchise: null,
            releaseYear: "2025",
            genres: ["Puzzle"],
            coverPath: null,
            heroPath: null,
            logoPath: null,
            iconPath: null,
            source: "steam_keyless",
            updatedAt: "2026-11-26T15:00:00Z",
          };
        case "export_box_art_pdf_cmd":
          return {
            designId: "design-pdf-1",
            outputPdfPath:
              "C:\\Users\\Demo\\Documents\\ColdShelf\\PrintStudio\\ColdShelf_003_Portal_2_Bluray_A4.pdf",
            template: "bluray_case",
            pageWidthMm: 297,
            pageHeightMm: 210,
            bytesWritten: 24576,
            embeddedCoverImage: false,
            embeddedHeroImage: false,
            embeddedLogoImage: false,
          };
        case "save_print_design_cmd":
          return {
            designId: "design-pdf-1",
            gameKey: "steam:620",
            gameTitle: "Portal 2",
            templateKind: "bluray_case",
            designJson: "{}",
            pdfPath: null,
            previewThumbPath: null,
            createdAt: "2026-11-26T15:00:00Z",
            updatedAt: "2026-11-26T15:00:00Z",
          };
        case "open_path_in_os_cmd":
        case "reveal_path_in_folder_cmd":
        case "start_store_webview_login_cmd":
          return null;
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    cleanup();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("preserves library filters and sorting across tabs while resetting other library content", async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i });
    await user.click(screen.getByRole("button", { name: "On Physical Shelf" }));
    await user.click(screen.getByRole("button", { name: "Amazon Games" }));
    const search = screen.getByPlaceholderText(/Search title, AppID/i);
    await user.type(search, "Ninja #store:amazon");
    await user.click(screen.getByRole("button", { name: "Sort: Title" }));
    await user.click(screen.getByRole("button", { name: "Add Manual Folder" }));
    expect(screen.getByText("Register Local DRM-Free Game Folder")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).not.toBeInTheDocument();

    const nav = screen.getByRole("navigation");
    await user.click(within(nav).getByRole("button", { name: /Physical Shelf/i }));
    await user.click(within(nav).getByRole("button", { name: /Unified Library/i }));

    expect(screen.getByPlaceholderText(/Search title, AppID/i)).toHaveValue("Ninja #store:amazon");
    expect(screen.getByRole("button", { name: "On Physical Shelf" })).toHaveClass("bg-amber-500");
    expect(screen.getByRole("button", { name: "Amazon Games" })).toHaveClass("text-amber-300");
    expect(screen.getByRole("button", { name: "Sort: Size" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Remove filter #store:amazon/i })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /10 Second Ninja X/i }).length).toBeGreaterThan(0);
    expect(screen.queryByText("Register Local DRM-Free Game Folder")).not.toBeInTheDocument();

    await user.clear(screen.getByPlaceholderText(/Search title, AppID/i));
    await user.click(screen.getByRole("button", { name: "All Games" }));
    await user.click(screen.getByRole("button", { name: "All Stores" }));
    expect(screen.getByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).toBeInTheDocument();
  });

  it("coalesces StrictMode library loads and shows progress before the first result", async () => {
    const user = userEvent.setup();
    const baseImpl = mockInvoke.getMockImplementation()!;
    let resolveGroups: ((groups: ReturnType<typeof wrapSingletonGroups>) => void) | undefined;
    mockInvoke.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "get_cached_grouped_library_cmd") {
        return new Promise(() => {
          // Simulate slow SQLite prefetch; full startup refresh must still start immediately.
        });
      }
      if (cmd === "get_grouped_library_cmd") {
        return new Promise((resolve) => {
          resolveGroups = resolve;
        });
      }
      return baseImpl(cmd, args);
    });

    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );

    expect(
      await screen.findByText("Scanning and grouping games. Large libraries may take a little while."),
    ).toBeInTheDocument();
    expect(screen.queryByText("No Matching Games Found")).not.toBeInTheDocument();
    const refreshBtn = screen.getByRole("button", { name: /Refresh/i });
    expect(refreshBtn).toHaveAttribute("aria-busy", "true");
    await waitFor(() => expect(resolveGroups).toBeTypeOf("function"));
    expect(
      mockInvoke.mock.calls.filter(([cmd]) => cmd === "get_grouped_library_cmd"),
    ).toHaveLength(1);

    const completeLoad = resolveGroups;
    if (!completeLoad) throw new Error("Library request was not started");
    await act(async () => completeLoad(wrapSingletonGroups(SAMPLE_UNIFIED_GAMES)));
    expect(
      await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i }),
    ).toBeInTheDocument();

    mockInvoke.mockImplementation(baseImpl);
    await user.click(screen.getByRole("button", { name: /Refresh/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("get_grouped_library_cmd", {
        forceRefresh: true,
      });
    });
  });

  it("shows installed store games before deep discovery finishes", async () => {
    const baseImpl = mockInvoke.getMockImplementation()!;
    let resolveFull: ((groups: ReturnType<typeof wrapSingletonGroups>) => void) | undefined;
    let calls = 0;
    mockInvoke.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "get_grouped_library_cmd") {
        calls += 1;
        if (calls === 1) return new Promise((resolve) => { resolveFull = resolve; });
        return Promise.resolve(wrapSingletonGroups(SAMPLE_UNIFIED_GAMES));
      }
      return baseImpl(cmd, args);
    });
    render(<App />);
    await waitFor(() => expect(resolveFull).toBeTypeOf("function"));
    expect(screen.queryByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).not.toBeInTheDocument();
    await act(async () => {
      eventHandlers.get("coldshelf://installed-scan-partial")?.({ payload: null });
    });
    expect(await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Refresh/i })).toHaveAttribute("aria-busy", "true");
    await act(async () => resolveFull!(wrapSingletonGroups(SAMPLE_UNIFIED_GAMES)));
  });

  it("starts the library scan even if progress subscription is delayed", async () => {
    const listen = mockListen.getMockImplementation()!;
    let resolveSubscription: ((unlisten: () => void) => void) | undefined;
    mockListen.mockImplementation((eventName, callback) => {
      if (eventName === "coldshelf://installed-scan-partial") {
        return new Promise((resolve) => { resolveSubscription = resolve; });
      }
      return listen(eventName, callback);
    });
    const { unmount } = render(<App />);
    expect(await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).toBeInTheDocument();
    unmount();
    const unlisten = vi.fn();
    await act(async () => resolveSubscription!(unlisten));
    expect(unlisten).toHaveBeenCalledOnce();
    mockListen.mockImplementation(listen);
  });

  it("does not replace a completed scan with a late partial result", async () => {
    const baseImpl = mockInvoke.getMockImplementation()!;
    let resolveFull: ((groups: ReturnType<typeof wrapSingletonGroups>) => void) | undefined;
    let resolvePartial: ((groups: ReturnType<typeof wrapSingletonGroups>) => void) | undefined;
    let calls = 0;
    mockInvoke.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "get_grouped_library_cmd") {
        calls += 1;
        return new Promise((resolve) => {
          if (calls === 1) resolveFull = resolve;
          else resolvePartial = resolve;
        });
      }
      return baseImpl(cmd, args);
    });
    render(<App />);
    await waitFor(() => expect(resolveFull).toBeTypeOf("function"));
    act(() => eventHandlers.get("coldshelf://installed-scan-partial")?.({ payload: null }));
    await waitFor(() => expect(resolvePartial).toBeTypeOf("function"));
    await act(async () => resolveFull!(wrapSingletonGroups([SAMPLE_UNIFIED_GAMES[1]])));
    await act(async () => resolvePartial!(wrapSingletonGroups([SAMPLE_UNIFIED_GAMES[0]])));
    expect(screen.queryByRole("button", { name: /Archive to Cold Storage: Portal 2/i })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /10 Second Ninja X/i }).length).toBeGreaterThan(0);
  });

  it("Flow 1: Slide-Over Archive Drawer passes gamePath to recommend_best_fit_cmd, supports Change Game, Back to Library, and Extras", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(
      await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i }),
    );

    const drawer = await screen.findByRole("dialog", { name: /Archive Wizard/i });
    expect(within(drawer).getByText(/compression level is selected automatically/i)).toBeInTheDocument();
    expect(within(drawer).queryByText(/Zstd Compression Level/i)).not.toBeInTheDocument();
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("recommend_best_fit_cmd", {
        gamePath: "C:\\Steam\\steamapps\\common\\Portal 2",
        compressionLevel: 6,
      });
    });

    await user.click(within(drawer).getByRole("button", { name: /Include Extras/i }));
    await user.click(within(drawer).getByRole("button", { name: /Paste Path/i }));
    const extrasInput = await within(drawer).findByPlaceholderText(
      /Enter path to PDF manual, map, folder, or save zip/i,
    );
    await user.type(extrasInput, "C:\\Docs\\manual.pdf");
    await user.click(within(drawer).getByRole("button", { name: /^Add$/i }));
    expect(await within(drawer).findByText("manual.pdf")).toBeInTheDocument();

    await user.click(within(drawer).getByRole("button", { name: /Change Game/i }));
    expect(
      within(drawer).getByText(/Select an installed game from Unified Library first/i),
    ).toBeInTheDocument();

    await user.click(within(drawer).getByRole("button", { name: /Back to Library/i }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Archive Wizard/i })).not.toBeInTheDocument();
    });
    await screen.findByRole("heading", { name: "Unified Games Library" });
  });

  it("Flow 2: Displays Collector Stats telemetry, switches to Physical Shelf tab, flips 3D case, and opens Print Studio", async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByText("Games on Physical Shelf");
    expect(screen.getByText("100%")).toBeInTheDocument();

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Physical Shelf/i }));

    await screen.findByRole("heading", { name: "Physical Shelf" });
    const spine = await screen.findByRole("button", { name: "10 Second Ninja X" });
    await user.click(spine);

    await screen.findByRole("button", { name: /Flip to Back Specs/i });
    await user.click(screen.getByRole("button", { name: /Flip to Back Specs/i }));
    expect(screen.getByRole("button", { name: /Flip to Front Cover/i })).toBeInTheDocument();

    const inspector = screen.getByRole("region", { name: "10 Second Ninja X" });
    await user.click(within(inspector).getByRole("button", { name: /Print Box Art/i }));
    await screen.findByRole("heading", { name: "A4 Print & Box Art Studio" });
  });

  it("Flow 3 & 4: Triggers Cinematic Media Ritual overlay on mount event, opens Slide-Over Restore Drawer, and previews In-Box Extras", async () => {
    const user = userEvent.setup();
    render(<App />);

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://media-mounted")).toBe(true);
    });

    act(() => {
      eventHandlers.get("coldshelf://media-mounted")?.({
        payload: {
          mountPath: "G:\\ColdShelf\\10-second-ninja-x",
          label: "USB_8GB",
          fileSystem: "FAT32",
          busType: "usb",
          osDriveType: "removable",
          isRemovableMedia: true,
          partitionClass: "standard_data",
          freeBytes: 5_000_000_000,
          totalBytes: 8_000_000_000,
          eligibility: "eligible_removable",
          eligibilityReason: "Removable USB drive",
          manifest: {
            archiveId: "arch-ninja-001",
            gameTitle: "10 Second Ninja X",
            store: "amazon",
            buildVersion: "1.0.2",
            volumeIndex: 1,
            totalVolumes: 1,
            originalSizeBytes: 250_000_000,
            compressedSizeBytes: 140_000_000,
          },
          vault: null,
        },
      });
    });

    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Physical Media Detected");
    expect(dialog).toHaveTextContent("10 Second Ninja X");

    await user.click(within(dialog).getByRole("button", { name: /Restore to SSD/i }));
    const restoreDrawer = await screen.findByRole("dialog", { name: /Restore Wizard/i });

    await user.click(within(restoreDrawer).getByRole("button", { name: /Load Manifest/i }));
    await within(restoreDrawer).findByText("Secret Level Code: UP-DOWN");
  });

  it("Flow 5: Persists Dynamic Ambient Lighting and UI Sound Effects toggles and switches language", async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(screen.queryByRole("button", { name: "EN" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "TR" })).not.toBeInTheDocument();

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Settings & Accounts/i }));

    const settingsNav = await screen.findByRole("navigation", { name: /Settings categories/i });
    await user.click(within(settingsNav).getByRole("button", { name: /Appearance & Input/i }));

    const ambientSwitch = await screen.findByRole("switch", {
      name: /Dynamic Ambient Lighting/i,
    });
    expect(ambientSwitch).toBeChecked();
    await user.click(ambientSwitch);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_settings",
        expect.objectContaining({
          settings: expect.objectContaining({
            dynamicAmbientLighting: false,
            uiSoundEffects: true,
          }),
        }),
      );
    });

    await user.click(within(settingsNav).getByRole("button", { name: /^General$/i }));
    const languageSelector = await screen.findByRole("combobox", { name: "Language" });
    expect(languageSelector).toHaveValue("en");
    await user.selectOptions(languageSelector, "tr");
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_settings",
        expect.objectContaining({
          settings: expect.objectContaining({ language: "tr" }),
        }),
      );
    });
    await screen.findByRole("heading", { name: "Ayarlar ve Bağlı Hesaplar" });
  });

  it("Flow 6: Companion Smart Bundle suggestion applies into Multi-Game Vault mode inside Slide-Over Drawer and starts batch archive job", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(
      await screen.findByRole("button", { name: /Archive to Cold Storage: Portal 2/i }),
    );

    const drawer = await screen.findByRole("dialog", { name: /Archive Wizard/i });
    await within(drawer).findByText("Smart Bundle Suggestions");
    expect(within(drawer).getByText("Portal + Ninja Collection")).toBeInTheDocument();

    await user.click(within(drawer).getByRole("button", { name: /Apply Bundle/i }));
    await within(drawer).findByRole("button", { name: /Pack Multi-Game Vault \(2 games\)/i });

    await user.click(
      within(drawer).getByRole("button", { name: /Pack Multi-Game Vault \(2 games\)/i }),
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "start_vault_archive_job",
        expect.objectContaining({
          request: expect.objectContaining({
            vaultLabel: "Vault #01 - Collection",
          }),
        }),
      );
    });
  });

  it("Flow 7: Multi-Game Vault mount event displays Vault games in Ritual overlay and opens Restore Drawer for chosen game", async () => {
    const user = userEvent.setup();
    render(<App />);

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://media-mounted")).toBe(true);
    });

    act(() => {
      eventHandlers.get("coldshelf://media-mounted")?.({
        payload: {
          mountPath: "E:\\",
          label: "USB-128",
          fileSystem: "exFAT",
          busType: "usb",
          osDriveType: "removable",
          isRemovableMedia: true,
          partitionClass: "standard_data",
          freeBytes: 90_000_000_000,
          totalBytes: 120_000_000_000,
          eligibility: "eligible_removable",
          eligibilityReason: "Removable USB drive",
          manifest: null,
          vault: {
            vaultId: "vault-01",
            vaultLabel: "Vault #01 - Collection",
            rootPath: "E:\\ColdShelfVault",
            gameCount: 2,
            totalOriginalBytes: 12_250_000_000,
            totalCompressedBytes: 7_640_000_000,
            games: [
              {
                archiveId: "arch-p2",
                title: "Portal 2",
                store: "steam",
                storeAppId: "620",
                buildVersion: "142",
                relDir: "games/portal-2",
                fullPath: "E:\\ColdShelfVault\\games\\portal-2",
                originalSizeBytes: 12_000_000_000,
                compressedSizeBytes: 7_500_000_000,
                archivedAt: "2026-11-26T12:00:00Z",
              },
              {
                archiveId: "arch-ninja",
                title: "10 Second Ninja X",
                store: "amazon",
                storeAppId: "ninja-10s",
                buildVersion: "1.0.2",
                relDir: "games/10-second-ninja-x",
                fullPath: "E:\\ColdShelfVault\\games\\10-second-ninja-x",
                originalSizeBytes: 250_000_000,
                compressedSizeBytes: 140_000_000,
                archivedAt: "2026-11-26T12:00:00Z",
              },
            ],
          },
        },
      });
    });

    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Multi-Game Vault Detected");
    expect(dialog).toHaveTextContent("Portal 2");
    expect(dialog).toHaveTextContent("10 Second Ninja X");

    await user.click(within(dialog).getByRole("button", { name: /10 Second Ninja X/i }));
    await user.click(within(dialog).getByRole("button", { name: /Restore Selected Game/i }));

    const restoreDrawer = await screen.findByRole("dialog", { name: /Restore Wizard/i });
    const srcInput = within(restoreDrawer).getByPlaceholderText(
      /archive-volume or Disk1\.iso/i,
    );
    expect(srcInput).toHaveValue("E:\\ColdShelfVault\\games\\10-second-ninja-x");
  });

  it("Flow 8: Progressive keyless metadata update enriches Library Hero live and E/Q switches console tabs with HUD footer", async () => {
    render(<App />);

    await waitFor(() => {
      expect(eventHandlers.has("coldshelf://metadata-updated")).toBe(true);
    });

    // Bottom HUD footer should be present
    expect(screen.getByRole("contentinfo", { name: /Console Controls HUD/i })).toBeInTheDocument();

    // Emit live background keyless metadata enrichment for Ninja
    act(() => {
      eventHandlers.get("coldshelf://metadata-updated")?.({
        payload: {
          gameKey: "amazon:ninja-10s",
          completed: 1,
          total: 2,
          metadata: {
            gameKey: "amazon:ninja-10s",
            title: "10 Second Ninja X",
            description: "High-speed action platformer with 10-second blitz stages.",
            developer: "Four Circle Interactive",
            publisher: "Curve Games",
            releaseYear: "2016",
            genres: ["Action", "Indie"],
            coverPath: null,
            heroPath: null,
            logoPath: null,
            iconPath: null,
            source: "steam_keyless",
            updatedAt: "2026-11-26T14:00:00Z",
          },
        },
      });
    });

    await screen.findByText(/High-speed action platformer with 10-second blitz stages\./i);
    expect(screen.getByText(/Four Circle Interactive/)).toBeInTheDocument();

    // Press E key to jump from Library -> Physical Shelf
    act(() => {
      fireEvent.keyDown(window, { key: "e" });
    });
    await screen.findByRole("heading", { name: "Physical Shelf" });
  });

  it("Flow 9: Settings Store Accounts shows uniform Sign in with Store buttons without Amazon-only sync button", async () => {
    const user = userEvent.setup();
    render(<App />);

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Settings & Accounts/i }));

    await user.click(await screen.findByRole("button", { name: /Store Accounts/i }));

    expect(screen.queryByRole("button", { name: /Sync Local Amazon Catalog/i })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: /game pass/i })).toBeNull();

    for (const storeName of [
      "Steam",
      "GOG",
      "Epic Games",
      "Amazon Games",
      "EA Games",
      "Ubisoft Connect",
      "Xbox",
      "PlayStation Store",
    ]) {
      expect(
        await screen.findByRole("button", { name: new RegExp(`Sign in with ${storeName}`, "i") }),
      ).toBeInTheDocument();
    }

    const steamSignIn = await screen.findByRole("button", { name: /Sign in with Steam/i });
    await user.click(steamSignIn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("start_store_webview_login_cmd", {
        store: "steam",
      });
    });

    expect(screen.getByText(/Advanced \/ Manual Token Fallback/i)).toBeInTheDocument();
    expect(screen.getAllByText(/^BETA$/).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/Experimental \(untested without a live PSN account\)/i)).toBeInTheDocument();

    const psnInput = screen.getByPlaceholderText(/NPSSO Token/i);
    await user.type(psnInput, "sample-npsso-beta");
    await user.click(screen.getByRole("button", { name: /Link & Sync PlayStation \(Beta\)/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("link_playstation_npsso_cmd", {
        npsso: "sample-npsso-beta",
      });
    });
    expect(await screen.findByText(/PSN NPSSO \(Beta\)/i)).toBeInTheDocument();
  });

  it("shows Game Pass catalog entries as unverified, not owned games", async () => {
    const baseImpl = mockInvoke.getMockImplementation()!;
    const entry = {
      title: "Catalog Example",
      store: "xbox",
      storeAppId: "9EXAMPLE0001",
      buildVersion: "cloud",
      installPath: null,
      installDirName: null,
      executableRelPath: null,
      sizeBytes: 0,
      platform: "windows",
      status: { installed: false, archivedOnShelf: false, ownedCloudOnly: false },
      gamePassCatalog: true,
      shelfArchives: [],
      installedGame: null,
      metadata: null,
    };
    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "get_unified_library") return [entry];
      if (cmd === "get_grouped_library_cmd") return [{
        groupId: "xbox:9EXAMPLE0001",
        primary: entry,
        copies: [entry],
        storeBadges: [{ store: "xbox", gameKey: "xbox:9EXAMPLE0001", status: "game_pass_catalog", isPrimary: true }],
        hasInstalledCopy: false,
        hasArchivedCopy: false,
      }];
      return baseImpl(cmd, args);
    });

    const user = userEvent.setup();
    render(<App />);
    const card = await screen.findByRole("button", { name: /Catalog Example.*Game Pass catalog/i });
    expect(card).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Not Installed" }));
    await user.click(await screen.findByRole("button", { name: /Catalog Example.*Game Pass catalog/i }));
    expect(await screen.findByText(/membership and access are not verified/i)).toBeInTheDocument();
  });

  it("Flow 9b: Protected WindowsApps Xbox and PlayStation games disable archiving while readable GDK Xbox games remain archivable", async () => {
    const baseImpl = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "get_grouped_library_cmd" || cmd === "get_unified_library") {
        const list = [
          {
            title: "Protected Xbox Title",
            store: "xbox",
            storeAppId: "Microsoft.Protected",
            buildVersion: "1.0.0",
            installPath: "C:\\Program Files\\WindowsApps\\Microsoft.Protected_1.0",
            installDirName: "Microsoft.Protected_1.0",
            executableRelPath: null,
            sizeBytes: 0,
            platform: "windows",
            status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
            shelfArchives: [],
            installedGame: {
              title: "Protected Xbox Title",
              store: "xbox",
              storeAppId: "Microsoft.Protected",
              buildVersion: "1.0.0",
              installPath: "C:\\Program Files\\WindowsApps\\Microsoft.Protected_1.0",
              installDirName: "Microsoft.Protected_1.0",
              executableRelPath: null,
              sizeBytes: 0,
              platform: "windows",
            },
            metadata: null,
            archivalBlockedReason: "protected_xbox_package",
          },
          {
            title: "Halo Infinite",
            store: "xbox",
            storeAppId: "9PP5G1F0C2B6",
            buildVersion: "1.0.0",
            installPath: "C:\\XboxGames\\Halo Infinite",
            installDirName: "Halo Infinite",
            executableRelPath: "Content/Halo.exe",
            sizeBytes: 5_000_000_000,
            platform: "windows",
            status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
            shelfArchives: [],
            installedGame: {
              title: "Halo Infinite",
              store: "xbox",
              storeAppId: "9PP5G1F0C2B6",
              buildVersion: "1.0.0",
              installPath: "C:\\XboxGames\\Halo Infinite",
              installDirName: "Halo Infinite",
              executableRelPath: "Content/Halo.exe",
              sizeBytes: 5_000_000_000,
              platform: "windows",
            },
            metadata: null,
            archivalBlockedReason: null,
          },
          {
            title: "Bloodborne",
            store: "playstation",
            storeAppId: "CUSA00552",
            buildVersion: "1.09",
            installPath: null,
            installDirName: null,
            executableRelPath: null,
            sizeBytes: 0,
            platform: "linux",
            status: { installed: false, archivedOnShelf: false, ownedCloudOnly: true },
            shelfArchives: [],
            installedGame: null,
            metadata: null,
            archivalBlockedReason: "catalog_only_store",
          },
        ];
        return cmd === "get_grouped_library_cmd"
          ? wrapSingletonGroups(list as unknown as typeof SAMPLE_UNIFIED_GAMES)
          : list;
      }
      return baseImpl(cmd, args);
    });

    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { level: 2, name: "Bloodborne" });
    expect(screen.getByRole("button", { name: /Archiving disabled for this store \(Catalog only\)/i })).toBeDisabled();

    // Protected WindowsApps Xbox title cannot be archived directly
    expect(screen.queryByRole("button", { name: /Archive to Cold Storage: Protected Xbox Title/i })).toBeNull();
    await user.click(screen.getByRole("button", { name: /Protected Xbox Title/i }));
    const dialog = await screen.findByRole("dialog", { name: "Protected Xbox Title" });
    expect(within(dialog).getByRole("note")).toHaveTextContent(/Protected WindowsApps \/ OS-Encrypted Package/i);
    expect(within(dialog).queryByRole("button", { name: /Archive to Cold Storage/i })).not.toBeInTheDocument();

    // Readable GDK Xbox title CAN be archived
    expect(
      screen.getByRole("button", { name: /Archive to Cold Storage: Halo Infinite/i }),
    ).toBeEnabled();
  });

  it("Flow 10: Interactive Print Studio exports persistent PDF and exposes Open PDF & Show in Folder actions", async () => {
    const user = userEvent.setup();
    render(<App />);

    const nav = screen.getByRole("navigation", { name: /Primary navigation/i });
    await user.click(within(nav).getByRole("button", { name: /Print Box Art/i }));

    await screen.findByRole("heading", { name: "A4 Print & Box Art Studio" });
    await user.click(await screen.findByRole("button", { name: /3D Folded Case/i }));
    await user.click(screen.getByRole("button", { name: /2D Flat Sheet/i }));

    await user.click(screen.getByRole("button", { name: /Export 300 DPI Vector PDF/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "export_box_art_pdf_cmd",
        expect.anything(),
      );
    });

    const openBtn = await screen.findByRole("button", { name: /Open PDF/i });
    await user.click(openBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("open_path_in_os_cmd", {
        path: "C:\\Users\\Demo\\Documents\\ColdShelf\\PrintStudio\\ColdShelf_003_Portal_2_Bluray_A4.pdf",
      });
    });

    const revealBtn = screen.getByRole("button", { name: /Show in Folder/i });
    await user.click(revealBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("reveal_path_in_folder_cmd", {
        path: "C:\\Users\\Demo\\Documents\\ColdShelf\\PrintStudio\\ColdShelf_003_Portal_2_Bluray_A4.pdf",
      });
    });
  });
});
