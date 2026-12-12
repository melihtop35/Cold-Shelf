import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createElement } from "react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { GameRichMetadata, GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";
import {
  mergeGroupedLibraryDiff,
  patchGroupedMetadataDiff,
} from "../utils/libraryDiff";
import { matchesLibraryGameFilters, parseSearchQuery } from "../utils/searchFilters";
import { BulkPersonalEditor } from "../components/library/BulkPersonalEditor";
import { ConsoleGamesView } from "../components/console/ConsoleGamesView";
import { DEFAULT_LIBRARY_FILTERS } from "../components/library/types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => null),
}));

function makeEntry(id: string, title: string, installed = false): UnifiedGameEntry {
  return {
    title,
    store: "steam",
    storeAppId: id,
    buildVersion: "1.0",
    installPath: installed ? `/games/${id}` : null,
    installDirName: null,
    executableRelPath: null,
    sizeBytes: installed ? 1024 : 0,
    platform: "windows",
    status: {
      installed,
      archivedOnShelf: false,
      ownedCloudOnly: !installed,
    },
    shelfArchives: [],
    installedGame: null,
    metadata: null,
  };
}

function makeGroup(id: string, title: string, installed = false): GroupedGameEntry {
  const copy = makeEntry(id, title, installed);
  return {
    groupId: `group-${id}`,
    primary: copy,
    copies: [copy],
    storeBadges: [
      {
        store: copy.store,
        gameKey: `steam:${id}`,
        status: installed ? "installed" : "owned_cloud_only",
        isPrimary: true,
      },
    ],
    hasInstalledCopy: installed,
    hasArchivedCopy: false,
  };
}

describe("Library diff utilities", () => {
  it("preserves referential identity for unchanged rows during library refreshes", () => {
    const initial = [makeGroup("100", "Game One"), makeGroup("200", "Game Two")];
    const identicalClone = [makeGroup("100", "Game One"), makeGroup("200", "Game Two")];
    expect(mergeGroupedLibraryDiff(initial, identicalClone)).toBe(initial);

    const partiallyUpdated = [makeGroup("100", "Game One"), makeGroup("200", "Game Two", true)];
    const merged = mergeGroupedLibraryDiff(initial, partiallyUpdated);
    expect(merged).not.toBe(initial);
    expect(merged[0]).toBe(initial[0]);
    expect(merged[1]).not.toBe(initial[1]);
    expect(merged[1].hasInstalledCopy).toBe(true);
  });

  it("patches only groups whose metadata changed", () => {
    const initial = [makeGroup("100", "Game One"), makeGroup("200", "Game Two")];
    const meta: GameRichMetadata = {
      gameKey: "steam:200",
      title: "Game Two",
      description: "Updated",
      developer: null,
      publisher: null,
      releaseYear: "2024",
      genres: [],
      coverPath: "/cache/cover-200.jpg",
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "steam",
      userLocked: false,
      schemaVersion: 1,
      updatedAt: "2026-01-01T00:00:00Z",
    };

    const patched = patchGroupedMetadataDiff(initial, new Map([["steam:200", meta]]));
    expect(patched[0]).toBe(initial[0]);
    expect(patched[1]).not.toBe(initial[1]);
    expect(patched[1].primary.metadata?.coverPath).toBe("/cache/cover-200.jpg");
  });

  it("handles 2,500-game dataset diff, metadata patching, and search filtering cleanly", () => {
    const large: GroupedGameEntry[] = Array.from({ length: 2500 }, (_, i) =>
      makeGroup(String(i + 1), `Benchmark Game #${i + 1}`, i % 3 === 0),
    );
    const clone = large.map((group) => ({ ...group }));
    const merged = mergeGroupedLibraryDiff(large, clone);
    expect(merged).toHaveLength(2500);
    expect(merged[0]).toBe(large[0]);

    const patchMap = new Map<string, GameRichMetadata>([
      [
        "steam:2499",
        {
          gameKey: "steam:2499",
          title: "Benchmark Game #2499",
          description: "Patched",
          developer: null,
          publisher: null,
          releaseYear: "2025",
          genres: ["RPG"],
          coverPath: "/cache/2499.jpg",
          heroPath: null,
          logoPath: null,
          iconPath: null,
          galleryAssets: [],
          source: "steam",
          userLocked: false,
          schemaVersion: 3,
          updatedAt: "2026-12-12T00:00:00Z",
        },
      ],
    ]);
    const patched = patchGroupedMetadataDiff(large, patchMap);
    expect(patched[0]).toBe(large[0]);
    expect(patched[2498].primary.metadata?.coverPath).toBe("/cache/2499.jpg");

    const parsed = parseSearchQuery("Benchmark Game #2499 #year:2025");
    const matched = patched.filter((g) =>
      matchesLibraryGameFilters(g.copies, parsed, g.primary.title, g),
    );
    expect(matched.some((g) => g.groupId === "group-2499")).toBe(true);
  });

  it("progressively windows ConsoleGamesView grid tiles and BulkPersonalEditor rows for large libraries", () => {
    const groups150: GroupedGameEntry[] = Array.from({ length: 150 }, (_, i) =>
      makeGroup(String(i + 1), `Windowed Title ${String(i + 1).padStart(3, "0")}`, true),
    );

    const { container } = render(
      createElement(ConsoleGamesView, {
        groupedGames: groups150,
        filters: DEFAULT_LIBRARY_FILTERS,
        setFilters: vi.fn(),
        viewMode: "grid",
        onChangeViewMode: vi.fn(),
        dynamicAmbientLighting: false,
        loading: false,
        gamepadEnabled: false,
        onFocusGame: vi.fn(),
        onRestoreArchivePath: vi.fn(),
        onPersonalDataSaved: vi.fn(),
      }),
    );

    expect(container.querySelectorAll("[data-console-card-key]")).toHaveLength(60);
    const loadMoreConsole = screen.getByRole("button", { name: /Show More Games/i });
    fireEvent.click(loadMoreConsole);
    expect(container.querySelectorAll("[data-console-card-key]")).toHaveLength(108);
    cleanup();

    render(createElement(BulkPersonalEditor, { groups: groups150.slice(0, 120), onClose: vi.fn() }));
    const titleCheckboxes = screen.getAllByRole("checkbox", { name: /Windowed Title/i });
    expect(titleCheckboxes).toHaveLength(80);
    fireEvent.click(screen.getByRole("button", { name: /Show More Games/i }));
    expect(screen.getAllByRole("checkbox", { name: /Windowed Title/i })).toHaveLength(120);
    cleanup();
  });
});
