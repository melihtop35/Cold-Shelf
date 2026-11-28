export type LibraryHeroRotationMode = "random" | "sequential";

export const LIBRARY_HERO_ROTATION_STORAGE_KEY = "coldshelf.libraryHeroRotation";

export function getLibraryHeroRotationMode(): LibraryHeroRotationMode {
  if (typeof window === "undefined") return "random";
  return window.localStorage.getItem(LIBRARY_HERO_ROTATION_STORAGE_KEY) === "sequential"
    ? "sequential"
    : "random";
}

export function setLibraryHeroRotationMode(mode: LibraryHeroRotationMode): void {
  if (typeof window !== "undefined") {
    window.localStorage.setItem(LIBRARY_HERO_ROTATION_STORAGE_KEY, mode);
  }
}
