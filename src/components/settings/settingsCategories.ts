import {
  FolderCog,
  Gamepad2,
  Info,
  Library,
  Palette,
  ShieldCheck,
  SlidersHorizontal,
  Users,
  type LucideIcon,
} from "lucide-react";

export type SettingsCategoryId =
  | "general"
  | "appearance"
  | "library"
  | "accounts"
  | "emulators"
  | "paths"
  | "backups"
  | "about";

export type SettingsGroupId = "app" | "games" | "system";

export interface SettingsGroupDefinition {
  id: SettingsGroupId;
  labelKey: string;
}

export interface SettingsCategoryDefinition {
  id: SettingsCategoryId;
  group: SettingsGroupId;
  icon: LucideIcon;
  labelKey: string;
  descriptionKey: string;
}

export interface SettingsSearchEntry {
  id: string;
  category: SettingsCategoryId;
  titleKey: string;
  descriptionKey: string;
  keywordKeys?: string[];
  extraKeywords?: string[];
}

export const SETTINGS_GROUPS: SettingsGroupDefinition[] = [
  { id: "app", labelKey: "views.settings.groups.app" },
  { id: "games", labelKey: "views.settings.groups.games" },
  { id: "system", labelKey: "views.settings.groups.system" },
];

export const SETTINGS_CATEGORIES: SettingsCategoryDefinition[] = [
  {
    id: "general",
    group: "app",
    icon: SlidersHorizontal,
    labelKey: "views.settings.categories.general.label",
    descriptionKey: "views.settings.categories.general.description",
  },
  {
    id: "appearance",
    group: "app",
    icon: Palette,
    labelKey: "views.settings.categories.appearance.label",
    descriptionKey: "views.settings.categories.appearance.description",
  },
  {
    id: "library",
    group: "games",
    icon: Library,
    labelKey: "views.settings.categories.library.label",
    descriptionKey: "views.settings.categories.library.description",
  },
  {
    id: "accounts",
    group: "games",
    icon: Users,
    labelKey: "views.settings.categories.accounts.label",
    descriptionKey: "views.settings.categories.accounts.description",
  },
  {
    id: "emulators",
    group: "games",
    icon: Gamepad2,
    labelKey: "views.settings.categories.emulators.label",
    descriptionKey: "views.settings.categories.emulators.description",
  },
  {
    id: "paths",
    group: "system",
    icon: FolderCog,
    labelKey: "views.settings.categories.paths.label",
    descriptionKey: "views.settings.categories.paths.description",
  },
  {
    id: "backups",
    group: "system",
    icon: ShieldCheck,
    labelKey: "views.settings.categories.backups.label",
    descriptionKey: "views.settings.categories.backups.description",
  },
  {
    id: "about",
    group: "system",
    icon: Info,
    labelKey: "views.settings.categories.about.label",
    descriptionKey: "views.settings.categories.about.description",
  },
];

