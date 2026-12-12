import type { Dispatch, SetStateAction } from "react";
import type {
  CatalogStats,
  GameEntry,
  GameRichMetadata,
  GroupedGameEntry,
  LibraryViewMode,
  PersonalGameCopy,
  PersonalPlayStatus,
  StoreKind,
  UnifiedGameEntry,
} from "../../types/ipc";

export type StatusFilter = "all" | "installed" | "shelf" | "cloud";

export type MissingInfoFilter =
  | "all"
  | "any"
  | "cover"
  | "description"
  | "release_year"
  | "developer"
  | "genres"
  | "rating";

export type RatingFilter = "all" | "unrated" | "1" | "2" | "3" | "4" | "5";

export interface LibraryFilters {
  store: "all" | StoreKind;
  status: StatusFilter;
  search: string;
  sortBy: "title" | "size" | "lastPlayed" | "playtime" | "rating";
  personalFavorite?: boolean;
  personalStatus?: PersonalPlayStatus | "all";
  personalTag?: string;
  personalCollection?: string;
  personalPlatform?: string;
  personalEdition?: string;
  personalMinRating?: RatingFilter;
  missingInfo?: MissingInfoFilter;
}

export const DEFAULT_LIBRARY_FILTERS: LibraryFilters = {
  store: "all",
  status: "all",
  search: "",
  sortBy: "title",
  personalFavorite: false,
  personalStatus: "all",
  personalTag: "",
  personalCollection: "",
  personalPlatform: "",
  personalEdition: "",
  personalMinRating: "all",
  missingInfo: "all",
};

export interface LibraryViewProps {
  filters: LibraryFilters;
  setFilters: Dispatch<SetStateAction<LibraryFilters>>;
  groupedGames: GroupedGameEntry[];
  viewMode?: LibraryViewMode;
  onChangeViewMode?: (mode: LibraryViewMode) => void;
  platform?: "windows" | "linux";
  stats: CatalogStats;
  loading: boolean;
  soundEnabled: boolean;
  dynamicAmbientLighting: boolean;
  metadataSyncing: boolean;
  linkedAccountsCount: number;
  onOpenAccountsSettings: () => void;
  onRefresh: () => void;
  onSyncMetadata: () => void;
  onArchiveGame: (game: GameEntry) => void;
  onOpenArchiveDrawer: () => void;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRestoreArchivePath: (path: string) => void;
  onInspectMediaPath?: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry) => void;
  onMetadataMatched?: (metadata: GameRichMetadata) => void;
  onSplitDuplicateCopy?: (gameKey: string) => Promise<void> | void;
  onPersonalDataSaved?: (copies: PersonalGameCopy[]) => void;
  gamepadTriggerSeq?: number;
  gamepadBackSeq?: number;
  gamepadEnabled?: boolean;
  onDetailOpenChange?: (open: boolean) => void;
}

export interface DisplayGroupItem {
  group: GroupedGameEntry;
  displayCopy: UnifiedGameEntry;
}

export function gameKey(g: UnifiedGameEntry): string {
  return `${g.store}:${g.storeAppId}:${g.installPath ?? "cloud"}`;
}
