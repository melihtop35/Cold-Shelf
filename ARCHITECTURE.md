# ColdShelf System Architecture (`ARCHITECTURE.md`)

**Architecture Version:** `2.0`  
**Status:** Phase 2.27 Complete

---

## 0. Zero-Hardcoding & General-Purpose Engineering Law

ColdShelf is a general-purpose software preservation product. All contributors and automated phases MUST strictly obey the following engineering law across `crates/*/src/`, `src-tauri/src/`, and `src/`:

1. **NEVER hardcode specific game titles, franchise names, game subtitles, developer/publisher names, or example fixtures inside production logic.**
2. **NEVER hardcode user drive letters, personal folder names, or volume labels** (resolve OS system/program roots dynamically via Windows Registry / environment variables / Linux home/sysfs APIs).
3. **NEVER fake intelligence or features with static lookup tables when real metadata, OS APIs, or general algorithms are required.** When external metadata is absent, degrade gracefully using generic, domain-agnostic algorithms.
4. **Only genuine universal protocol/format constants are permitted** (e.g., ISO 9660 `2048`-byte sector sizes, FAT32 4 GiB limits, official store VDF/JSON schema key names, and OS IOCTL/registry constants).

---

## 1. Architectural Overview & Crate Boundaries

ColdShelf enforces a strict separation between **Core Preservation Logic** and **Desktop Presentation** ("Digital Legacy" rule):

```mermaid
flowchart TD
    UI["React 19 + TypeScript + Tailwind + i18n (en/tr)<br/>src/"]
    IPC["Tauri v2 Backend & Removable Media Watcher<br/>src-tauri/"]
    CLI["Standalone Headless CLI<br/>crates/coldshelf-cli/"]
    CORE["Pure Rust Preservation Engine<br/>crates/coldshelf-core/"]

    UI <-->|"Typed Tauri Commands & Event Streams"| IPC
    IPC -->|"Calls library API"| CORE
    CLI -->|"Calls library API"| CORE
```

### Strict Dependency Rules
1. `crates/coldshelf-core` MUST have **zero** dependencies on Tauri, windowing systems, React, or GUI event loops. All long-running operations accept a `ProgressReporter` trait / channel callback and an `AtomicBool` cancellation token.
2. `crates/coldshelf-cli` depends solely on `coldshelf-core` + CLI argument parsing (`clap`), guaranteeing full archive/verify/restore capability even without a desktop environment.
3. `src-tauri` is a thin adapter layer: it manages background worker threads, OS removable-drive polling/events, OS native pickers, and forwards typed DTOs/events to `src/`.

---

## 2. `coldshelf-core`, `coldshelf-cli` & `src-tauri` Module Layout

```text
crates/coldshelf-core/src/
├── lib.rs            # Public exports & CORE_VERSION
├── error.rs          # Typed ColdShelfError enum (thiserror)
├── model.rs          # StoreKind, Platform, MediaPreset, GameEntry, ArchivePlan, etc. (ts-rs annotated)
├── manifest.rs       # coldshelf.toml v1.0/v1.1 parser, serializer, validator
├── stores/
│   ├── mod.rs        # StoreAdapter trait, dynamic Windows volume helpers & GameScanner aggregator
│   ├── steam.rs      # Clean-room VDF/ACF parser & .acf restore writer
│   ├── gog.rs        # Clean-room goggame-*.info scanner & restorer
│   ├── epic.rs       # Clean-room LauncherInstalled.dat / .egstore / .item scanner
│   ├── amazon.rs     # Clean-room Amazon Games local SQLite scanner (Phase 2.1)
│   ├── ea.rs         # Clean-room EA App / Origin installerdata.xml scanner
│   ├── ubisoft.rs    # Clean-room Ubisoft Connect uplay_install.state / registry scanner
│   ├── xbox.rs       # 3-tier dynamic .GamingRoot + GamingServices/Appx + readable-vs-protected Xbox scanner
│   ├── playstation.rs# Cloud/console catalog-only PlayStation Store adapter
│   └── manual.rs     # Arbitrary DRM-free folder adapter
├── storage/          # Strict dynamic OS-level removable vs fixed media classifier (Phase 2.1)
├── catalog/
│   ├── mod.rs        # SQLite (WAL + 5s busy_timeout) ColdShelfCatalog facade & schema migrations
│   ├── activity.rs   # Local PC playtime tracking, `local_activity_executables` & `local_activity_configs` (Phase 2.25)
│   ├── emulators_repo.rs # Per-game emulator launch override (`emulator_game_configs`) CRUD
│   ├── game_actions_repo.rs # Per-game alternative launch actions (`game_launch_actions`) CRUD (Phase 2.25)
│   ├── games.rs      # Installed, cloud-owned & shelf archive CRUD and unified library queries
│   ├── metadata_repo.rs # Metadata cache CRUD, schema version invalidation & user_locked preservation
│   ├── print_designs.rs # Print Studio print_designs CRUD & sequential catalog #ID allocator
│   ├── dedup_repo.rs # Duplicate Hider dedup_exclusions CRUD
│   ├── shelf_sync.rs # Live storage/shelf reconciliation & cleanup helpers
│   └── tests.rs      # Catalog integration tests inside tempfile::tempdir()
├── dedup/            # Multi-tier algorithmic Duplicate Hider (canonical_id / normalized title / guarded fuzzy >= 0.90 + Sequel & Variant Guard + store priority selection) (Phase 2.12)
├── emulators/        # Standalone Emulator Profiles, separate ROM/folder scanner, .m3u/.cue dedup & shell-free argv launch resolver (Phase 2.24)
├── game_actions/     # Per-game alternative launch action validation, {install_dir} expansion & shell-free Command execution (Phase 2.25)
├── accounts/         # OS-keyring credentials, Steam/EA/Ubisoft/PSN sessions, GOG/Epic/Amazon/Xbox Live OAuth/Device flows & paginated syncs
├── metadata/
│   ├── mod.rs        # Public API re-exports & entrypoints
│   ├── types.rs      # Metadata DTOs, aspect classification & schema version constants
│   ├── matcher.rs    # Anti-mismatch candidate scorer (>= 0.65 gate, generic acronym/initialism & demo/DLC penalties)
│   ├── steam_local.rs # Local librarycache flat + hashed discovery & Steam exact-ID chain
│   ├── artwork_io.rs # Artwork downloading, image dimension/aspect inspection & disk caching
│   ├── pipeline.rs   # Identity-first resolution chain, 8-pillar cross-library gap filling & search/lock
│   ├── tests.rs      # Metadata pipeline unit tests inside tempfile::tempdir()
│   └── providers/    # Store/open-source HTTP provider clients (mod.rs, steam.rs, gog.rs, epic.rs, xbox.rs, open_sources.rs)
├── artwork/
│   └── mod.rs        # Thin compatibility facade re-exporting unified metadata/artwork APIs
├── print_studio/
│   ├── mod.rs        # Facade exports, legacy CLI compatibility & integration tests
│   ├── model.rs      # Parametric BoxArtDesign, MediaHolderKind, UsbCradleSpec, StlExportMode/Result, StudioSnapshotResult (ts-rs)
│   ├── physical_specs.rs # Single source of truth for 1:1 mm cases, tri-fold envelope & media holder clearances (exported as PHYSICAL_SPECS)
│   ├── stl.rs        # Z-sliced watertight 2-manifold 1:1 mm Z-up binary STL exporter (Snap-In Adapter & Full Printable Case)
│   ├── templates.rs  # Exact-mm A4 geometries & persistent Documents/ColdShelf/PrintStudio/{Snapshots,Models3D} paths
│   ├── palette.rs    # Algorithmic image color quantization & WCAG 2.1 contrast verifier
│   ├── qr.rs         # Deterministic pure-Rust QR matrix generator (PDF/SVG parity)
│   └── pdf/          # Modular 300 DPI UTF-8/DejaVu vector PDF renderer (mod.rs, fonts.rs, primitives.rs, panels.rs, wrap_case.rs, cd_jewel.rs, game_card.rs, papercraft.rs, sticker_sheet.rs)
├── parity/
│   └── mod.rs        # Streaming bounded-memory GF(2^8) Reed-Solomon (64 KiB LUT + rayon 64 KiB sub-blocks)
├── syncback/         # Writable media diff & atomic patch sync-back updater (Phase 2.4)
├── vault/            # Multi-Game Vault (`coldshelf-vault.toml`) atomic writer & inspector (Phase 2.6)
├── vault_planner/
│   ├── mod.rs        # Smart Bundle Planner DTOs, re-exports & tests
│   ├── affinity.rs   # Title normalization, series/studio/genre affinity & candidate sizing
│   ├── knapsack.rs   # Quantized 0/1 Knapsack & greedy max-count solvers
│   └── scenarios.rs  # Scenario builder & deduplicated bundle planner entrypoints
├── advisor/
│   └── mod.rs        # Smart Media Advisor + Best-Fit connected removable recommender
├── archive/
│   ├── adaptive.rs   # Bounded source sampling, destination write benchmark, Zstd level selection
│   └── mod.rs        # Streaming tar -> zstdmt -> blake3 -> chunked volume writer (BufReader + throttled progress)
├── iso/
│   └── mod.rs        # Pure-Rust ISO 9660 (+ Joliet) DiskN.iso builder & reader
└── restore/
    ├── mod.rs        # Public DTOs & restore/verify/recovery exports
    ├── recovery.rs   # Durable operation journal, fs capability preflight, rollback & resume engine
    ├── source.rs     # Directory/ISO VolumeSource, sibling discovery, path sanitization, extras readers
    ├── target_resolver.rs # Multi-store dynamic install root discovery & candidate ranking
    ├── verify.rs     # Streaming multi-volume BLAKE3 chunk/stream/file verifier
    ├── extract.rs    # Streaming zstd -> tar extraction, preflight & restore_archive_with_recovery
    ├── saves.rs      # Verified save-set preview, cloud-conflict & durable hard-link save restore
    └── store_register.rs # Post-restore store snapshot & adapter registration helper

crates/coldshelf-cli/src/
├── main.rs           # Clap CLI definition & dispatch
└── commands/         # Modular command handlers (mod.rs, scan.rs, archive.rs, vault.rs, restore.rs, media.rs)

src-tauri/src/
├── lib.rs            # Tauri v2 builder, panic hook setup, protocol-asset & async command registration
├── diagnostics.rs    # Panic hook & rotating local crash/frontend error log (<app_log_dir>/coldshelf.log)
├── state.rs          # Persisted AppSettings, 15s installed_scan_cache & WatcherControl
├── watcher.rs        # Adaptive removable-media watcher and periodic registered-folder reconciliation
├── periodic_verification.rs # Opt-in bounded background archive verification worker & atomic state persistence
├── auth_webview/     # Modular per-store WebviewWindow OAuth/Session broker (mod.rs, window.rs, steam.rs, oauth_stores.rs)
└── commands/         # Async spawn_blocking IPC handlers (mod.rs, library.rs, launcher.rs, game_actions.rs, emulators.rs, archive.rs, restore.rs, vault.rs, storage.rs, accounts.rs, media.rs)
```

