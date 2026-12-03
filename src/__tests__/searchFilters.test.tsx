import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState, type ComponentProps } from "react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

import { FixMetadataModal } from "../components/FixMetadataModal";
import { LibraryView as ControlledLibraryView } from "../components/LibraryView";
import { DEFAULT_LIBRARY_FILTERS } from "../components/library/types";
import type {
  GroupedGameEntry,
  MetadataSearchCandidate,
  UnifiedGameEntry,
} from "../types/ipc";
import {
  clearFilterTokens,
  insertFilterToken,
  matchesCandidateFilters,
  matchesLibraryGameFilters,
  parseSearchQuery,
  removeFilterToken,
} from "../utils/searchFilters";

function LibraryView(props: Omit<ComponentProps<typeof ControlledLibraryView>, "filters" | "setFilters">) {
  const [filters, setFilters] = useState(DEFAULT_LIBRARY_FILTERS);
  return <ControlledLibraryView {...props} filters={filters} setFilters={setFilters} />;
}

const SONIC_BASE_GAME: UnifiedGameEntry = {
  title: "Sonic06",
  store: "manual",
  storeAppId: "discovered-sonic06-a7657a44",
  buildVersion: "1.0",
  installPath: "C:\\Games\\Sonic06",
  installDirName: "Sonic06",
  executableRelPath: "Sonic06.exe",
  sizeBytes: 2_500_000_000,
  platform: "windows",
  status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
  shelfArchives: [],
  installedGame: {
    title: "Sonic06",
    store: "manual",
    storeAppId: "discovered-sonic06-a7657a44",
    buildVersion: "1.0",
    installPath: "C:\\Games\\Sonic06",
    installDirName: "Sonic06",
    executableRelPath: "Sonic06.exe",
    sizeBytes: 2_500_000_000,
    platform: "windows",
  },
  metadata: null,
  archivalBlockedReason: null,
};

const SONIC_CANDIDATES: MetadataSearchCandidate[] = [
  {
    provider: "lutris",
    providerId: "190927",
    title: "Sonic the Hedgehog",
    releaseYear: "2006",
    developer: "Sonic Team",
    publisher: "SEGA",
    description: null,
    genres: ["Action", "3D Platformer"],
    coverUrl: null,
    previewUrl: null,
    heroUrl: null,
    logoUrl: null,
    extraAssets: [],
    confidence: 1.0,
  },
  {
    provider: "lutris",
    providerId: "153768",
    title: "Sonic the Hedgehog",
    releaseYear: "1991",
    developer: "Sonic Team",
    publisher: "SEGA",
    description: null,
    genres: ["Platformer"],
    coverUrl: null,
    previewUrl: null,
    heroUrl: null,
    logoUrl: null,
    extraAssets: [],
    confidence: 1.0,
  },
  {
    provider: "steam",
    providerId: "71113",
    title: "Sonic the Hedgehog",
    releaseYear: "2004",
    developer: "SEGA",
    publisher: "SEGA",
    description: null,
    genres: ["Action", "Retro"],
    coverUrl: null,
    previewUrl: null,
    heroUrl: null,
    logoUrl: null,
    extraAssets: [],
    confidence: 0.95,
  },
  {
    provider: "lutris",
    providerId: "201606",
    title: "Sonic the Hedgehog",
    releaseYear: "2020",
    developer: "Paramount",
    publisher: "SEGA",
    description: null,
    genres: ["Adventure"],
    coverUrl: null,
    previewUrl: null,
    heroUrl: null,
    logoUrl: null,
    extraAssets: [],
    confidence: 0.92,
  },
];

