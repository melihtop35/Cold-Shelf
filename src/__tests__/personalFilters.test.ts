import { describe, expect, it } from "vitest";
import { DEFAULT_LIBRARY_FILTERS } from "../components/library/types";
import { mockIpc } from "../test/ipcMocks";
import { matchesPersonalFilters, personalGameCover, personalGameDescription, personalGameHero, personalGameTitle } from "../utils/personalFilters";
import { matchesLibraryGameFilters, parseSearchQuery } from "../utils/searchFilters";

describe("personal library filters", () => {
  it("filters favorite, status, tags and collections together", () => {
    const game = mockIpc.getGroupedLibrary()[0];
    game.personal = [{
      gameKey: "steam:42",
      data: { favorite: true, playStatus: "playing", tags: ["Co-op"], collections: ["Weekend"], notes: "" },
    }];
    expect(matchesPersonalFilters(game, {
      ...DEFAULT_LIBRARY_FILTERS, personalFavorite: true, personalStatus: "playing",
      personalTag: "co-o", personalCollection: "week",
    })).toBe(true);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalStatus: "completed" })).toBe(false);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalTag: "solo" })).toBe(false);
  });

  it("does not combine conflicting values from different copies", () => {
    const game = mockIpc.getGroupedLibrary()[0];
    game.copies = [
      { ...game.primary, store: "steam", storeAppId: "42" },
      { ...game.primary, store: "gog", storeAppId: "1" },
    ];
    game.personal = [
      { gameKey: "steam:42", data: { favorite: true, playStatus: "playing", tags: [], collections: [], notes: "" } },
      { gameKey: "gog:1", data: { favorite: false, playStatus: "completed", tags: [], collections: [], notes: "" } },
    ];
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalFavorite: true, personalStatus: "completed" })).toBe(false);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalStatus: "completed" })).toBe(true);
    game.personal = [];
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalStatus: "unspecified" })).toBe(true);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalFavorite: true })).toBe(false);
  });

  it("filters edition, platform and rating on the same copy without combining conflicts", () => {
    const game = mockIpc.getGroupedLibrary()[0];
    game.copies = [
      { ...game.primary, store: "steam", storeAppId: "42", platform: "windows" },
      { ...game.primary, store: "gog", storeAppId: "1", platform: "linux" },
    ];
    game.personal = [
      { gameKey: "steam:42", data: { favorite: true, playStatus: "playing", tags: [], collections: [], notes: "", edition: "Deluxe", rating: 5 } },
      { gameKey: "gog:1", data: { favorite: false, playStatus: "completed", tags: [], collections: [], notes: "", edition: "Standard", rating: 2 } },
    ];
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalPlatform: "windows", personalEdition: "deluxe", personalMinRating: "4" })).toBe(true);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, personalPlatform: "linux", personalEdition: "deluxe", personalMinRating: "4" })).toBe(false);
    expect(matchesLibraryGameFilters(game.copies, parseSearchQuery("#platform:windows #edition:deluxe #rating:>=4"), undefined, game)).toBe(true);
    expect(matchesLibraryGameFilters(game.copies, parseSearchQuery("#platform:linux #edition:deluxe #rating:>=4"), undefined, game)).toBe(false);
  });

  it("finds missing metadata using merged copies and personal description, cover and rating", () => {
    const game = mockIpc.getGroupedLibrary()[0];
    game.primary = { ...game.primary, metadata: null };
    game.copies = [game.primary];
    game.personal = [];
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, missingInfo: "description" })).toBe(true);
    expect(matchesLibraryGameFilters(game.copies, parseSearchQuery("#missing:description #rating:unrated"), undefined, game)).toBe(true);
    game.personal = [{ gameKey: `${game.primary.store}:${game.primary.storeAppId}`, data: {
      favorite: false, playStatus: "unspecified", tags: [], collections: [], notes: "",
      descriptionOverride: "Mine", coverOverride: "personal-artwork:cover", rating: 4,
    } }];
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, missingInfo: "description" })).toBe(false);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, missingInfo: "cover" })).toBe(false);
    expect(matchesPersonalFilters(game, { ...DEFAULT_LIBRARY_FILTERS, missingInfo: "rating" })).toBe(false);
    expect(matchesLibraryGameFilters(game.copies, parseSearchQuery("#missing:year"), undefined, game)).toBe(true);
  });

  it("uses unambiguous personal metadata for presentation and search, and falls back on conflicts", () => {
    const game = mockIpc.getGroupedLibrary()[0];
    const data = { favorite: false, playStatus: "unspecified" as const, tags: [], collections: [], notes: "", titleOverride: "My title", descriptionOverride: "My description", coverOverride: "personal-cover", heroOverride: "personal-hero" };
    game.personal = [{ gameKey: "steam:42", data }];
    expect(personalGameTitle(game, game.primary)).toBe("My title");
    expect(personalGameDescription(game, "Downloaded description")).toBe("My description");
    expect(personalGameCover(game, "downloaded-cover")).toBe("personal-cover");
    expect(personalGameHero(game, "downloaded-hero")).toBe("personal-hero");
    expect(matchesLibraryGameFilters(game.copies, parseSearchQuery("My title"), personalGameTitle(game, game.primary))).toBe(true);
    game.personal.push({ gameKey: "gog:1", data: { ...data, titleOverride: "Other title" } });
    expect(personalGameTitle(game, game.primary)).toBe(game.primary.title);
    expect(personalGameDescription(game, "Downloaded description")).toBe("Downloaded description");
    expect(personalGameCover(game, "downloaded-cover")).toBe("downloaded-cover");
  });
});