---

## 3. Clean-Room Store Adapter Contracts

> **Legal Guardrail:** Every adapter is 100% original Rust written strictly from publicly observable local filesystem manifest schemas and public registry keys. **No GPL or C# launcher code may ever be referenced or copied.**

### 3.1 `StoreAdapter` Trait (Core Contract)
Each store adapter implements:
- `store_kind(&self) -> StoreKind`
- `detect_libraries(&self) -> Vec<PathBuf>` (auto-discover default paths + user-configured overrides)
- `scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>>`
- `prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef>` (collects metadata + snapshot files for `.coldshelf/store_snapshot/`)
- `register_restored_game(&self, target_dir: &Path, manifest: &ArchiveManifest, snapshot_dir: Option<&Path>) -> Result<RestorePostAction>`

### 3.2 Store-Specific Behavior (Windows & Linux / Steam Deck)

| Store | Discovery Paths (Defaults) | Manifest Files Parsed | Restore Injection & Post-Action |
| :--- | :--- | :--- | :--- |
| **Steam** | Win: Registry `HKCU\Software\Valve\Steam` / `Program Files (x86)\Steam`<br/>Linux/Deck: `~/.local/share/Steam`, `~/.steam/steam`, Flatpak Steam | `steamapps/libraryfolders.vdf` + `steamapps/appmanifest_<appid>.acf` | Extract game files into `<library>/steamapps/common/<installdir>`, write clean `appmanifest_<appid>.acf` (updating `"installdir"` if restored into a renamed folder), return `StoreRegistrationStatus::Registered` with launcher restart hint, and offer `steam://validate/<appid>`. |
| **GOG** | Win: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\*`, `<SystemDrive>\GOG Games`<br/>Linux: `~/GOG Games`, user-configured paths | `goggame-*.info` (JSON) inside game folder | Restore missing `goggame-*.info` from `.coldshelf/store_snapshot/` when available; on Windows with numeric ID, write `HKLM\SOFTWARE\{WOW6432Node\,}GOG.com\Games\<id>` (`path`, `workingDir`, `exe`, `BUILDID`, `language`, `lang_code`), returning `Registered` + `goggalaxy://openGameView/<id>` or `RequiresElevation` on HKLM `PermissionDenied`. No DRM login required. |
| **Epic Games** | Win: `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl`, `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` & `LauncherInstalled.dat`<br/>Linux: user-configured / standard `.egstore` metadata where present | EGLv2 `installations.jsonl` + `library-cache.json` / `.item` JSON / `LauncherInstalled.dat` / `.egstore` | Resolve `namespace`, `catalog_item_id`, `version`, and `launchExecutable` from snapshot, `.egstore/*.mancpn`, EGLv2 `installations.jsonl` history (including tombstoned entries), `library-cache.json`, or `.item`; register atomically in EGLv2 `installations.jsonl` (tombstoning stale active entries and copying `.egstore/*.manifest` to match the active `installationId`) plus existing legacy `.item`/`LauncherInstalled.dat`, returning `Registered` + `com.epicgames.launcher://apps/<ns>%3A<item>%3A<art>?action=launch&silent=true` (or `RequiresElevation` / `ManualActionRequired`). |
| **Amazon Games** | Win: `%LOCALAPPDATA%\Amazon Games\Data\Games\Sql\GameInstallInfo.sqlite` & `ProductDetails.sqlite` | SQLite `DbSet` & `game_product_info` JSON (read-only scan; atomic `DbSet` upsert on restore) | Inspect `DbSet` columns via `PRAGMA table_info`, upsert `InstallDirectory` and `Installed = 1` while preserving existing `InstallVersion` / `ManifestSignatureKeyId` metadata, and return `Registered` + `amazon-games://play/<id>` (or `ManualActionRequired` if the local SQLite database is absent). |
| **EA App / Origin** | Win: `HKLM\SOFTWARE\{WOW6432Node\,}EA Games`, `Origin Games`, `Electronic Arts\EA Desktop` + all fixed drives `\EA Games`, `\Origin Games` | `__Installer/installerdata.xml` (`contentID`, `gameTitle`, `gameVersion`, `filePath`) | Restore missing `__Installer/installerdata.xml` from snapshot; on Windows, extract allowlisted `[HKEY_LOCAL_MACHINE\...]` EA/Origin/studio `Install Dir` targets, update both native and `WOW6432Node` keys (`Install Dir`, `DisplayName`, `Locale`), and return `Registered` + `origin2://game/launch/?offerIds=<contentId>` (or `RequiresElevation` on HKLM `PermissionDenied`). |
| **Ubisoft Connect** | Win: `HKLM\SOFTWARE\{WOW6432Node\,}Ubisoft\Launcher\Installs\*` + all fixed drives `\Ubisoft Game Launcher\games` | `uplay_install.state`, `uplay_install.manifest`, `upc_install.manifest` | Restore missing `uplay_install.state` from snapshot; on Windows with numeric ID, write `HKLM\SOFTWARE\{WOW6432Node\,}Ubisoft\Launcher\Installs\<id>` (`InstallDir` forward-slashed with trailing `/`, `Language`), returning `Registered` + `uplay://launch/<id>/0` (or `RequiresElevation` on HKLM `PermissionDenied`). |
| **Xbox / PC Game Pass** | Tier 1: All fixed drives `.GamingRoot` (`RGBX` + UTF-16LE root) & `\XboxGames`<br/>Tier 2: `HKLM\SOFTWARE\Microsoft\GamingServices\{PackageRepository\Root, GameConfig}` & `HKCU\...\AppModel\Repository\Packages` | `Content\MicrosoftGame.config` / `AppxManifest.xml` (`StoreId`, `Identity`, `ShellVisuals`, `ExecutableList`; filters DLC `<MainPackageDependency>`) | Tier 3 archival capability check blocks encrypted `WindowsApps` packages. On restore, recover missing `MicrosoftGame.config` from snapshot, attempt `Add-AppxPackage -Register -DisableDevelopmentMode` on `AppxManifest.xml` on Windows, and return `Registered` or `ManualActionRequired` with `msxbox://game/?productId=<storeId>` when a 12-char Store ID is present. |
| **PlayStation (PSN)** | Cloud/console owned library only (via Webview session; no Windows local install scan) | PSN Webview session / NPSSO sync | Catalog & Print Studio only (`catalog_only_store`; archiving disabled). |
| **Manual / DRM-Free** | User-selected local folder | User-supplied title, relative executable, and version tag | Extract directly to target folder and surface launch executable path. |