describe("Search filter parser and matcher", () => {
  it("parses year, tag, provider, store, dev, pub, id, Turkish aliases, and preserves unknown hashes", () => {
    const parsed = parseSearchQuery(
      'Sonic #1 #unknown:keep #yıl:2006 #tür:action,platformer #dev:"Sonic Team" #pub:sega #provider:lutris #store:steam #id:190927 #year:',
    );
    expect(parsed.textQuery).toBe("Sonic #1 #unknown:keep");
    expect(parsed.filters.map((f) => [f.key, f.value])).toEqual([
      ["year", "2006"],
      ["tag", "action,platformer"],
      ["dev", "Sonic Team"],
      ["pub", "sega"],
      ["provider", "lutris"],
      ["store", "steam"],
      ["id", "190927"],
    ]);
  });

  it("supports year ranges, decades, comparisons, and token insert/remove/clear helpers", () => {
    const sonic06 = SONIC_CANDIDATES[0];
    const sonic91 = SONIC_CANDIDATES[1];

    expect(matchesCandidateFilters(sonic06, parseSearchQuery("#year:2000-2009"))).toBe(true);
    expect(matchesCandidateFilters(sonic91, parseSearchQuery("#year:2000-2009"))).toBe(false);
    expect(matchesCandidateFilters(sonic06, parseSearchQuery("#year:>=2005"))).toBe(true);
    expect(matchesCandidateFilters(sonic91, parseSearchQuery("#year:1990s"))).toBe(true);
    expect(matchesCandidateFilters(sonic06, parseSearchQuery("#year:2000s"))).toBe(true);
    expect(matchesCandidateFilters(sonic06, parseSearchQuery('#dev:"Sonic Team" #tag:3d'))).toBe(true);
    expect(matchesCandidateFilters(sonic91, parseSearchQuery('#dev:"Sonic Team" #tag:3d'))).toBe(false);

    const inserted = insertFilterToken("Sonic", "#year:");
    expect(inserted).toBe("Sonic #year:");
    // Does not duplicate trailing empty prefix
    expect(insertFilterToken(inserted, "#year:")).toBe("Sonic #year:");
    // Replaces trailing empty prefix when user picks a different chip
    expect(insertFilterToken(inserted, "#tag:")).toBe("Sonic #tag:");

    const parsedWithFilter = parseSearchQuery("Sonic #year:2006 #tag:action");
    expect(removeFilterToken("Sonic #year:2006 #tag:action", parsedWithFilter.filters[0])).toBe(
      "Sonic #tag:action",
    );
    expect(clearFilterTokens("Sonic #year:2006 #tag:action")).toBe("Sonic");
  });

  it("matches library game entries across metadata year, tags, store, developer, and id", () => {
    const sonicEntry: UnifiedGameEntry = {
      ...SONIC_BASE_GAME,
      title: "Sonic the Hedgehog (2006)",
      store: "steam",
      storeAppId: "190927",
      metadata: {
        gameKey: "steam:190927",
        title: "Sonic the Hedgehog",
        description: null,
        developer: "Sonic Team",
        publisher: "SEGA",
        franchise: "Sonic",
        canonicalId: "steam:190927",
        releaseYear: "2006",
        genres: ["Action", "Platformer"],
        coverPath: null,
        coverAspect: null,
        coverWidth: null,
        coverHeight: null,
        heroPath: null,
        logoPath: null,
        iconPath: null,
        galleryAssets: [],
        source: "steam",
        matchConfidence: 1.0,
        userLocked: false,
        schemaVersion: 5,
        updatedAt: "2026-12-01T00:00:00Z",
      },
    };

    expect(
      matchesLibraryGameFilters(
        [sonicEntry],
        parseSearchQuery('Sonic #year:2006 #tag:platformer #store:steam #dev:"Sonic Team" #id:190927'),
      ),
    ).toBe(true);
    expect(matchesLibraryGameFilters([sonicEntry], parseSearchQuery("Sonic #year:1991"))).toBe(
      false,
    );
  });
});

