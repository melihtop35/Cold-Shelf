import { describe, expect, it } from "vitest";
import type { GameRichMetadata, GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";
import {
  mergeGroupedLibraryDiff,
  patchGroupedMetadataDiff,
} from "../utils/libraryDiff";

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
});