### 3.3 Crash Prevention, Concurrency, Aspect-Aware Metadata & Store Sync Guardrails (Phase 2.10–2.11)
- **Non-Blocking IPC & Hardened WebView2 Lifecycle:** Heavy IPC commands run inside `tauri::async_runtime::spawn_blocking`. Secondary auth `WebviewWindow` instances handle `on_new_window` OAuth SSO popups sharing the store's isolated `data_directory` + modern desktop User-Agent, never close synchronously inside `on_navigation` (deferred via async dispatch + `run_on_main_thread`), focus existing windows instead of colliding on duplicate labels, resolve `cancelled` cleanly on `CloseRequested`/`Destroyed`, retry `data_directory` wipe after window handle release, and enforce `15–25s` HTTP timeouts. Epic, EA, and Ubisoft close social-login popups when their sign-in page reaches a recognized verification screen; successful authentication closes the auth window and its remaining popups.
- **Ubisoft WebAuth Completion:** The configured `/ready` URL is a completion marker, not a hosted page. The auth window intercepts its navigation and reads Ubisoft's saved session from the current origin; a missing or expired ticket is reported as an error rather than a successful link.
- **Ubisoft Credential Storage:** Long session tickets are split into individually protected OS-keyring entries, with a manifest committed after all chunks are written. Refresh reconstructs the ticket, and unlink removes its chunks and manifest.
- **Ubisoft Library Sync:** The authenticated paginated game-library endpoint provides game names and space IDs; profile application IDs are not treated as owned games. On refresh failure, cached and local entries are retained and a warning is reported.
- **SQLite Concurrency & Diagnostics:** `ColdShelfCatalog` enables `WAL` journal mode + `5000ms` `busy_timeout`. Unhandled Rust panics and frontend `ErrorBoundary`/`window.onerror` traps log to rotating `<app_log_dir>/coldshelf.log`.
- Save-set listing, original-directory preparation, preview and restore also log their start, outcome, duration and relevant counts or errors. Logs can contain local archive and destination paths; they do not include save contents or preview tokens.
- The game restore wizard previews a selected save destination immediately and blocks game restoration until listed save sets are restored or the user explicitly skips them. Save restoration remains separately confirmed, and saves inside the game destination should be restored after game extraction.
- **Archive Verification History:** Desktop game-payload verification records successful results in the catalog by archive ID and canonical location; `last_archive_verification_cmd` retrieves the last success for that pair. Save extras are not verified by this operation. Historical results do not assert current health, and verification failures do not replace the last successful time. Catalog backups include this history.
- **Identity-First Cross-Library Gap-Filling Metadata Engine:** Known store IDs (`Steam` numeric AppID, `Xbox` 12-char `StoreId`, `Epic` namespace/item, `GOG` product ID, `Amazon` local `ProductDetails.sqlite`) resolve natively first without cross-store drift, and any remaining missing metadata pillars (transparent `logo.png`, portrait `cover_path`, `hero_path`, `description`, `developer`, `publisher`, `release_year`, `genres`, `canonical_id`) automatically cross-fill across Steam, Epic GraphQL, GOG Catalog, PCGamingWiki Cargo, Lutris API, Microsoft DisplayCatalog, and Wikipedia (`is_metadata_complete` / `rank_candidates_for_gaps`). Downloaded covers undergo header dimension inspection via `image`, strictly preferring vertical portrait box art (`0.50..=0.88`) and storing `cover_aspect` (`portrait | landscape | square`) + pixel dimensions. `CURRENT_METADATA_SCHEMA_VERSION = 4` invalidates stale unlocked records, while **Fix Match** locks overrides (`user_locked = true`).
- **Field-Level Source Policy (Phase 2.26):** `metadata/source_policy.rs` defines `MetadataFieldSources` / `MetadataSourceId`. Optional `AppSettings.metadataFieldSources` defaults to automatic sources and preservation of existing fields. Native exact-ID and cross-library enrichment apply the same text policy; artwork-only application cannot fill text fields from disabled or unselected sources. Explicit sources require a confident candidate from that provider and do not silently fall back. Forced worker targets retain existing metadata for preservation checks, while single-game resolution propagates catalog errors. `PersonalGameData` platform/edition/rating values remain in separate per-copy `personal_games` JSON, with existing history, optimistic conflict checks and bulk transactions. Frontend personal and token filters require a single copy to satisfy combined platform/edition/rating constraints; missing-information filters use merged metadata and unambiguous personal overrides.
- **Store Account Syncs, Concurrency & Status Classification (Phase 2.10–2.20):** Epic (`nextCursor`), Amazon (`NextToken` + Device Registration PKCE S256), Xbox (paginated TitleHub play history plus local installs), Steam (`ajaxgetasyncconfig` `webapi_token` + `skip_unvetted_apps=0` + community fallback), EA (`ORIGIN_JS_SDK` + Juno GraphQL / consolidated entitlements), and Ubisoft (`public-ubiservices.ubi.com` with `Ubi-AppId` & `Ubi-RequestedPlatformType`) stream live `coldshelf://account-sync-progress` updates. All 8 account-capable stores serialize auth, refresh, activity, and sign-out through unified `StoreOperations` generation locks in `src-tauri/src/auth_webview/mod.rs` (preventing in-flight completions from resurrecting a signed-out account), enforce per-window callback nonces on local bridge callbacks, and sanitize URL query/fragment parameters and common token/cookie headers via `coldshelf_core::accounts::sanitize_account_error` (plus `reqwest::Error::without_url()`). `LinkedAccountInfo` persists `sync_status` (`AccountSyncStatus`: `Complete`, `Partial`, `Failed`, `Expired`, `Unknown`) and `last_sync_attempt_at` alongside `last_synced_at`, preserving complete cached catalogs and timestamps across partial/failed/expired refreshes. Xbox history is not proof of current ownership or Game Pass membership. EA requests up to 9,999 products and reports an error if that limit is reached rather than accepting a potentially incomplete catalog.
- **Game Pass Catalog:** Xbox sync refreshes the public US PC Game Pass catalog into a separate cache. Catalog-only entries are labeled separately from ownership; a failed refresh retains the last cached catalog and reports a warning. Subscription and regional access are not verified.
- **EA Ownership Filtering:** Juno requests resolved PC full-game purchases, redemptions, entitlement grants, and direct entitlements; known add-ons, trials, and Game Pass-only entitlements are excluded. Unresolved products fail the Juno sync rather than being counted as games. Locally installed EA titles are still merged into the catalog.
- **Epic Sync Integrity:** Distinct Epic application IDs are preserved even when titles normalize alike; unknown titles and categories are retained rather than silently discarded. Library pagination, launcher asset, and catalog request failures fail the sync instead of replacing the saved library with a potentially incomplete result.

### 3.4 Multi-Tier Built-In Duplicate Hider & Store Priority (Phase 2.12)
- **Non-Destructive Grouping:** Underlying SQLite `shelf_archives`, `owned_games`, and `game_metadata` remain strictly keyed by `(store, store_app_id)`. `coldshelf-core::dedup` groups entries algorithmically at read/presentation time without mutating archive manifests or vault plans.
- **Sequel & Variant Guard:** All matching tiers enforce identical extracted Arabic/Roman numeral sequences (ignoring parenthesized release years) and identical variant tokens (`demo`, `soundtrack`/`ost`, `vr`, `remake`, `playtest`/trailing `beta`), preventing false merges such as `"Title 1"` vs `"Title 2"` or `"Title"` vs `"Title Demo"`.
- **3-Tier Matching:** (1) Identical resolved `canonical_id` or high-confidence `(normalized meta title + release_year)`; (2) exact normalized base title after trademark/punctuation cleanup & trailing edition stripping; (3) guarded fuzzy matching (`0.5 * Jaro-Winkler + 0.5 * token Jaccard >= 0.90` with `<= 2` year delta when known), plus Union-Find disjoint-store enforcement and persistent SQLite `dedup_exclusions` unmerge overrides.
- **Deterministic Primary Selection:** Prefers archivable `Installed` copies -> `ArchivedOnShelf` -> `OwnedCloudOnly`, breaking ties via configurable `storePriorityOrder` (default: `GOG -> Steam -> Epic -> Amazon -> EA -> Ubisoft -> Xbox -> PlayStation -> Manual`).