describe("FixMetadataModal and LibraryView filter UI", () => {
  beforeEach(async () => {
    mockInvoke.mockReset();
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("FixMetadataModal shows discoverable filter chips, syntax guide, live year/tag filtering, and removable pills", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "search_metadata_candidates_cmd") {
        return SONIC_CANDIDATES;
      }
      return null;
    });

    render(
      <FixMetadataModal
        game={SONIC_BASE_GAME}
        onClose={vi.fn()}
        onApplied={vi.fn()}
      />,
    );

    const dialog = await screen.findByRole("dialog", { name: /Fix Metadata Match/i });
    const filterBar = within(dialog).getByTestId("fix-match-filter-bar");

    for (const prefix of ["#year:", "#tag:", "#provider:", "#dev:", "#pub:", "#id:"]) {
      expect(within(filterBar).getByRole("button", { name: prefix })).toBeInTheDocument();
    }

    // All 4 candidates initially visible (including 1991, 2004, 2006, 2020)
    await waitFor(() => {
      expect(within(dialog).getByText("2006 · Sonic Team · 190927")).toBeInTheDocument();
      expect(within(dialog).getByText("1991 · Sonic Team · 153768")).toBeInTheDocument();
      expect(within(dialog).getByText("2020 · Paramount · 201606")).toBeInTheDocument();
    });

    const user = userEvent.setup();
    // Toggle syntax guide
    await user.click(within(filterBar).getByRole("button", { name: /Filter Syntax/i }));
    expect(within(dialog).getByTestId("fix-match-filter-help")).toBeInTheDocument();

    // Click #year: quick-insert chip then type 2006
    await user.click(within(filterBar).getByRole("button", { name: "#year:" }));
    const input = within(dialog).getByPlaceholderText(/Search Steam, Epic, GOG/i) as HTMLInputElement;
    expect(input.value).toBe("Sonic06 #year:");

    fireEvent.change(input, { target: { value: "Sonic06 #year:2006" } });

    // Live filtered down to only the 2006 candidate
    await waitFor(() => {
      expect(within(dialog).getByText("2006 · Sonic Team · 190927")).toBeInTheDocument();
      expect(within(dialog).queryByText("1991 · Sonic Team · 153768")).not.toBeInTheDocument();
      expect(within(dialog).queryByText("2020 · Paramount · 201606")).not.toBeInTheDocument();
    });

    expect(within(dialog).getByText("1 / 4 shown")).toBeInTheDocument();

    // Removing the active pill restores all candidates
    const removePill = within(dialog).getByRole("button", { name: /Remove filter #year:2006/i });
    await user.click(removePill);
    await waitFor(() => {
      expect(within(dialog).getByText("1991 · Sonic Team · 153768")).toBeInTheDocument();
      expect(within(dialog).getByText("2020 · Paramount · 201606")).toBeInTheDocument();
    });

    // Submitting search sends full query with #tag: to backend
    fireEvent.change(input, { target: { value: "Sonic the Hedgehog #tag:3d" } });
    await user.click(within(dialog).getByRole("button", { name: /^Search$/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("search_metadata_candidates_cmd", {
        query: "Sonic the Hedgehog #tag:3d",
        store: "manual",
      });
    });
  });

  it("LibraryView filters games with #year:, #tag:, #dev: and reveals clickable filter guide", async () => {
    const makeGroup = (
      id: string,
      title: string,
      year: string,
      genres: string[],
      developer: string,
    ): GroupedGameEntry => {
      const entry: UnifiedGameEntry = {
        ...SONIC_BASE_GAME,
        title,
        store: "steam",
        storeAppId: id,
        installPath: `C:\\Games\\${id}`,
        installDirName: id,
        installedGame: {
          ...SONIC_BASE_GAME.installedGame!,
          title,
          store: "steam",
          storeAppId: id,
        },
        metadata: {
          gameKey: `steam:${id}`,
          title,
          description: null,
          developer,
          publisher: "SEGA",
          franchise: null,
          canonicalId: `steam:${id}`,
          releaseYear: year,
          genres,
          coverPath: null,
          coverAspect: null,
          coverWidth: null,
          coverHeight: null,
          heroPath: null,
          logoPath: null,
          iconPath: null,
          galleryAssets: [],
          source: "steam",
          matchConfidence: 1.0,
          userLocked: false,
          schemaVersion: 5,
          updatedAt: "2026-12-01T00:00:00Z",
        },
      };
      return {
        groupId: `steam:${id}`,
        primary: entry,
        copies: [entry],
        storeBadges: [
          { store: "steam", gameKey: `steam:${id}`, status: "installed", isPrimary: true },
        ],
        hasInstalledCopy: true,
        hasArchivedCopy: false,
      };
    };

    const g06 = makeGroup("190927", "Sonic the Hedgehog (2006)", "2006", ["Action", "3D Platformer"], "Sonic Team");
    const g91 = makeGroup("71113", "Sonic the Hedgehog (1991)", "1991", ["Platformer"], "Sonic Team");

    render(
      <LibraryView
        groupedGames={[g06, g91]}
        stats={{
          archivedCount: 0,
          totalOriginalBytes: 0,
          totalCompressedBytes: 0,
          totalSavedBytes: 0,
          verifiedOrParityCount: 0,
          healthPct: 100,
        }}
        loading={false}
        soundEnabled={false}
        dynamicAmbientLighting={false}
        metadataSyncing={false}
        linkedAccountsCount={0}
        onOpenAccountsSettings={vi.fn()}
        onRefresh={vi.fn()}
        onSyncMetadata={vi.fn()}
        onArchiveGame={vi.fn()}
        onOpenArchiveDrawer={vi.fn()}
        onFocusGame={vi.fn()}
        onRestoreArchivePath={vi.fn()}
        onPrintBoxArt={vi.fn()}
      />,
    );

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: /Filter Syntax/i }));
    const help = screen.getByTestId("library-filter-help");
    expect(within(help).getByRole("button", { name: "#year:" })).toBeInTheDocument();
    expect(within(help).getByRole("button", { name: "#store:" })).toBeInTheDocument();

    const searchInput = screen.getByPlaceholderText(/Search title, AppID, or #year:/i);
    fireEvent.change(searchInput, { target: { value: "Sonic #year:2006 #tag:3d" } });

    await waitFor(() => {
      expect(screen.getAllByRole("button", { name: /Sonic the Hedgehog \(2006\)/i }).length).toBeGreaterThan(0);
      expect(screen.queryByRole("button", { name: /Sonic the Hedgehog \(1991\)/i })).not.toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /Remove filter #year:2006/i }));
    await user.click(screen.getByRole("button", { name: /Remove filter #tag:3d/i }));
    await waitFor(() => {
      expect(screen.getAllByRole("button", { name: /Sonic the Hedgehog \(1991\)/i }).length).toBeGreaterThan(0);
    });
  });
});