export const SETTINGS_SEARCH_INDEX: SettingsSearchEntry[] = [
  // General
  {
    id: "language",
    category: "general",
    titleKey: "views.settings.languageSection",
    descriptionKey: "views.settings.languageHint",
    extraKeywords: ["language", "locale", "i18n", "rtl", "dil"],
  },
  {
    id: "ui-mode",
    category: "general",
    titleKey: "settingsExperience.uiModeLabel",
    descriptionKey: "settingsExperience.uiModeHint",
    extraKeywords: ["desktop", "console", "big picture", "deck", "arayüz"],
  },
  {
    id: "console-fullscreen",
    category: "general",
    titleKey: "console.settings.fullscreenLabel",
    descriptionKey: "console.settings.fullscreenHint",
  },
  {
    id: "autostart",
    category: "general",
    titleKey: "autostart.setting",
    descriptionKey: "autostart.hint",
    extraKeywords: ["boot", "startup", "login", "başlangıç"],
  },
  {
    id: "run-in-background",
    category: "general",
    titleKey: "views.settings.runInBackgroundLabel",
    descriptionKey: "views.settings.runInBackgroundHint",
    extraKeywords: ["tray", "background", "tepsi", "usb"],
  },
  {
    id: "local-playtime",
    category: "general",
    titleKey: "localActivity.setting",
    descriptionKey: "localActivity.hint",
    extraKeywords: ["playtime", "activity", "tracking", "süre"],
  },

  // Appearance & Input
  {
    id: "themes",
    category: "appearance",
    titleKey: "appearance.title",
    descriptionKey: "appearance.hint",
    keywordKeys: [
      "appearance.themes",
      "appearance.accent",
      "appearance.density",
      "appearance.radius",
      "appearance.uiScale",
      "appearance.textScale",
      "appearance.motion",
    ],
    extraKeywords: ["theme", "color", "font", "scale", "tema", "renk", "yazı"],
  },
  {
    id: "ambient-lighting",
    category: "appearance",
    titleKey: "views.settings.ambientLightingLabel",
    descriptionKey: "views.settings.ambientLightingHint",
    extraKeywords: ["ambient", "glow", "lighting", "ortam", "ışık"],
  },
  {
    id: "sound-effects",
    category: "appearance",
    titleKey: "views.settings.soundEffectsLabel",
    descriptionKey: "views.settings.soundEffectsHint",
    keywordKeys: ["settingsExperience.soundVolumeLabel"],
    extraKeywords: ["audio", "sound", "volume", "chime", "ses"],
  },
  {
    id: "haptics",
    category: "appearance",
    titleKey: "settingsExperience.hapticsEnabledLabel",
    descriptionKey: "settingsExperience.hapticsEnabledHint",
    keywordKeys: [
      "settingsExperience.hapticIntensityLabel",
      "settingsExperience.testHapticsButton",
    ],
    extraKeywords: ["vibration", "rumble", "controller", "gamepad", "titreşim"],
  },
  {
    id: "glyph-style",
    category: "appearance",
    titleKey: "settingsExperience.glyphStyleLabel",
    descriptionKey: "views.settings.controllerHapticsHint",
    extraKeywords: ["playstation", "xbox", "buttons", "glyph", "kumanda"],
  },

  // Library & Metadata
  {
    id: "library-view-mode",
    category: "library",
    titleKey: "views.library.viewModes.label",
    descriptionKey: "views.settings.libraryDisplayHint",
    extraKeywords: ["grid", "card", "list", "layout", "görünüm"],
  },
  {
    id: "library-hero",
    category: "library",
    titleKey: "views.settings.libraryHeroSection",
    descriptionKey: "views.settings.libraryHeroHint",
    extraKeywords: ["spotlight", "hero", "banner", "vitrin"],
  },
  {
    id: "dedup",
    category: "library",
    titleKey: "views.settings.dedupSection",
    descriptionKey: "views.settings.dedupHint",
    keywordKeys: [
      "views.settings.hideDuplicatesLabel",
      "views.settings.fuzzyMatchingLabel",
      "views.settings.storePriorityLabel",
      "views.settings.resetSplitOverridesButton",
    ],
    extraKeywords: ["duplicate", "merge", "priority", "yinelenen", "öncelik"],
  },
  {
    id: "xbox-game-pass",
    category: "library",
    titleKey: "views.settings.includeXboxGamePassLabel",
    descriptionKey: "views.settings.includeXboxGamePassHint",
    extraKeywords: ["xbox", "game pass", "gamepass", "catalog"],
  },
  {
    id: "metadata-cache",
    category: "library",
    titleKey: "views.settings.catalogMetadataSection",
    descriptionKey: "views.settings.catalogMetadataHint",
    keywordKeys: [
      "views.settings.accounts.refreshMetadataButton",
      "views.settings.accounts.clearCacheButton",
    ],
    extraKeywords: ["cache", "artwork", "cover", "önbellek", "kapak"],
  },
  {
    id: "steamgriddb",
    category: "library",
    titleKey: "views.settings.accounts.steamGridTitle",
    descriptionKey: "views.settings.accounts.steamGridHint",
    extraKeywords: ["steamgriddb", "sgdb", "api key", "cover"],
  },
  {
    id: "metadata-sources",
    category: "library",
    titleKey: "metadataSources.title",
    descriptionKey: "metadataSources.hint",
    extraKeywords: ["wikipedia", "pcgamingwiki", "lutris", "metadata"],
  },

  // Store Accounts
  {
    id: "store-accounts",
    category: "accounts",
    titleKey: "views.settings.categories.accounts.label",
    descriptionKey: "views.settings.categories.accounts.description",
    keywordKeys: [
      "stores.steam",
      "stores.gog",
      "stores.epic",
      "stores.amazon",
      "stores.ea",
      "stores.ubisoft",
      "stores.xbox",
      "stores.playstation",
      "views.settings.accounts.syncAll",
    ],
    extraKeywords: ["login", "oauth", "npsso", "psn", "hesap", "giriş"],
  },

  // Emulators
  {
    id: "emulators",
    category: "emulators",
    titleKey: "emulatorProfiles.sectionTitle",
    descriptionKey: "emulatorProfiles.sectionHint",
    extraKeywords: ["emulator", "rom", "iso", "retroarch", "dolphin", "emülatör"],
  },

  // Folders & Paths
  {
    id: "archive-folders",
    category: "paths",
    titleKey: "views.settings.archiveFoldersTitle",
    descriptionKey: "views.settings.archiveFoldersHint",
    extraKeywords: ["nextcloud", "folder", "archive", "klasör", "arşiv"],
  },
  {
    id: "app-dirs",
    category: "paths",
    titleKey: "views.settings.appDirsSection",
    descriptionKey: "views.settings.appDirsHint",
    keywordKeys: [
      "views.settings.tempDirLabel",
      "views.settings.printOutputDirLabel",
      "saveBackups.settingsDirLabel",
    ],
    extraKeywords: ["temp", "print", "pdf", "save backup", "directory", "dizin"],
  },
  {
    id: "store-roots",
    category: "paths",
    titleKey: "views.settings.storeRootsSection",
    descriptionKey: "views.settings.storeRootsHint",
    keywordKeys: [
      "views.settings.steamPathsLabel",
      "views.settings.gogPathsLabel",
      "views.settings.epicPathsLabel",
      "views.settings.amazonPathsLabel",
      "views.settings.eaPathsLabel",
      "views.settings.ubisoftPathsLabel",
    ],
    extraKeywords: ["steam", "gog", "epic", "amazon", "ea", "ubisoft", "path", "yol"],
  },

  // Backups & Integrity
  {
    id: "app-backup",
    category: "backups",
    titleKey: "appBackup.title",
    descriptionKey: "appBackup.hint",
    extraKeywords: ["backup", "restore", "rehearsal", "yedek", "geri yükle"],
  },
  {
    id: "scheduled-backup",
    category: "backups",
    titleKey: "scheduledBackup.title",
    descriptionKey: "scheduledBackup.hint",
    extraKeywords: ["schedule", "retention", "auto backup", "zamanlanmış", "yedek"],
  },
  {
    id: "periodic-verification",
    category: "backups",
    titleKey: "periodicVerification.title",
    descriptionKey: "periodicVerification.hint",
    extraKeywords: ["verify", "parity", "bit-rot", "blake3", "doğrulama"],
  },

  // About & Diagnostics
  {
    id: "about",
    category: "about",
    titleKey: "views.settings.aboutSection",
    descriptionKey: "views.settings.categories.about.description",
    keywordKeys: [
      "updates.check",
      "views.settings.about.includeBetaLabel",
      "views.settings.openLogButton",
      "views.settings.aboutVisitWebsite",
    ],
    extraKeywords: [
      "version",
      "update",
      "beta",
      "prerelease",
      "github",
      "log",
      "diagnostics",
      "sürüm",
      "güncelleme",
      "ön sürüm",
      "günlük",
    ],
  },
];