### 3.5 Storage Targets and Archive Folders
- ColdShelf NEVER hardcodes drive letters, mount paths, or volume labels.
- Storage volumes are classified dynamically via OS hardware & partition APIs (`GetDriveTypeW` + `IOCTL_STORAGE_QUERY_PROPERTY` + `IOCTL_DISK_GET_PARTITION_INFO_EX` on Windows; `/sys/block/*` transport & mount flags on Linux).
- Eligible removable volumes may still be targeted at their roots. Explicit local fixed-disk subfolders are also valid, but fixed-disk roots, EFI/Recovery, optical, network, virtual and tiny partitions remain blocked. Canonical path resolution checks the owning volume, and source/destination overlap or a nonempty new archive destination is rejected.
- `AppSettings.archiveFolders` stores the registered folders. The watcher and storage refresh scan registered folder trees to depth four for standalone archives and Vaults; missing folder and fixed-disk archive records are preserved instead of automatically pruned. A one-off wizard selection is not registered. Nextcloud and other sync clients remain responsible for hydration and remote upload.
- The archive inspection UI can explicitly search those registered folders plus connected eligible removable volumes for matching archive IDs (`find_archive_copies_cmd`) and query historical verification per canonical path (`NeverVerified`, `VerifiedHistorical`, or `StaleHistorical > 90d`). Each discovered copy and remembered location carries `ArchiveLocationMetadata` (`RemovableDevice`, `LocalFixedFolder`, `LocalSyncFolder`, `NetworkOrVirtual`, `Unavailable`, or `Unknown`, plus owning mount/label and detected sync provider) with `remoteVerified` / `remoteCopyVerified` strictly `false`. Aggregate `ArchiveCopiesSummary` warns when multiple copies share a single mounted volume (`sameVolumeCopies`) or reside in a local sync folder (`localSyncFolderCopies`). This read-only scan reports folder errors, excludes ISO images, and does not change catalog copy or deletion semantics; local paths do not prove separate devices or remote availability.
- Users can separately remember an inspected or discovered location by archive ID and canonical path. On explicit check, its manifest is classified as matching, unavailable or changed alongside its `CopyVerificationStatus` and `CopyStorageKind`; records remain until forgotten, which removes only the catalog entry. Catalog snapshots include these records; manifest matching is not payload verification or proof of independent storage. Direct UNC/SMB/NFS/network write targets remain blocked (`BlockedNetworkOrVirtual`; see [SPEC.md Section 12](./SPEC.md#12-independent-copies-external-sync-folders--nas--network-storage-evaluation)).

---

### 3.6 Database-Backed Save Discovery, Verified Locations & Independent Save Backups
- `coldshelf-core::save_discovery` combines a pinned, gzip-compressed Ludusavi primary manifest (with trademark symbol normalization, `cloud` metadata lookup, and Ubisoft `<root>` launcher path resolution) with store and OS heuristics across all ColdShelf stores: in-game save directories, Steam `userdata/<account>/<app>/remote`, Ubisoft `savegames/<account>/<id>`, GOG Galaxy `Storage/Shared/Files`, Xbox/UWP `Packages/<Identity>_*/SystemAppData/wgs` and `RoamingState` (package identity read from `MicrosoftGame.config` / `AppxManifest.xml`), EA `Documents/Electronic Arts/<name>` and `Documents/BioWare/<name>`, Epic `LocalAppData/EpicGamesLauncher/Saved/Saves/<name>`, Windows `Saved Games/<name>`, `Documents/<name>`, `Documents/My Games/<name>`, `AppData/Roaming/<name>`, `LocalAppData/<name>/Saved/SaveGames`, `LocalLow/<name>` and bounded 1-level `LocalLow/<developer>/<name>`, plus Linux `xdg_data/<name>` and `xdg_config/<name>`. The database is parsed once per cache location and shared in memory. Steam/GOG IDs, exact normalized titles/aliases and unambiguous install-directory names identify games; fuzzy matching is intentionally excluded.
- `coldshelf-core::cloud_conflict` performs read-only, no-follow local cloud-sync inspection during save restore preview (for both shelf archives and independent save backups): it parses Steam `remotecache.vdf` (tracked `remote` + AutoCloud roots and non-`1` `syncstate`) & `localconfig.vdf` (`CloudEnabled`), Ubisoft `settings.yaml` & `.upload`/`.metadata`, Xbox `wgs`/`containers.index`, OneDrive/Nextcloud/Dropbox folder paths, Windows NTFS Cloud Filter / offline attributes (`symlink_metadata` without file hydration), Ludusavi `cloud` flags, and running launcher/sync processes passed from `src-tauri` via `sysinfo`. `CloudConflictReport.remote_server_checked` is always `false`; the frontend `CloudConflictPanel` (`SaveRestore` + `GameSaveBackups`) surfaces all detected signals/evidence and requires an explicit decision (confirm risk or redirect to a separate folder).
- The core resolves native Windows/Linux placeholders and OS/store conditions, returning only existing candidate files/folders. Database-controlled and heuristic descendants use capability-relative, no-follow traversal; absolute manifest paths, traversal, symlinks/reparse points, broad root selections and unsupported constructs are rejected with warnings. Database scanning is bounded to 50,000 visited nodes, depth 32 and 256 candidates; the combined report also caps candidates at 256. Wine/Proton prefixes, Windows Registry entries, and unsupported rule entries remain out of scope and emit warnings.
- Discovered paths stay labeled as unverified candidates until explicitly added/confirmed by the user. Users can also persist verified save locations in SQLite (`verified_save_locations`, allowed in `snapshot_personal_artwork_references`); `SaveSelector` surfaces missing verified paths, unverified candidates, and absent locations even while collapsed.
- `coldshelf-core::save_backups` manages independent, immutable, timestamped save backup snapshots (`coldshelf-save-backup.toml` v1.0) under the app data directory (`save_backups`, or `AppSettings.saveBackupsDir`), sharing the same BLAKE3 preview-token, safety-copy, and hard-link restore primitives as `restore::saves` without modifying game archives.
- Only `update_save_location_database_cmd` contacts the fixed HTTPS upstream manifest endpoint, with time/size limits and no local game/path payload. YAML is validated before an atomic cache replacement; errors preserve the old database and are returned explicitly. Compressed cache expansion/downloads are limited to 32 MiB. The bundled snapshot is used when no update cache exists; a corrupt cache is reported, not silently treated as a successful fallback. Upstream license/provenance notices ship as desktop resources.

### 3.7 Application Backup Lifecycle (`application_backup`, `application_restore`, `scheduled_backup`)
- `src-tauri/src/application_backup.rs`, `application_restore.rs`, and `scheduled_backup.rs` manage standalone `.coldshelf-backup` v1 archives of `catalog.sqlite`, sanitized `settings.json`, and `personal_artwork/` (including history), explicitly excluding game files, game archives, save files/backups, account links, OAuth tokens, and keyring credentials (see [SPEC.md Section 11](./SPEC.md#11-application-data-backup-format-coldshelf-backup-v1-retention-invariants--optional-encryption-evaluation)).
- **Space & Recoverability Guards:** Backup creation, scheduled runs, and pre-launch restoration pre-check `try_free_bytes_for_path` against estimated size + `16 MiB` headroom before touching staging or output paths. Failed scheduled attempts update `scheduled-backup-state.json` without overwriting `scheduled-backup.json` (`lastPath` / `lastAt`).
- **Opt-In Retention & Recovery Rehearsal:** `ScheduledBackupRetentionPolicy` defaults to `enabled = false`, requires explicit preview + confirmation to turn on, resets to disabled whenever scheduling is turned off or application data is restored, only evaluates strict `ColdShelf-<YYYYMMDDTHHMMSSZ>-<uuid>.coldshelf-backup` files, and always retains at least one verified recoverable backup. `rehearse_recovery` verifies SQLite `PRAGMA integrity_check`, schema migration/open in an isolated temp sandbox, personal artwork hash reconstruction, account exclusion, and restore space sufficiency (with optional export to an empty, non-overlapping disposable folder) without modifying live data.

### 3.8 Archive Health Dashboard & Optional Periodic Verification (`periodic_verification`)
- `src-tauri/src/periodic_verification.rs` and `src/components/settings/PeriodicVerificationSettings.tsx` provide explicit opt-in scheduled payload verification (`PeriodicVerificationPolicy`: `enabled: false`, `intervalDays: 30` [`1..=365`], `maxArchivesPerRun: 3` [`1..=50`], `includeParityScan: false`).
- Verification batches acquire `periodic-verification.lock`, persist outcomes atomically to `periodic-verification-state.json`, defer automatically when `AppState::has_active_jobs()` is true (`deferredReason: "active_jobs"`), prioritize never-verified / oldest-verified archives via `ColdShelfCatalog::last_archive_verification_fallback`, never count unverified/offline archives as `Healthy`, and reset `enabled = false` when application backups are created or restored.
- `ArchiveHealthDashboard.tsx` complements periodic checks with filterable explicit health badges, on-demand `verifyArchive` payload verification, and confirmation-gated per-volume `repairShelfVolume` repair + automatic re-scan that leaves unrelated archives unmodified.

## 4. Tauri v2 IPC Contract (`src-tauri` <-> `src/`)

### 4.1 Commands (`invoke`)

| Phase | Command Name | Request Args | Return Type | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| **0** | `get_app_info` | *(none)* | `AppInfo` | Returns app/core/spec versions and OS platform. |
| **1** | `scan_installed_games` | `ScanOptions` | `GameEntry[]` | Scans Steam, GOG, Epic, and configured manual folders. |
| **1** | `advise_media` | `{ gamePath: string, compressionLevel: number }` | `MediaAdvisorReport` | Estimates compressed size and ranks media options. |
| **1** | `start_archive_job` | `ArchiveJobRequest` | `{ jobId: string }` | Starts background archive/split/ISO job. |
| **2.17** | `discover_save_candidates_cmd` | `{ game }` | `SaveDiscoveryReport` | Read-only local database/heuristic candidates across Steam and non-Steam stores, database status, matched title and coverage warnings; no network request or automatic selection. |
| **2.17** | `update_save_location_database_cmd` | *(none)* | `SaveDatabaseStatus` | Explicit public manifest download, validation and atomic local cache replacement; the UI rescans after success. |
| **2.17** | `list_verified_save_locations_cmd` / `add_verified_save_location_cmd` / `remove_verified_save_location_cmd` | `{ gameKey, path? }` | `VerifiedSaveLocation[]` / `VerifiedSaveLocation` / `bool` | Lists (with live disk presence check), persists, or forgets user-verified save paths per game in SQLite without deleting save files. |
| **2.17** | `default_save_backups_dir_cmd` / `create_save_backup_cmd` / `list_save_backups_cmd` / `delete_save_backup_cmd` | `{ game?, savePaths?, label?, backupPath?, expectedBackupId?, backupRoot? }` | `string` / `SaveBackupVersionSummary` / `SaveBackupVersionSummary[]` / `void` | Creates, lists, and explicitly deletes immutable timestamped save backup snapshots independent of game archives. |
| **2.17** | `create_original_save_backup_directory_cmd` / `preview_save_backup_restore_cmd` / `restore_save_backup_cmd` | `{ backupPath, index, expectedBackupId?, target?, expectedToken? }` | `string` / `SaveRestorePreview` / `SaveRestoreResult` | Prepares original folder (if missing), verifies BLAKE3 + conflicts + local `CloudConflictReport` signals (`sysinfo` process + client metadata + OS/NTFS sync checks), and safely restores a chosen backup version with safety copies and operation notice logging. |
| **1** | `start_restore_job` | `RestoreJobRequest` | `{ jobId: string }` | Starts background verify & restore job. |
| **2.18** | `preview_game_restore_cmd` | `{ path, target }` | `GameRestorePreview` | Read-only checksum-list conflict snapshot, space check, and `RestoreRecoveryPreflight` filesystem capability report; does not modify destination or verify archive payload. |
| **2.18** | `list_restore_operations_cmd`, `acknowledge_restore_operation_cmd`, `rollback_restore_operation_cmd`, `resume_restore_operation_cmd` | none / `{ id }` | `RestoreOperation[]` / `void` / `RestoreRecoveryOutcome` | Persists durable game and save restore state (`restore-operations/<id>.json` + `.coldshelf-op-<id>/`) across errors or process interruption; supports safe same-filesystem rollback and verified-stage resume, explicit unsupported-filesystem reporting, and manual dismissal. |
| **2.19** | `get_offline_play_attestation_cmd`, `set_offline_play_attestation_cmd` | archive path and ID, plus explicit report flag for writes | `string \| null` | Local, user-reported offline tests are keyed by canonical archive location and ID; ColdShelf does not verify the reported test. |
| **2.19** | `list_save_sets_cmd` | `{ path, expectedArchiveId? }` | `SaveSetSummary[]` | When supplied, the expected ID is checked against the manifest read for the save-set list; a mismatch is reported instead of attributing another archive's saves to the inspected archive. |
| **2.17** | `create_original_save_directory_cmd` | `{ path, index, expectedArchiveId }` | `string` | On explicit request, checks archive identity and creates the original directory save target if its parent exists; save restoration still requires preview and confirmation. |
| **2.22** | `discover_sibling_volumes_cmd` | `{ path }` | `VolumeDiscoveryReport` | Checks conventional sibling manifests and reports undiscovered volumes and errors without verifying payloads. |
| **2.22** | `get_periodic_verification_status_cmd`, `run_periodic_verification_now_cmd` | *(none)* | `PeriodicVerificationStatus` | Reads durable `periodic-verification-state.json` counts/entries or runs one bounded verification batch respecting `maxArchivesPerRun`, `includeParityScan`, and active-job deferral. |
| **2.23** | `find_archive_copies_cmd` | `{ archiveId }` | `ArchiveCopySearchResult` | Searches registered folders and connected removable volumes by ID, returning per-location historical verification (`NeverVerified` / `VerifiedHistorical` / `StaleHistorical > 90d`), `ArchiveLocationMetadata` (device/folder/sync/network kind, `remoteVerified: false`), `ArchiveCopiesSummary`, and folder errors. |
| **2.23** | `remember_archive_location_cmd`, `list_remembered_archive_locations_cmd`, `forget_archive_location_cmd` | archive ID and path for writes; archive ID for listing | `void` / `RememberedArchiveLocation[]` | Stores, explicitly checks (`Matching` / `Unavailable` / `Changed` + `CopyVerificationStatus` + `ArchiveLocationMetadata`), or forgets catalog location records without deleting archive files. |
| **2.21** | `rehearse_application_backup_cmd`, `preview_scheduled_backup_retention_cmd` | `{ path, outputDir? }` / `{ policy }` | `BackupRecoveryRehearsal` / `RetentionPreview` | Rehearses full SQLite + artwork + settings restore in an isolated sandbox (and optional empty non-overlapping disposable folder) without touching live data; previews scheduled backup retention pruning counts and reclaimable bytes. |
| **1** | `confirm_volume_swap` | `{ jobId: string, volumePath: string }` | `void` | Resumes paused multi-volume restore with next mounted volume path. |
| **1** | `cancel_job` | `{ jobId: string }` | `void` | Signals cooperative cancellation to active job. |
| **1** | `list_storage_devices` | *(none)* | `StorageDevice[]` | Lists mounted drives/volumes and detected ColdShelf archives. |
| **1** | `inspect_archive_folder_cmd` | `{ path }` | `StorageDevice` | Validates an existing archive folder and reports its owning volume capacity. |
| **1** | `archive_available_cmd` | `{ path }` | `boolean` | Checks whether an archive manifest or ISO is locally accessible. |
| **1** | `inspect_coldshelf_media` | `{ path: string }` | `ArchiveManifestDto` | Parses `coldshelf.toml` at a given root path. |
| **1** | `get_settings` / `save_settings` | `AppSettings` | `AppSettings` | Persists language, store overrides and temp dir; the legacy compression field is retained for compatibility. |
| **2.1** | `get_unified_library` | *(none)* | `UnifiedGameEntry[]` | Merges installed games, SQLite shelf archives, and linked cloud-owned titles. |
| **2.1** | `recommend_best_fit_cmd` | `{ gamePath, compressionLevel }` | `BestFitRecommendation` | Returns Advisor estimate + dynamically classified Best-Fit connected removable drive. |
| **2.2** | `get_linked_accounts` / `get_oauth_urls` | *(none)* | `LinkedAccountInfo[]` / `OAuthConfigUrls` | Lists linked store status (`syncStatus`, `lastSyncedAt`, `lastSyncAttemptAt`, zero secrets) and OAuth authorization URLs. |
| **2.2** | `link_steam_account` / `link_gog_account` / `link_epic_account` | `{ credentials / code }` | `LinkedAccountInfo` | Stores secrets in OS keyring and syncs owned library into SQLite catalog. |
| **2.2** | `sync_amazon_library` / `sync_all_accounts` / `unlink_account` | `{ store? }` | `LinkedAccountInfo[]` / `void` | Refreshes owned library entries (persisting `Failed`/`Expired`/`Partial` statuses without wiping cached games) or invalidates operations and clears credentials from OS keyring. |
| **2.5** | `get_catalog_stats_cmd` | *(none)* | `CatalogStats` | Aggregates shelf archive counts, raw vs compressed savings, and parity/health coverage. |
| **2.5** | `list_archive_extras_cmd` | `{ volumeOnePath }` | `ExtraFileEntry[]` | Lists optional manuals, maps, screenshots, and artwork bundled in `.coldshelf/extras/` or `.coldshelf/artwork/`. |
| **2.5** | `read_archive_extra_preview_cmd` | `{ volumeOnePath, relativePath }` | `ExtraPreviewDto` | Reads safe text or base64 data URL preview from a directory archive or `Disk1.iso`. |
| **2.5** | `read_local_image_data_url_cmd` | `{ path }` | `string \| null` | Encodes a local cached artwork image to a data URL for Canvas ambient palette sampling. |
| **2.6** | `plan_vault_bundles_cmd` | `{ targetMountPath, anchorGameKey?, compressionLevel }` | `VaultBundlePlan` | Computes bundle scenarios using the selected drive or folder's available capacity. |
| **2.6** | `start_vault_archive_job` | `VaultArchiveJobRequest` | `{ jobId: string }` | Validates the target and sequentially packs selected games into a Multi-Game Vault. |
| **2.6** | `inspect_coldshelf_vault_cmd` | `{ path }` | `VaultSummary` | Parses `coldshelf-vault.toml` and returns contained game entries. |
| **2.7** | `start_metadata_enrichment_cmd` | `{ forceRefresh? }` | `number` | Starts background 3-tier keyless metadata & artwork resolution, emitting `coldshelf://metadata-updated` progressively. |
| **2.7** | `get_game_metadata_cmd` | `{ gameKey }` | `GameRichMetadata \| null` | Reads cached rich metadata and local artwork paths for a game key from SQLite. |
| **2.9** | `start_store_webview_login_cmd` | `{ store }` | `void` | Opens an isolated secondary `WebviewWindow` (`data_directory` scoped per store) for direct first-party login. |
| **2.9** | `sync_single_account_cmd` | `{ store }` | `LinkedAccountInfo` | Refreshes owned titles for a single linked store account via OS keyring, persisting classified `syncStatus` (`Complete`/`Partial`/`Failed`/`Expired`) while preserving complete cached data on failure. |
| **2.9** | `resolve_single_game_metadata_cmd` | `{ title, store, storeAppId, installPath? }` | `GameRichMetadata` | Synchronously hydrates missing cover/hero/logo/description metadata for Print Studio game selection. |
| **2.9** | `default_print_output_dir_cmd` / `next_catalog_number_cmd` | *(none)* | `string` | Returns persistent `Documents/ColdShelf/PrintStudio` path (or configured override) and next `#ID`. |
| **2.9** | `extract_box_art_palette_cmd` / `generate_qr_matrix_cmd` | `{ imagePath }` / `{ payload }` | `BoxArtPalette` / `QrMatrixDto` | Computes WCAG-compliant artwork palette and shared SVG/PDF vector QR matrix. |
| **2.9** | `save_print_design_cmd` / `list_saved_print_designs_cmd` / `delete_print_design_cmd` | `{ design, pdfPath? }` / `{ designId }` | `SavedPrintDesign` / `SavedPrintDesign[]` / `bool` | Full SQLite CRUD for Print Studio `print_designs` history gallery. |
| **2.9** | `export_box_art_pdf_cmd` / `open_path_in_os_cmd` / `reveal_path_in_folder_cmd` | `BoxArtExportRequest` / `{ path }` | `BoxArtExportResult` / `void` | Exports UTF-8 300 DPI vector PDF to persistent folder, records design, and opens PDF or OS file explorer. |
| **2.10** | `search_metadata_candidates_cmd` / `apply_metadata_match_cmd` | `{ query, store? }` / `{ gameKey, candidate }` | `MetadataSearchCandidate[]` / `GameRichMetadata` | Searches scored multi-source metadata providers and locks user-chosen match (`user_locked = true`). |
| **2.10** | `log_frontend_error_cmd` | `{ source, message, stack? }` | `void` | Appends frontend ErrorBoundary / unhandled exceptions to rotating `coldshelf.log`. |
| **2.12** | `get_grouped_library_cmd` | *(none)* | `GroupedGameEntry[]` | Groups `UnifiedGameEntry` items via multi-tier Duplicate Hider & configured store priority order. |
| **2.12** | `unmerge_duplicate_copy_cmd` / `reset_dedup_exclusions_cmd` / `list_dedup_exclusions_cmd` | `{ gameKey }` / *(none)* | `string[]` / `number` / `string[]` | Persists or clears user "Split Duplicate" overrides in SQLite `dedup_exclusions`. |
| **2.14** | `save_studio_snapshot_png_cmd` | `{ fileName, pngBase64, outputDir? }` | `StudioSnapshotResult` | Saves high-resolution 3D viewer PNG snapshots directly to `Documents/ColdShelf/PrintStudio/Snapshots/`. |
| **2.14** | `export_case_stl_cmd` | `StlExportRequest` | `StlExportResult` | Exports 1:1 millimeter Z-up STL; full case mode uses supplied body/lid assets plus a selected modular holder. |
| **2.15** | `build_box_art_scene_cmd` | `{ design, includePrintMarks, options? }` | `BoxArtScene` | Runs the Single-Source Vector Scene IR builder in-memory (zero disk writes) for 2D SVG and 3D texture rasterization. |
| **2.15** | `get_physical_specs_cmd` | *(none)* | `PhysicalSpecsCatalog` | Exposes the authoritative millimeter geometry catalog (`physical_specs.rs`). |
| **2.15** | `open_external_url_cmd` | `{ url }` | `void` | Validates HTTPS scheme/host and opens official external attribution links (e.g. `https://meganss.com.tr`) safely via `open_target_safely`. |
| **2.16** | `get_cached_grouped_library_cmd` | *(none)* | `GroupedGameEntry[]` | Reads SQLite cached catalog immediately with zero disk scan for instant startup rendering. |
| **2.16** | `set_window_visibility_cmd` | `{ visible }` | `void` | Updates `WatcherControl` visibility state to throttle background polling when minimized/hidden and wake immediately on focus regain. |
| **2.16** | `open_game_in_store_cmd` | `{ store, appId, installed, installPath?, executableRelPath? }` | `StoreHandoff` | Cross-platform (Windows/Linux) store URI/client launcher, local GOG/Manual/Emulator executable runner, and graceful HTTPS `storeWebFallback` dispatcher. |
| **2.24** | `list_emulator_presets_cmd`, `preview_emulator_profile_scan_cmd` | *(none)* / `{ profile }` | `EmulatorPreset[]` / `EmulatorProfileScanPreview` | Lists built-in emulator presets (OS support, firmware & core metadata) and performs read-only ROM/folder discovery diagnostics. |
| **2.24** | `pick_emulator_executable_cmd`, `pick_emulator_core_cmd`, `pick_emulator_rom_file_cmd` | `{ initialDir? }` | `string \| null` | Native file pickers for standalone emulator executables, libretro cores (`.dll`/`.so`/`.dylib`), and alternate ROM/disc files. |
| **2.24** | `get_emulator_game_config_cmd`, `save_emulator_game_config_cmd`, `clear_emulator_game_config_cmd`, `preview_emulator_launch_cmd` | `{ gameKey, config?, installPath?, draftOverride? }` | `EmulatorGameLaunchOverride \| null` / `bool` / `ResolvedEmulatorLaunch` | Manages per-game SQLite `emulator_game_configs` overrides and resolves exact shell-free argv + working directory previews without launching. |
| **2.25** | `list_game_launch_actions_cmd`, `save_game_launch_action_cmd`, `delete_game_launch_action_cmd`, `preview_game_launch_action_cmd`, `run_game_launch_action_cmd`, `pick_game_action_executable_cmd`, `pick_game_action_working_dir_cmd` | `{ gameKey, action?, actionId?, installPath?, initialDir? }` | `GameLaunchAction[]` / `ResolvedGameLaunchAction` / `GameActionLaunchResult` / `string \| null` | Manages per-game SQLite `game_launch_actions`, previews resolved argv/cwd commands, and launches tools/alternate binaries directly without a shell alongside store/emulator handoffs. |
| **2.25** | `get_activity_tracking_config_cmd`, `save_activity_tracking_config_cmd`, `clear_activity_tracking_config_cmd`, `pick_activity_relative_executable_cmd` | `{ gameKey, config?, allowLauncher? }` | `LocalActivityTrackingStatus` / `string \| null` | Reads, saves, resets, and validates per-game SQLite `local_activity_configs` rules (`Automatic`, `DirectOnly`, `LauncherToChild`, bootstrap launcher, additional/ignored executables, external children) while preserving backward-compatible `local_activity_executables` sync. |
| **2.29** | `pick_theme_import_cmd`, `export_theme_cmd` | *(none)* / `{ name, author?, tokens }` | `ThemeImportPreview \| null` / `string \| null` | Opens a JSON picker and strictly parses a data-only `coldshelf-theme` v1 file (64 KiB cap, schema, SHA-256 integrity, WCAG contrast) into an unsaved preview, or validates tokens and writes an export. Saving still goes through `save_settings`, which validates `AppSettings.appearance`. |
| **2.30** | `pick_theme_package_import_cmd`, `install_theme_package_cmd`, `uninstall_theme_package_cmd`, `load_theme_package_runtime_cmd`, `export_theme_sdk_starter_cmd`, `remove_trusted_theme_key_cmd` | `{ sourcePath?, enableCodeThemes?, trustSignerKey?, signerLabel?, target?, themeId?, keyId?, name?, author?, withComponent? }` | `ThemePackageImportPreview \| null` / `AppSettings` / `ThemePackageRuntimePayload \| null` / `string \| null` | Preview, atomic verified install, uninstall, on-load re-verified runtime payload loading, starter project scaffolding, and trusted Ed25519 key management for `.cstheme` v2 packages. Paired with the CSP-isolated `coldshelf-sdk://` custom URI scheme handler in `src-tauri/src/lib.rs` (serving `sdk-bridge.js` and verified sandbox HTML). |
| **2.16** | `link_playstation_npsso_cmd` | `{ npsso }` | `LinkedAccountInfo` | Experimental PlayStation (Beta) linking via raw NPSSO token or `ssocookie` JSON fallback (`gamelist/v2` + `trophy/v1` paginated catalog-only sync). |
| **2.16** | `update_installation_kind` / `latest_deb_update_version` / `install_deb_apt_update` | *(none)* | `string` / `string?` / `void` | Detects desktop packaging mode (`windows`, `appimage`, `deb`, `unsupported`) and checks/applies signed APT updates on Debian packages. |

### 4.2 Event Streams (`listen`)

| Event Name | Payload Shape | Trigger |
| :--- | :--- | :--- |
| `coldshelf://archive-progress` | `{ jobId, phase, currentFile, bytesProcessed, totalBytes, bytesPerSec, etaSeconds, currentVolume, totalVolumes }` | Periodic (~100ms) during archive/ISO generation. |
| `coldshelf://restore-progress` | `{ jobId, phase, currentFile, bytesProcessed, totalBytes, bytesPerSec, etaSeconds, verifiedFiles }` | Periodic (~100ms) during verification & extraction. |
| `coldshelf://volume-swap-required` | `{ jobId, archiveId, gameTitle, expectedVolumeIndex, totalVolumes }` | When multi-volume restore needs next disc/drive. |
| `coldshelf://media-mounted` | `{ mountPath, label, freeBytes, totalBytes, manifest?: ArchiveManifestSummary, vault?: VaultSummary }` | Removable drive, single-game ISO, or Multi-Game Vault mounted (watcher). |
| `coldshelf://media-removed` | `{ mountPath }` | Removable drive or ISO unmounted/ejected. |
| `coldshelf://metadata-updated` | `{ gameKey, metadata, completed, total }` | Progressive background completion of keyless metadata/artwork enrichment. |
| `coldshelf://scheduled-backup-status` | `()` | Triggered when background scheduled backup or status state updates. |
| `coldshelf://periodic-verification-status` | `PeriodicVerificationStatus` | Emitted when background or on-demand periodic archive verification completes or defers. |
| `coldshelf://account-auth-result` | `{ store, status, account?, message? }` | Direct Webview store login completion, cancellation, error, or Amazon local fallback. |
| `coldshelf://account-sync-progress` | `{ store, stage, fetchedCount, totalEstimated?, currentPage?, message? }` | Real-time pagination/fetching progress during store account library sync. |

### 4.3 Rust <-> TypeScript IPC Type Contract Synchronization, Zero-Mock Production Boundary & Capabilities (Phase 2.8 & 2.15)
- Shared IPC DTOs, Scene IR primitives, and `PhysicalSpecsCatalog` in `coldshelf-core` and `src-tauri` derive `ts_rs::TS` behind the default `ts-bindings` feature.
- `src-tauri/tests/ipc_contract.rs` deterministically renders [src/types/generated/ipc-types.ts](./src/types/generated/ipc-types.ts) AND [src/types/generated/physical-specs.json](./src/types/generated/physical-specs.json) (regenerable via `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract`) and fails CI if Rust structs, `physical_specs.rs` millimeter specs (`>= 0.01 mm` drift), or `capabilities/default.json` / `tauri.conf.json` security/brand metadata drift.
- [src/types/ipc.ts](./src/types/ipc.ts) strictly gates browser dev/test fixtures ([src/test/ipcMocks.ts](./src/test/ipcMocks.ts)) behind `import.meta.env.DEV || import.meta.env.MODE === "test"` using dynamic `import(...)`, throwing `IpcBridgeUnavailableError` in production if the Tauri IPC bridge fails so zero mock data enters `dist/assets/*.js`.
- `src-tauri/capabilities/default.json` scopes `core:default`, `core:app:default`, `core:event:default`, `core:path:default`, `core:window:default`, and `core:webview:default` strictly to `"windows": ["main"]`, ensuring isolated `coldshelf-auth-*` secondary windows have zero access to internal IPC commands.
- Production Tauri builds enable `protocol-asset` with `app.security.assetProtocol.scope` covering `$APPCONFIG/cache/**`, `$CONFIG/coldshelf/cache/**`, `$DOCUMENT/ColdShelf/PrintStudio/**`, `**/.coldshelf/artwork/**`, and `**/.coldshelf/extras/**`.

---

## 5. Frontend Architecture (`src/`)

- **Stack:** React 19 + TypeScript (strict mode) + Tailwind CSS v4 + `lucide-react` + `react-i18next`.
- **Localization (`i18n`):**
  - Default language: `en` (`src/i18n/locales/en.json`).
  - First-class secondary language: `tr` (`src/i18n/locales/tr.json`).
  - **Zero hardcoded UI strings** in React components; enforced across all views via `i18n.parity.test.ts`.
- **Modular Library, Wizard, Print Studio & Settings Components (`Phase 2.8`–`2.15`):**
  - `src/components/library/`: `LibraryView.tsx`, `LibraryHeroBanner.tsx`, `LibraryFilterBar.tsx`, `GamePosterCard.tsx`, `CloudConnectBanner.tsx`, `types.ts` (with thin re-export at `src/components/LibraryView.tsx`).
  - `src/components/archive-wizard/`: `ArchiveWizard.tsx`, `DriveAndIsoSelector.tsx`, `VaultPlannerPanel.tsx`, `ExtrasSelector.tsx`, `ArchiveProgressPanel.tsx`, `types.ts`, `index.ts`.
  - `src/components/settings/`: `SettingsView.tsx` (sticky sidebar + instant localized search + 3 grouped sections / 8 categories), `settingsCategories.ts`, `SettingsPrimitives.tsx`, `GeneralSettings.tsx`, `AppearanceSettings.tsx`, `ExperienceSettings.tsx`, `LibrarySettings.tsx`, `MetadataSettings.tsx`, `AccountsSettings.tsx`, `EmulatorProfilesSettings.tsx`, `ArchiveFoldersSettings.tsx`, `StorePathsSettings.tsx`, `ApplicationBackupSettings.tsx`, `ScheduledBackupSettings.tsx`, `PeriodicVerificationSettings.tsx`, `AutostartSettings.tsx`, `AboutSettings.tsx`, `index.ts`.
  - `src/components/print-studio/`: `PrintStudioView.tsx`, `GamePickerSidebar.tsx`, `SavedDesignsGallery.tsx`, `BoxArt3DViewer.tsx`, `boxArtTextureRenderer.ts` (thin SVG-to-Canvas rasterizer over `BoxArtScene`), `physicalModels3d.ts`, `lightingPresets.ts`, `templates.ts`, `layoutMetrics.ts`, `canvas/` (`BoxArtSvgCanvas.tsx`, `SceneSvgRenderer.tsx`, `types.ts`), and `inspector/` (`CustomizationInspector.tsx`, `TemplatePaletteControls.tsx`, `ArtworkFramingControls.tsx`, `TextAndTelemetryControls.tsx`, `LayoutTogglesControls.tsx`, `types.ts`), with thin re-exports at `BoxArtSvgCanvas.tsx` and `CustomizationInspector.tsx`.
  - **Single-Source Scene Pipeline:** `coldshelf-core::print_studio::scene::build_box_art_scene` drives:
    1. **2D SVG Preview:** `build_box_art_scene_cmd` -> `<SceneSvgRenderer />` (with local `requestAnimationFrame` drag preview).
    2. **3D Folded Case Textures:** `build_box_art_scene_cmd` (`includePrintMarks = false`, plus `targetDiscOnly = true` for disc top art) -> `rasterizeScenePanelToCanvas` -> `THREE.CanvasTexture`.
    3. **300 DPI Vector PDF:** `coldshelf-core::print_studio::pdf` iterating `scene.primitives` directly into `krilla` draw calls.
- **Theme Engine & SDK Runtime (`Phase 2.29`–`2.30`, `crates/coldshelf-core/src/themes/`, `src/theme/`):**
  - Core submodules: `mod.rs` (v1 tokens/files & `AppearanceSettings`), `types.rs` (v2 manifest & SDK DTOs), `signing.rs` (Ed25519 via `ring`), `assets.rs` (magic-byte & static SVG validation), `css.rs` (deterministic CSS sanitizer/scoper), `sdk.rs` (declarative AST & sandboxed HTML validators + `SDK_BRIDGE_JS`), and `package.rs` (`.cstheme` pack/inspect/extract/runtime loader/scaffold).
  - `presets.ts` resolves first-party presets, imported custom themes and accent overrides into token, accent and neutral scales.
  - `applyTheme.ts` writes inline CSS custom properties (`--color-amber-*`, `--color-zinc-*`, `--surface-*`, `--text-*`, `--focus-ring`, `--console-*`) and `data-theme`/`data-density`/`data-radius`/`data-ui-scale`/`data-text-scale`/`data-motion` attributes to `<html>`. The build-time PostCSS plugin `textScalePostcss.ts` multiplies absolute `font-size` declarations by `--cs-text-scale` (fallback `1`).
  - `packageRuntime.ts`, `ThemeBackgroundLayer.tsx`, `sdkContext.ts`, `ThemeRuntimeContext.tsx`, and `ThemeComponentHost.tsx` apply verified `.cstheme` v2 CSS/`@font-face`/background layers and render declarative or `sandbox="allow-scripts"` `coldshelf-sdk://` widgets inside fixed slots (`library_header`, `library_footer`, `shelf_header`, `console_banner`) with `ErrorBoundary` isolation, opt-in gating (`codeThemesEnabled`), and instant `themeSafeMode`.
  - `src/index.css` maps these attributes to Tailwind v4 `--spacing`, `--radius-*`, the root font size and animation rules.
  - `App.tsx` applies the desktop or console selection whenever `uiMode` or the settings change. The Obsidian baseline sets no inline variables. See [THEMING.md](./THEMING.md).
- **Console-Inspired Navigation & Visual Polish (`Phase 2.5`–`2.7`):**
  - Keyboard-first focus rings (`focus-visible`) and top console navigation (`Library`, `Cold Storage`, `Physical Shelf`, `Print Box Art`, `Settings`) with slide-over `ArchiveWizard` / `RestoreWizard` hardware drawers.
  - Interactive `useGamepad` + `useInputMode` hooks polling `navigator.getGamepads()` and rendering the adaptive `ConsoleHudFooter.tsx`.
  - Visual/Audio modules: `src/utils/ambientPalette.ts` (HTML5 Canvas RGB sampler driving `--ambient-*` CSS variables), `src/utils/soundFx.ts` (Web Audio API lock-in chime), `src/utils/storeTheme.ts` (`STORE_THEME` / `getStoreButtonTheme` WCAG AA store action styling), `src/utils/libraryDiff.ts` (`mergeGroupedLibraryDiff` / `patchGroupedMetadataDiff`), bounded LRU `src/utils/artworkCache.ts` (`MAX_CONCURRENT_READS = 3`, max 240 entries), `src/components/StoreIcon.tsx`, `src/components/StatsHeroStrip.tsx`, `src/components/ShelfView.tsx` (CSS 3D `rotateY` case inspector), `src/components/GameDetailModal.tsx` (interactive game detail drawer with store-themed Launch/Install actions, multi-store copy switcher, and split duplicate override), `src/components/FixMetadataModal.tsx`, `src/components/MediaRitualOverlay.tsx`, and `src/components/ExtrasViewer.tsx`.
  - Low-hardware rendering optimizations: visibility-aware timer/RAF pausing (`useGamepad`, `useInputMode`, `LibraryView`), `React.memo` on hero/filter/stats/card components, CSS `content-visibility: auto`, and progressive grid windowing (`60` initial + `48` incremental cards with `IntersectionObserver` + manual fallback button).

---

## 6. Future Extension Hook Points (Phase 2 & Phase 3 — Not Implemented in Phase 1)

All Phase 1 structs and traits leave clean seams for later phases without refactoring core pipelines:

| Future Feature | Phase | Architectural Seam |
| :--- | :--- | :--- |
| **SteamGridDB Artwork & PDF Box Art Studio** | Phase 2 | Optional `ArtworkProvider` trait in `coldshelf-core` + `[extensions.artwork]` in `coldshelf.toml`; PDF generator consumes `ArchiveManifest` DTOs. |
| **Sync-Back Delta Updates (Writable Media)** | Phase 2 | `DeltaSyncEngine` reads `.coldshelf/checksums.b3` vs current SSD files to emit delta patches onto writable USB/SD/HDD media. |
| **PAR2 Parity & Bit-Rot Scanner** | Phase 2 | Optional `ParityProvider` hook post-archive writing `.coldshelf/par2/` and `[extensions.par2]`; scheduled CLI/UI health verification. |
| **RFID/NFC Physical Shelf Dock** | Phase 3 | `HardwareTriggerSource` trait in `src-tauri` listening to Serial/HID tags mapped to `archive_id` -> opens Restore Wizard automatically. |
| **Direct Optical Disc Burning** | Phase 3 | `OpticalBurner` trait consuming `Disk1.iso`, `Disk2.iso` produced by Phase 1's `iso` module (Windows IMAPI2 / Linux `xorriso`/`growisofs`). |
| **Playnite / Decky Loader Bridges** | Phase 3 | Thin IPC/CLI wrappers over `coldshelf-cli --json` subcommands. |

## 7. Phase 2.27 Playnite Interoperability Boundary

- Playnite interoperability is an assessment, not an executable import/sync/extension contract. ColdShelf does not load or execute `.dll` plugins, themes or scripts and does not expose a general extension permission model.
- Any future import is source-read-only and user-confirmed. It accepts portable library candidates as drafts, re-resolves machine-local paths explicitly, preserves ColdShelf personal metadata and Fix Match identities, and does not inherit Playnite account credentials or plugin-owned fields.
- Absolute Windows paths, internal database IDs, dynamic expressions and plugin-specific schemas remain unsupported or re-resolvable rather than silently portable. Current store/manual/emulator and Phase 2.25 launch surfaces are not a Playnite bridge.
- The Phase 3 Playnite / Decky Loader external-launcher bridge remains outside the implemented boundary until separately designed, security-reviewed, implemented and validated.
