# ColdShelf Master Roadmap (`ROADMAP.md`)

> **Mandatory Verification Rule:** Never mark a task `[x]` until its code compiles cleanly and passes its verification gates (`cargo test`, `cargo clippy`, `npm run typecheck`, `npm run build`). Every milestone update must also be logged in [PROGRESS.md](./PROGRESS.md).
> For real-account, removable-media, restore-safety, and network checks in Phases 2.17–2.23, follow the [manual testing guide](./MANUAL_TESTING.md); fixture-based CI does not replace those gates.

---

## Phase 0 — Foundation, Governance & Specifications

- [x] Initialize monorepo structure (`Cargo.toml` workspace, `coldshelf-core`, `coldshelf-cli`, Tauri v2 + React + TS + Tailwind).
- [x] Author [LICENSE](./LICENSE) (Source-Available / All Rights Reserved — PR-only contribution) and [CONTRIBUTING.md](./CONTRIBUTING.md) (with Contributor License Grant & clean-room policy).
- [x] Author [SPEC.md](./SPEC.md) (formal `coldshelf.toml` v1.0 schema, multi-volume rules, `checksums.b3` format, FAT32/ISO 2 GiB chunking rule, split ISO naming).
- [x] Author [ARCHITECTURE.md](./ARCHITECTURE.md) (crate boundaries, Tauri IPC API, event streams, clean-room store adapter contracts, Phase 2/3 extension hooks).
- [x] Initialize `ROADMAP.md` (granular Phases 0–3) and [PROGRESS.md](./PROGRESS.md).
- [x] Configure `react-i18next` with complete `en.json` and `tr.json` scaffolding and a working `EN / TR` language switcher.
- [x] Verify clean Rust workspace build & checks (`cargo check --workspace`, `cargo test --workspace`, `cargo clippy --workspace`) *(Verified in Linux Docker container `dijitalmiras-dev`)*.
- [x] Verify clean TypeScript & Vite frontend build (`npm run typecheck` / `tsc --noEmit` and `npm run build`).

---

## Phase 1 — MVP (Core Cold Storage, Multi-Store, Split ISO & GUI)

### 1.1 Store Detection Engine (`coldshelf-core::stores`)
- [x] Implement clean-room Steam library & game scanner (`libraryfolders.vdf` + `appmanifest_<appid>.acf`) for Windows & Linux/Steam Deck.
- [x] Implement clean-room GOG scanner (`goggame-*.info` + registry/standard paths) for Windows & Linux.
- [x] Implement clean-room Epic Games scanner (`LauncherInstalled.dat`, `.egstore`, `.item` manifests) for Windows & Linux.
- [x] Implement Manual / DRM-Free folder adapter (custom title, executable relative path, version tag).
- [x] Unit tests with fixture manifests for Steam VDF/ACF, GOG `.info`, Epic `.item`, and manual folders.

### 1.2 Smart Media Advisor (`coldshelf-core::advisor`)
- [x] Implement fast directory traversal, extension entropy classification, and stratified Zstd level-1 sampling.
- [x] Implement ranked media recommendation engine (`CD-700`, `DVD-5`, `DVD-9`, `BD-25`, `BD-50`, and `8 GB`..`1 TB` USB/MicroSD/HDD).
- [x] Unit tests verifying size bounds, incompressible vs compressible ratio estimation, and preset counts.

### 1.3 Archiver & Multi-Volume Splitter (`coldshelf-core::archive`)
- [x] Implement streaming `tar` + `zstd` packer with configurable compression level.
- [x] Generate `.coldshelf/checksums.b3` (per-file) and `.coldshelf/volumes.b3` (per-chunk) BLAKE3 manifests + `stream_blake3`.
- [x] Implement FAT32/ISO-safe chunk splitting (`<= 2 GiB` chunks) across single-drive and multi-volume budgets.
- [x] Implement `coldshelf.toml` v1.0 writer per volume + `.coldshelf/store_snapshot/` preservation.
- [x] Implement progress callbacks (`bytesProcessed`, speed, ETA) and cooperative cancellation (`AtomicBool`).

### 1.4 Pure-Rust Split ISO Builder (`coldshelf-core::iso`)
- [x] Implement pure-Rust ISO 9660 image builder with Joliet UCS-2 Level 3 support (no physical optical drive required).
- [x] Emit sequential `Disk1.iso`, `Disk2.iso`, ... matching `cd_700`, `dvd5`, `dvd9`, `bd25`, `bd50`, and `custom` capacity budgets.
- [x] Verify generated ISOs contain valid `coldshelf.toml`, `.coldshelf/`, and `payload/` layouts.

### 1.5 Restorer & Store Injection (`coldshelf-core::restore`)
- [x] Detect `coldshelf.toml` on mounted drives, folders, or mounted ISOs and validate `spec_version`.
- [x] Verify chunk BLAKE3 digests before/during streaming `zstd -> tar` extraction; enforce path traversal safety.
- [x] Implement interactive multi-volume swap state machine (`Volume 1` -> `Volume 2` -> ...).
- [x] Verify extracted files against `.coldshelf/checksums.b3`.
- [x] Implement post-restore store registration: Steam `.acf` generation + `steam://validate/<appid>` trigger, GOG standalone restore, Epic registration/guidance, Manual restore.

### 1.6 Removable Media Watcher (`src-tauri`)
- [x] Implement cross-platform removable media & mounted ISO watcher emitting `coldshelf://media-mounted` and `coldshelf://media-removed`.
- [x] Wire all Phase 1 Tauri IPC commands (`scan_installed_games`, `advise_media`, `start_archive_job`, `start_restore_job`, `confirm_volume_swap`, `cancel_job`, `list_storage_devices`, `inspect_coldshelf_media`, `get_settings`, `save_settings`).

### 1.7 Standalone CLI (`coldshelf-cli`)
- [x] Implement `coldshelf scan` (JSON & human table output).
- [x] Implement `coldshelf advise <game-path>`.
- [x] Implement `coldshelf pack` (single drive, multi-volume, and `--iso <preset>` modes).
- [x] Implement `coldshelf verify <archive-path>`.
- [x] Implement `coldshelf restore <archive-path> --target <ssd-path>`.

### 1.8 Tauri v2 Desktop / Console UI (`src/`)
- [x] **Installed Games Library View:** Filter by store, sort by size/title, search bar, one-click "Archive to Cold Storage".
- [x] **Storage Devices & Mounted ColdShelf Media View:** Live mounted drives, auto-detected ColdShelf media cards, one-click "Restore to SSD".
- [x] **Archive Wizard:** Target drive vs Split ISO preset selector, live Media Advisor recommendations, compression level selector, live progress/speed/ETA & cancel button.
- [x] **Restore Wizard:** Target SSD/Steam library selector, live BLAKE3 verification & extraction progress, multi-volume swap prompt dialog.
- [x] **Settings View:** Language (`EN/TR`), custom Steam/GOG/Epic library paths, temp directory, default Zstd compression level.
- [x] Enforce 100% `react-i18next` coverage (`en.json` & `tr.json`) + full keyboard & Gamepad API navigation.

### 1.9 Phase 1 End-to-End Verification
- [x] Round-trip `pack -> verify -> restore` integration tests (single volume, multi-volume chunks, and Split ISO `Disk1.iso`/`Disk2.iso`).
- [x] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run typecheck`, `npm run build` all passing cleanly.

---

## Phase 2 — Amazon Games, Strict Storage Policy, Account Sync, Print Studio & Bit-Rot Protection

### Phase 2.1 — Amazon Games Adapter, Strict Dynamic Removable Storage Policy & Unified Library State
- [x] **Amazon Games Local Scanner (`coldshelf-core::stores::amazon`):** Clean-room parser for Windows Amazon Games local SQLite databases (`GameInstallInfo.sqlite` / `ProductDetails.sqlite`) to detect installed Amazon Games titles, install paths, IDs, and sizes, plus safe standalone restore support.
- [x] **Dynamic Storage Enforcement (`coldshelf-core::storage` & `src-tauri`):** Classifies storage with OS hardware and partition APIs, blocks fixed-drive roots and unsafe device classes, and supports explicitly selected local fixed-disk subfolders.
- [x] **Registered Local Archive Folders:** Add multiple folders in Settings, choose temporary folders for individual single-game or Vault jobs, discover their archives, and preserve missing fixed-disk records during synchronization.
- [x] **Best-Fit Single-Media Recommender (`coldshelf-core::advisor` + Archive Wizard UI):** Automatically pick and highlight the smallest eligible connected removable volume with enough free space for the compressed archive (+ overhead margin), lock ineligible internal fixed drives, and show purchase/Split ISO fallback when none fits.
- [x] **Unified Game Status Model & Local Catalog (`coldshelf-core::catalog`):** SQLite ColdShelf Catalog tracking `Installed`, `ArchivedOnShelf`, and `OwnedCloudOnly` states per game.

### Phase 2.2 — Optional Store Account Linking (Full Owned Library Sync)
- [x] **Secure Credential Storage (`coldshelf-core::accounts::keyring_store`):** Store OAuth tokens and API keys in OS-native keyrings (`keyring` crate — Windows Credential Manager / Linux Secret Service) with zero plaintext secrets.
- [x] **Steam Account Sync:** Link SteamID64 + Steam Web API key to fetch owned games (`IPlayerService/GetOwnedGames`) and merge with installed Steam titles.
- [x] **GOG Account Sync:** Clean-room OAuth2 flow to fetch owned GOG library titles and reconcile with local GOG installs.
- [x] **Epic Games & Amazon Account Sync:** Clean-room read-only owned-library sync (Epic OAuth authorization code flow; Amazon local library SQLite catalog sync).
- [x] **Library UI Filters & Settings Accounts Tab:** `All Owned`, `Installed on PC`, `On Physical Shelf`, and `Not Installed` filters/badges; enable "Archive to Cold Storage" only for `Installed` titles; display physical shelf label for `ArchivedOnShelf` titles.

### Phase 2.3 — Media Artwork & Printable A4 Box Art PDF Studio
- [x] **SteamGridDB & Store Artwork Engine:** Fetch high-resolution cover art, hero banners, logos, and icons (`coldshelf-core::artwork`); cache locally and optionally embed `.coldshelf/artwork/` inside physical archives.
- [x] **A4 Print Studio (Pure-Rust PDF Generator):** Generate print-ready 300 DPI A4 PDFs (`coldshelf-core::print_studio`) with crop marks, fold lines, auto-generated spine text, store badges, and ColdShelf branding (PS4/PS5 Blu-ray, DVD, CD Jewel, MicroSD/USB sticker sheet).

### Phase 2.4 — Sync-Back Delta Updates & Bit-Rot Protection
- [x] **Writable Media Sync-Back:** Update writable physical media (`coldshelf-core::syncback` for USB/SD/HDD) after store patches and refresh `coldshelf.toml` + `checksums.b3`.
- [x] **Reed-Solomon GF(2^8) Parity Recovery & Shelf Health Scanner:** Generate configurable recovery parity blocks (`coldshelf-core::parity`) and detect/repair bit-rot on aging removable media.

### Phase 2.5 — Console Experience & Visual Polish ("Görsel Şölen")
- [x] **2.5.1 Collector & Preservation Stats Hero Strip:** Display archived game count, raw-vs-compressed storage savings, and shelf parity/verification health percentage at the top of the Library/Shelf view.
- [x] **2.5.2 Dynamic Ambient Atmosphere:** Extract dominant/accent RGB colors via offscreen HTML5 Canvas (`src/utils/ambientPalette.ts`) and animate CSS ambient variables with a Settings toggle.
- [x] **2.5.3 Cinematic "Media Inserted" Console Ritual Overlay:** Full-screen blurred backdrop, 3D tilt-reactive cover card, synthesized Web Audio lock-in chime (`src/utils/soundFx.ts`), and keyboard/gamepad Restore CTA triggered on `coldshelf://media-mounted`.
- [x] **2.5.4 Interactive 3D Virtual Shelf View:** Side-by-side ColdShelf game spines with keyboard/gamepad focus, CSS 3D `rotateY` front/spine/back Case Inspector, and quick Restore / Print Box Art / Health Check actions.
- [x] **2.5.5 In-Box Manual & Extras Support (`.coldshelf/extras/`):** Pack optional PDF manuals, maps, screenshots, notes, and save backups into `.coldshelf/extras/` (`coldshelf.toml` v1.1 `[extensions.extras]`) and browse them during `RestoreWizard` extraction.
- [x] **Archive Wizard Fixes & Strict UI User-Flow Test Suite:** Fix `GameEntry` serde camelCase (`installPath` -> `gamePath`), add Change Game / Back to Library navigation, and cover real user journeys + i18n parity with Vitest + Testing Library.

### Phase 2.6 — Multi-Game Vault ("Raf Kasası") & Smart Bundle Planner
- [x] **2.6.1 Multi-Game Vault Core (`coldshelf-core::vault`, `storage`, `catalog`):** Implement `coldshelf-vault.toml` v1.2 schema, atomic append writer, vault discovery in `list_classified_storage_volumes`, and `vault_id`/`vault_label` columns in SQLite Catalog.
- [x] **2.6.2 Multi-Layered Smart Bundle Planner (`coldshelf-core::vault_planner`):** Auto Best-Fit & Anchor Companion planning modes generating up to 4 deduplicated scenarios (`franchise`, `best_fit` 0/1 knapsack, `max_count`, `same_store`) with title/series/Valve-universe clustering.
- [x] **2.6.3 CLI & Tauri Batch Vault Execution:** Add `coldshelf plan-vault` (read-only dry-run) and `coldshelf pack-vault`, plus `plan_vault_bundles_cmd`, `start_vault_archive_job`, `inspect_coldshelf_vault_cmd`, and Vault-aware Watcher.
- [x] **2.6.4 Localized Vault UI, Ritual & Shelf Grouping:** Archive Wizard Single Game vs Multi-Game Vault modes + Companion Smart Bundle Suggestions, Multi-Game Vault Media Ritual picker, Media View Vault inspection, and Shelf View sibling badges (`en.json` & `tr.json` 100% coverage).
- [x] **Phase 2.6 Verification & Read-Only Host Dry-Run:** Franchise/knapsack/vault unit & roundtrip integration tests (`tempfile::tempdir()` only), UI user-flow tests, strict clippy/build checks, and read-only `coldshelf plan-vault` audit logged in `PROGRESS.md`.

### Phase 2.7 — Keyless Universal Metadata Engine & Unified Console UI Overhaul
- [x] **2.7.A Keyless Universal Metadata & Artwork Engine (`coldshelf-core::metadata` & `catalog`):**
  - [x] **Tier 1 Offline Local Store Cache:** Scan Steam `appcache/librarycache/` (reusing `SteamAdapter::candidate_steam_roots()`) plus GOG/Epic/Manual install folders for cached 2:3 covers, hero banners, logos, and icons into local `artwork_cache/`.
  - [x] **Tier 2 Keyless Steam Store Search & Public CDN (All Stores):** Normalize titles and query Steam `storesearch` + `shared.fastly.steamstatic.com` + `appdetails` with polite throttling for covers, hero banners, logos, descriptions, developers, publishers, release years, and genres across Steam, GOG, Epic, Amazon, and Manual titles.
  - [x] **Tier 3 Keyless GOG Catalog Fallback & Optional SteamGridDB Override:** Query `catalog.gog.com/v1/catalog` when Steam yields no match; retain SteamGridDB strictly as an optional user override.
  - [x] **SQLite Metadata Persistence & Background Tauri Enrichment:** Store `game_metadata` in `ColdShelfCatalog`, attach onto `UnifiedGameEntry`, and emit progressive `coldshelf://metadata-updated` events from `start_metadata_enrichment_cmd`.
- [x] **2.7.B Tactile Hardware Vault Unified Console UI Overhaul (`src/`):**
  - [x] **Tactile Hardware Palette & Surface System:** Matte obsidian (`#090A0D` / `#111318` / `#181B22`), `1px` architectural hairlines, archival amber accent (`#F59E0B`), monospace telemetry, zero SaaS purple/indigo gradients.
  - [x] **Top Console Bar & Standalone Physical Shelf Tab:** Replace left sidebar with `TopConsoleBar.tsx` featuring `LB/RB` (`Q/E`) tab switching, live drive count, live metadata sync pulse, `EN/TR` toggle, and dedicated `Physical Shelf` top-level tab.
  - [x] **Artwork-First Library Hero Stage & 2:3 Vertical Posters:** Full-bleed Hero Banner with vignette, transparent logo/display title, metadata telemetry, and primary CTA; crisp 2:3 poster grid with minimal status pills and arrow-key focus.
  - [x] **Unified Input Mode & Persistent Console HUD Footer:** Auto-detect `mouse | keyboard | gamepad` via `useInputMode.ts` and render adaptive 36px `ConsoleHudFooter.tsx`.
  - [x] **Slide-Over Hardware Wizard Drawers & Verification:** Open `ArchiveWizard` and `RestoreWizard` inside `Esc`/`B`-dismissible slide-over drawers; pass Rust unit fixtures, Vitest user flows, strict build, and Clippy gates.

### Phase 2.8 — Production Hardening, Modular Refactoring, CI/CD & Parity Benchmark
- [x] **2.8.1 Distribution, Reproducibility & Repository Polish:**
  - [x] Design `assets/brand/coldshelf-logo.svg` ("Tactile Hardware Vault" emblem) and generate production `src-tauri/icons/*` (`32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, `icon.icns`).
  - [x] Remove `Cargo.lock` from `.gitignore` and commit deterministic workspace `Cargo.lock`.
  - [x] Add `.github/workflows/ci.yml` (Frontend + Windows/Ubuntu Rust matrix) and `.github/PULL_REQUEST_TEMPLATE.md` (verification checklist + `LICENSE`/`CONTRIBUTING.md`/clean-room/zero-hardcoding acknowledgments).
  - [x] Rewrite `README.md` into a production frontpage (value table, stores & media matrices, feature overview, `coldshelf-cli` quickstart, dev build instructions, licensing).
  - [x] Enable `protocol-asset` & scoped `assetProtocol` in `src-tauri/Cargo.toml` / `tauri.conf.json` and verify production `npm run tauri build` output (`.exe`, `.msi`, `-setup.exe`).
- [x] **2.8.2 Consolidate `artwork` & `metadata` Pipelines:** Eliminate duplicated HTTP/CDN/caching logic so `coldshelf-core::metadata` is the single unified pipeline with pluggable optional SteamGridDB support and `artwork` as a clean compatibility facade.
- [x] **2.8.3 Modularize Oversized Files (Pure Refactor):** Decompose `ArchiveWizard.tsx`, `SettingsView.tsx`, `src-tauri/src/commands.rs`, `crates/coldshelf-cli/src/main.rs`, `crates/coldshelf-core/src/vault_planner/mod.rs`, and `crates/coldshelf-core/src/restore/mod.rs` into focused submodules with zero regressions.
- [x] **2.8.4 Rust <-> TypeScript IPC Type Synchronization:** Export shared IPC types via `ts-rs` into `src/types/generated/ipc-types.ts`, re-export from `src/types/ipc.ts`, and enforce drift + serde `camelCase` JSON contract tests in `cargo test`.
- [x] **2.8.5 Medium-Game Parity Benchmark & Optimization Gate:** Run `--release` `pack`, `pack --parity 5`, and `health` benchmarks in ephemeral `%TEMP%\coldshelf-bench`, optimize `coldshelf-core::parity` (precomputed `GF(2^8)` LUT, bounded streaming stripes, `rayon` parallel encoding) to meet `>= 150 MiB/s` and `<= 512 MiB` peak RSS, verify cleanup, and log metrics in `PROGRESS.md`.

### Phase 2.9 — Direct In-App Store Login & Interactive Vector Box Art Studio
- [x] **2.9.A Direct In-App Store Login Overhaul (`src-tauri/src/auth_webview.rs`, `coldshelf-core::accounts`, UI):**
  - [x] Build isolated Tauri v2 `WebviewWindow` Auth Broker (`coldshelf-auth-<store>`) with per-store `data_directory` cleared on Sign Out (zero external browser/client cookie harvesting).
  - [x] Steam keyless direct login via `steamcommunity.com/login/home/` capturing `SteamID64`, persona, and session webapi token / `rgGames` JSON for full owned + private profile sync.
  - [x] GOG one-click OAuth2 `on_navigation` redirect interception (`?code=...`) with OS keyring refresh token storage.
  - [x] Epic Games one-click OAuth Webview extracting `authorizationCode` cleanly without manual copy-paste.
  - [x] Amazon Games PKCE OAuth flow + resilient local SQLite reconciliation fallback.
  - [x] Overhaul `AccountsSettings` (one-click "Sign in with [Store]", username, owned count, timestamp, Sync Now, Sign Out, hidden Advanced/Manual disclosure) & `LibraryView` cloud game badges / sign-in CTA.
- [x] **2.9.B Interactive Vector Box Art & Print Studio Overhaul (`coldshelf-core::print_studio`, `catalog`, `src/components/print-studio/`):**
  - [x] On-demand headless metadata hydration (`resolve_single_game_metadata_cmd`) when selecting any game in Print Studio + algorithmic WCAG 2.1 adaptive color palette extractor.
  - [x] Implement parametric `BoxArtDesign` model (`ts-rs`) and 6 exact-mm templates (`bluray_case`, `dvd_case`, `cd_jewel`, `game_card`, `papercraft_insert`, `sticker_sheet`).
  - [x] Build true UTF-8/Turkish vector PDF engine (`krilla` + embedded `dejavu` TrueType fonts + `qrcode` vector matrix + 300 DPI PNG/JPEG/WebP imagery + crop/fold/50mm calibration ruler).
  - [x] Replace `%TEMP%` default export folder with persistent `Documents/ColdShelf/PrintStudio/` (configurable in Settings), add Open PDF & Show in Folder OS actions, and persist SQLite `print_designs` history gallery.
  - [x] Build split interactive studio UI (`GamePickerSidebar`, live 2D/3D `BoxArtSvgCanvas` with drag-to-pan framing, `CustomizationInspector` with Auto-Design Smart Reset, `SavedDesignsGallery`) with 100% EN/TR i18n parity.
- [x] **2.9.C Verification Gates:** Pass unit/integration tests (`tempfile::tempdir()` only), UTF-8 Turkish PDF tests across all 6 templates, SQLite `print_designs` CRUD, `npm run typecheck`, `npm test`, `npm run build`, `cargo test --workspace -j 1`, and `cargo clippy --workspace --all-targets -- -D warnings`.

### Phase 2.10 — Crash Root-Cause Audit, Stability/Performance Optimization, Extended Store Fix & Multi-Source Metadata Engine
- [x] **2.10.A Crash Audit, WebView2 Auth Hardening, Async Offloading & Frontend Stability:**
  - [x] Harden `src-tauri/src/auth_webview.rs` (async commands, deferred close via `run_on_main_thread`, duplicate window focus, `CloseRequested`/`Destroyed` cleanup, safe `data_directory` retry wipe, explicit 15–25s HTTP timeouts).
  - [x] Convert blocking Tauri I/O, SQLite, registry, network, and PDF commands to `async fn` + `tauri::async_runtime::spawn_blocking`, eliminate non-test `.unwrap()`/`.expect()` panics, configure SQLite `WAL` + `busy_timeout(5000ms)`, and install panic hook + rotating `<app_log_dir>/coldshelf.log`.
  - [x] Add themed `ErrorBoundary` + `window.onerror`/`unhandledrejection` traps, StrictMode-safe `subscribeEvent` unlisten cleanup, 200ms metadata event batching, RAF `setState` deduplication in `useGamepad`/`useInputMode`, 100ms debounced 32x32 canvas palette sampling, and safe `<img>` error fallbacks.
- [x] **2.10.B Extended Store Discovery & Xbox PC Fix (`Xbox`, `EA`, `Ubisoft`, `PlayStation`):**
  - [x] Fix Windows `SystemDrive` root joining (`C:` -> `C:\`) across `xbox.rs`, `ea.rs`, `gog.rs`, `epic.rs` and implement 3-tier dynamic Xbox discovery (`.GamingRoot` `RGBX` UTF-16LE pointer across all mounted fixed volumes + `GamingServices`/Appx registry + readable GDK vs OS-protected/encrypted `WindowsApps` capability).
  - [x] Upgrade Xbox Live MSA OAuth2 -> XBL -> XSTS -> TitleHub sync (`accounts/xbox.rs`) and audit EA, Ubisoft, and PlayStation (`accounts/playstation.rs` NPSSO fallback + catalog-only) adapters.
- [x] **2.10.C High-Accuracy Multi-Source Keyless Metadata Engine (`coldshelf-core::metadata`):**
  - [x] Enforce Identity-First rules (Steam Exact-ID lock exhausting local flat/hashed `librarycache` + official CDN chain + `appdetails`; Epic GraphQL native lookup; Xbox DisplayCatalog `bigIds`; GOG `api.gog.com`; Amazon `ProductDetails.sqlite`).
  - [x] Build `metadata/matcher.rs` anti-mismatch scorer (`>= 0.65` confidence threshold, generic algorithmic acronym/initialism matching, demo/OST/DLC penalties, reject unrelated matches) across Steam, Epic GraphQL, GOG Catalog, Microsoft DisplayCatalog, PCGamingWiki Cargo, Wikipedia, and optional SteamGridDB.
  - [x] Bump `CURRENT_METADATA_SCHEMA_VERSION = 2` (invalidating stale mis-matched unlocked cache entries on open) and add non-intrusive Playnite-style **Fix Match** modal with `user_locked = true`.
- [x] **2.10.D Verification Gates & Read-Only Host Audit:**
  - [x] Pass Xbox `.GamingRoot`/`MicrosoftGame.config`/protected-package tests, Steam exact-ID fallback test, anti-mismatch & acronym scorer tests, SQLite WAL & schema invalidation tests, and Vitest ErrorBoundary/StrictMode/Fix-Match tests (`tempfile::tempdir()` only).
  - [x] Run strictly read-only `coldshelf scan --json` host audit, regenerate `ipc-types.ts`, pass `typecheck`/`test`/`build`/`cargo test`/`clippy`, and document root causes + fixes in `PROGRESS.md`.

### Phase 2.11 — Playnite-Grade Store Auth/Sync Overhaul, Live Sync Progress, Aspect-Aware Artwork, Game Detail Drawer & Advisor Ceiling Fix
- [x] **2.11.A Smart Media Advisor Incompressible Ceiling Fix (`coldshelf-core::advisor`, `DriveAndIsoSelector`):**
  - [x] Compute realistic tar + Zstd frame ceiling (`<= ~100.2%` max, never `103%`) and apply the `+12%` sampling safety margin only to compressible ratios (`base_ratio < 0.96`).
  - [x] Add `is_mostly_incompressible: bool` (`estimated_ratio >= 0.96`) on `MediaAdvisorReport` and surface a fast `Zstd-1` recommendation hint in `DriveAndIsoSelector`.
  - [x] Unit test proving 100% incompressible random fixture never exceeds `100.5%` of original size.
- [x] **2.11.B Aspect-Ratio-Aware Artwork Pipeline, Multi-Source Search & Game Detail Drawer:**
  - [x] Inspect actual pixel dimensions (`width`, `height`) of downloaded candidate covers via `image` header decoding, preferring vertical portrait posters (`height > width`, `0.50 <= width/height <= 0.88`) and keeping wide banners strictly as landscape fallbacks.
  - [x] Expand vertical poster sources with Lutris Public Keyless API (`lutris.net/api/games`), PCGamingWiki cross-store Steam/GOG ID resolution, GOG vertical `boxArtImage`/`coverVertical` preference, and Microsoft Store `Poster`/`BoxArt` dimension filtering.
  - [x] Persist `cover_aspect`, `cover_width`, `cover_height` in SQLite `game_metadata`, bump `CURRENT_METADATA_SCHEMA_VERSION = 3`, and render landscape covers with blurred ambient backdrop + uncropped `object-contain` in `LibraryView` and `PrintStudioView`.
  - [x] Fix `FixMetadataModal` Steam candidate thumbnails (`previewUrl`/`heroUrl` fallback chain) and filter out `< 25%` low-confidence noise when higher-scoring candidates exist.
  - [x] Build clickable `GameDetailModal` (full hero, logo, poster, telemetry, Archive/Restore/Print Studio/Fix Match/Open Install Folder actions; `Esc`/Gamepad `B`/backdrop dismissal).
- [x] **2.11.C Live Sync Progress & Playnite-Grade Store Auth/Sync Overhaul (`auth_webview.rs`, `coldshelf-core::accounts`):**
  - [x] Emit real-time `coldshelf://account-sync-progress` events (`store`, `stage`, `fetchedCount`, `totalEstimated`, `currentPage`, `message`) to `TopConsoleBar` and `AccountsSettings` cards, and render cancelled/warning banners in amber warning styling.
  - [x] Enable `on_new_window` OAuth popup support sharing isolated store `data_directory` + modern desktop browser User-Agent in `auth_webview.rs` for Google/Apple/Microsoft SSO buttons.
  - [x] Overhaul Steam (`pointssummary/ajaxgetasyncconfig` `webapi_token` + `skip_unvetted_apps=0` + community cookie fallback), Epic (`library-service` full `nextCursor` pagination + `ue` filtering + `displayName`), Xbox (`maxItems=1000` + `collections.mp.microsoft.com` + multi-source deduplication), EA (`ORIGIN_JS_SDK` + Juno GraphQL / consolidated entitlements), Ubisoft (`connect.ubisoft.com` + `public-ubiservices.ubi.com` with `Ubi-AppId` & `Ubi-RequestedPlatformType`), and Amazon (Device Registration + PKCE S256 + `gaming.amazon.com/api/distribution/entitlements` `NextToken` pagination + SQLite fallback).
- [x] **2.11.D Verification Gates:**
  - [x] Pass Rust unit tests (incompressible ceiling, aspect classifier/Lutris/Fix-Match filter, Epic pagination, Xbox dedup, Steam/Amazon/EA/Ubisoft parsers inside `tempfile::tempdir()`), Vitest UI tests, `ipc_contract` TypeScript sync, `npm run typecheck`, `npm test`, `npm run build`, `cargo test --workspace -j 1`, and `cargo clippy --workspace --all-targets -- -D warnings`.

### Phase 2.12 — Built-In Duplicate Hider (Multi-Store Game Grouping & Top-Right Store Emblem Badges)
- [x] **2.12.A Multi-Tier Deduplication Engine & SQLite Exclusions (`coldshelf-core::dedup`, `catalog`):**
  - [x] Implement pure-Rust 3-tier matching (`canonical_id` / Tier 1, strict normalized base title + edition stripping / Tier 2, guarded Jaro-Winkler + token Jaccard `>= 0.90` / Tier 3) with strict Sequel & Variant Guard (`numerals` + `demo`/`vr`/`soundtrack`/`beta`/`remake` tokens).
  - [x] Implement deterministic primary copy selection (`Installed` > `ArchivedOnShelf` > `OwnedCloudOnly`, breaking ties by configurable `storePriorityOrder`) and aggregate group badges/status flags without mutating underlying `(store, store_app_id)` SQLite catalog keys.
  - [x] Persist `dedup_exclusions` table and `canonical_id` metadata column in SQLite (`ColdShelfCatalog`).
- [x] **2.12.B Tauri Settings, IPC Commands & TypeScript Sync (`src-tauri`, `ipc_contract`):**
  - [x] Persist `hideDuplicates`, `fuzzyDuplicateMatching`, and `storePriorityOrder` in `AppSettings`.
  - [x] Expose async `get_grouped_library_cmd`, `unmerge_duplicate_copy_cmd`, `reset_dedup_exclusions_cmd`, and `list_dedup_exclusions_cmd` handlers and synchronize `src/types/generated/ipc-types.ts` via `ts-rs`.
- [x] **2.12.C Vector Store Icons, Multi-Store Card Badges, Copy Switcher & Settings UI (`src/`):**
  - [x] Add crisp inline vector `<StoreIcon />` SVG component for all 9 `StoreKind` values and render top-right multi-store badge pills on every `LibraryView` poster card with installed/cloud status styling and tooltips.
  - [x] Upgrade `GameDetailModal` with interactive "Available Copies (N Stores)" copy switcher and "Split Duplicate (Show Separately)" button.
  - [x] Ensure group-aware Library store/status/search filters auto-focus matching store copies, add Duplicate Hider & priority reorder controls in `GeneralSettings`, and maintain 100% EN/TR i18n parity.
- [x] **2.12.D Verification Gates & Progress Log:**
  - [x] Pass Rust dedup/sequel-guard/exclusion tests (`tempfile::tempdir()` only), Vitest UI tests, `npm run typecheck`, `npm test`, `npm run build`, `cargo test --workspace -j 1`, and `cargo clippy --workspace --all-targets -- -D warnings`, then log results in `PROGRESS.md`.

### Phase 2.13 — Post-Beta Modular Refactoring, Strict `ts-rs` IPC Unification & `SPEC.md` Synchronization
- [x] **2.13.A Decompose Bloated Rust & Frontend Modules (`coldshelf-core`, `src-tauri`, `src/`):**
  - [x] Split `crates/coldshelf-core/src/metadata/` (`mod.rs`, `providers.rs`, `providers_extended.rs`) into focused submodules (`types.rs`, `steam_local.rs`, `artwork_io.rs`, `pipeline.rs`, `tests.rs`, `providers/{mod,steam,gog,epic,xbox,open_sources}.rs`) preserving all public re-exports.
  - [x] Convert `crates/coldshelf-core/src/print_studio/pdf_vector.rs` into `crates/coldshelf-core/src/print_studio/pdf/` (`mod.rs`, `fonts.rs`, `primitives.rs`, `panels.rs`, `wrap_case.rs`, `cd_jewel.rs`, `game_card.rs`, `papercraft.rs`, `sticker_sheet.rs`).
  - [x] Split `crates/coldshelf-core/src/catalog/mod.rs` into focused repositories (`mod.rs`, `games.rs`, `metadata_repo.rs`, `print_designs.rs`, `dedup_repo.rs`, `tests.rs`) alongside `shelf_sync.rs`.
  - [x] Convert `src-tauri/src/auth_webview.rs` into `src-tauri/src/auth_webview/` (`mod.rs`, `window.rs`, `steam.rs`, `oauth_stores.rs`).
  - [x] Split `src/components/print-studio/BoxArtSvgCanvas.tsx` into `src/components/print-studio/canvas/` with thin re-export.
  - [x] Split `src/components/print-studio/CustomizationInspector.tsx` into `src/components/print-studio/inspector/` with thin re-export.
  - [x] Split `src/components/LibraryView.tsx` into `src/components/library/` with thin re-export.
- [x] **2.13.B Strict Rust <-> TypeScript IPC Type Unification (`ts-rs` & `src/types/ipc.ts`):**
  - [x] Derive `ts_rs::TS` on all remaining Rust IPC structs/enums (`JobStartedDto`, `JobFinishedPayload`, `JobErrorPayload`, `MediaRemovedPayload`, `ArtworkSlot`) and register in `src-tauri/tests/ipc_contract.rs`.
  - [x] Regenerate `src/types/generated/ipc-types.ts` and slim `src/types/ipc.ts` down to generated re-exports, frontend-only helpers/constants (`IPC_EVENTS`), and typed `invoke`/`subscribeEvent` wrappers (moving preview mocks to `src/types/ipcMocks.ts`).
- [x] **2.13.C Synchronize `SPEC.md` & Architecture Documentation:**
  - [x] Audit `manifest.rs`, `model.rs`, `archive/mod.rs`, `vault/mod.rs`, `parity/mod.rs`, `syncback/mod.rs`, `iso/`, `restore/`, `advisor/mod.rs`, and `print_studio/` and sync `SPEC.md` with ground-truth schemas and rules.
  - [x] Update `ARCHITECTURE.md` and log refactoring sizes, IPC diff, and `SPEC.md` diff summary in `PROGRESS.md`.
- [x] **2.13.D Verification Gates:**
  - [x] Pass `cargo test -p coldshelf-app --test ipc_contract` (no `UPDATE_TS_BINDINGS`), `cargo test --workspace -j 1`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run typecheck`, `npm test`, `npm run build`, and confirm zero changes under `.github/workflows/`.

### Phase 2.14 — True-to-Life Closed 3D Cases, Tri-Fold Papercraft, Modular Media Trays, Fixed 3D Controls & 1:1 STL Export
- [x] **2.14.A Single Source of Truth & Completely Closed 1:1 mm 3D Case Geometry (`physical_specs.rs`, `physicalModels3d.ts`):**
  - [x] Centralize all case (`Blu-ray 135×171×14 mm`, `DVD 135×190×14 mm`, `CD Jewel 142×125×10.4 mm`), tri-fold papercraft, and media holder clearance specs in `coldshelf-core::print_studio::physical_specs`, exported via `ts-rs` as `PHYSICAL_SPECS`.
  - [x] Rebuild Blu-ray, DVD, and CD Jewel 3D models as completely enclosed shells with perimeter walls, clear wrap film, interior clips, and smooth `0°–120°` open angle slider/toggle.
- [x] **2.14.B True Tri-Fold Envelope Papercraft (`papercraft.rs`, `PapercraftSvg.tsx`, `physicalModels3d.ts`):**
  - [x] Redesign `papercraft_insert` as a 3-panel tri-fold envelope (`76.0 mm` inner tuck `< 78.0 mm` base `< 79.5 mm` outer cover + `12 mm` interlocking tuck tab + `16 mm` top/bottom tapered flaps) with synchronized 4-phase 3D fold animation.
- [x] **2.14.C Modular Internal Media Holders (`MediaHolderKind`, `TemplatePaletteControls`, `PrintStudioView`):**
  - [x] Support `optical_disc` (`14.7 mm` spring-flex rosette), `micro_sd` (`11.5 × 15.4 × 1.5 mm` + optional backup slot), `full_sd` (`24.6 × 32.6 × 2.6 mm` + corner chamfer), and `modular_usb` (`USB-A`/`USB-C` dock + live `12..30 × 4..15 × 18..75 mm` parametric cradle) across SQLite `print_designs`, 2D/PDF papercraft, 3D viewer, and STL export.
- [x] **2.14.D Fixed 3D Snapshot & Lighting Presets + Watertight 1:1 Binary STL Export (`stl.rs`, `lightingPresets.ts`, `BoxArt3DViewer.tsx`):**
  - [x] Wire `Studio` (`6500K`), `Warm Shelf` (`3000K`), and `Cold Vault` (`8500K`) presets across ambient, hemisphere, key, fill, rim, counter-rim, environment, exposure, and stage backdrop; fix high-res opaque PNG snapshot capture saving to `Documents/ColdShelf/PrintStudio/Snapshots/` via `save_studio_snapshot_png_cmd` with **Open Image** / **Show in Folder**.
  - [x] Implement Z-sliced binary STL exporter (`export_case_stl` / `export_case_stl_cmd`) for the **Snap-In Media Adapter** and three-part supplied case STL sets with modular media holders.
- [x] **2.14.E Verification Gates (NO-COMMIT Working Tree):**
  - [x] Pass watertightness/exact-mm STL tests, tri-fold clearance math tests, `ipc_contract` TypeScript sync, `cargo test --workspace -j 1`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run typecheck`, `npm test`, and `npm run build`.

### Phase 2.15 — Single-Source Unified Render Engine, 1:1 Shared 3D Specs, Zero Mock Leakage, Capabilities Audit, CLI/README Parity & Brand Ownership (`meganss`)
- [x] **2.15.A Single-Source Vector Scene IR (`coldshelf-core::print_studio::scene`):**
  - [x] Unify 2D SVG (`SceneSvgRenderer.tsx`), 3D Three.js textures (`boxArtTextureRenderer.ts` SVG-to-Canvas rasterizer), and 300 DPI Vector PDF (`pdf/`) behind ONE authoritative `build_box_art_scene(&design, &options)` builder in Rust (`includePrintMarks` toggle + subtle outer-margin `ColdShelf • meganss.com.tr` credit).
- [x] **2.15.B Sole-Authority `physical_specs.rs` & `physical-specs.json` Contract:**
  - [x] Export `PhysicalSpecsCatalog` via `get_physical_specs_cmd` and deterministic `src/types/generated/physical-specs.json` verified by `ipc_contract.rs` (`< 0.01 mm` drift guard); remove all duplicated millimeter constants from `templates.ts`, `physicalModels3d.ts`, and `layoutMetrics.ts`.
- [x] **2.15.C Zero Mock Leakage & Audited Tauri v2 Capabilities:**
  - [x] Move preview mocks to `src/test/ipcMocks.ts` dynamically imported ONLY under `DEV || test`, throw `IpcBridgeUnavailableError` in production on bridge failure, and verify 0 mock strings in `dist/assets/*.js`.
  - [x] Audit `src-tauri/capabilities/default.json` (`"windows": ["main"]` strictly excluding `coldshelf-auth-*`) and `tauri.conf.json` (`assetProtocol` scope + `meganss` bundle metadata), and verify `npm run tauri build`.
- [x] **2.15.D `coldshelf export-stl` CLI Parity, `README.md` Overhaul & Brand Attribution (`meganss`):**
  - [x] Implement `coldshelf export-stl` with CLI STL integration test inside `tempfile::tempdir()`, rewrite `README.md` for full beta parity, update ownership/copyright across `LICENSE`, `Cargo.toml`, `package.json`, `tauri.conf.json`, `CONTRIBUTING.md`, `SettingsView`, `ConsoleHudFooter`, and Print Studio margins to **meganss** (`https://meganss.com.tr`), and keep 100% EN/TR i18n parity.

### Phase 2.16 — Cross-Platform Store Handoff Audit, Low-Hardware Performance Optimization, Store-Themed Actions & Documentation Sync
- [x] **2.16.A Zero-Hardcoding Store & Worker Audit (`gog.rs`, `steam.rs`, `epic.rs`, `xbox.rs`):**
  - [x] Enumerate `mounted_fixed_drive_roots()` for Windows GOG discovery, add `dirs::data_dir()` / Snap paths for Linux Steam, and clamp Epic/Xbox catalog worker pools via `available_parallelism().clamp(1, 4)`.
- [x] **2.16.B Cross-Platform Store Handoff & Shell-Free Execution (`launcher.rs`, `media.rs`):**
  - [x] Add `open_target_safely` (Win32 `ShellExecuteExW` / macOS `open` / Linux `xdg-open`, zero `cmd.exe` shell interpolation) shared by `launcher.rs` and `media.rs`.
  - [x] Support Windows + Linux Play/Install/Open-in-Store actions across all 9 `StoreKind`s, adding verified local execution for `Manual` (`ManualLaunch`), cross-platform GOG `start.sh`/playTask launching, native Linux Steam URI support, and graceful HTTPS `StoreWebFallback` with OS-neutral EN/TR notices.
  - [x] Generate `StoreHandoff` via `ts_rs::TS` in `ipc_contract.rs`.
- [x] **2.16.C Low-Hardware Startup & Adaptive Polling (`watcher.rs`, `state.rs`, `library.rs`, `accounts.rs`, `src/`):**
  - [x] Add SQLite-cache-first instant render (`get_cached_grouped_library_cmd`), 15s `installed_scan_cache`, single post-bulk-sync staggered metadata enrichment (`<= 2` workers, `1200ms` delay, `200ms` pacing), and `WatcherControl` (`5s -> 10s -> 15s` active, `30s` hidden, topology-gated SQLite reconciliation).
  - [x] Add `mergeGroupedLibraryDiff` / `patchGroupedMetadataDiff`, bounded LRU `artworkCache` (`MAX_CONCURRENT_READS = 3`, max 240 entries), visibility-aware timer/RAF pausing, `React.memo`, CSS `content-visibility: auto`, and progressive `60 + 48` grid windowing.
- [x] **2.16.D Store-Themed `GameDetailModal` Buttons (`storeTheme.ts`, `StoreIcon.tsx`, `GameDetailModal.tsx`), PlayStation Beta Parity & `.md` Documentation Sync:**
  - [x] Centralize WCAG AA (`>= 4.5:1`) brand themes and modal visual accents across all 9 stores.
  - [x] Align PlayStation (PSN) with Playnite-style paginated `gamelist/v2` + `trophy/v1` import, best-effort profile label resolution, and manual NPSSO (`ssocookie`) token linking (`link_playstation_npsso_cmd`), while marking PlayStation explicitly as **BETA** (untested live account, console catalog-only, zero PC install/archival).
  - [x] Synchronize `README.md`, `ARCHITECTURE.md`, `SPEC.md`, `ROADMAP.md`, `PROGRESS.md`, and `CONTRIBUTING.md`.

### Phase 2.17 — Game Save Discovery & Protection
- [x] Extend the existing save protection workflow with game-specific discovery beyond the current Steam candidates; present suggestions as unverified until the user confirms them.
  - [x] Suggest common save-named directories inside installed games, Steam userdata and exact install-folder-name matches under Documents/My Games and local data/Saved/SaveGames as unverified candidates.
  - [x] Extend non-Steam discovery across all ColdShelf stores with trademark normalization, Ubisoft `<root>`/`savegames`, GOG Galaxy `Storage/Shared/Files`, Xbox/UWP `Packages/<Identity>_*/SystemAppData/wgs` & `RoamingState`, EA `Documents/Electronic Arts` & `BioWare`, Epic `EpicGamesLauncher/Saved/Saves`, Windows `Saved Games`/`Documents`/`Roaming`/`LocalLow` (including 1-level developer folders), and Linux XDG Data/Config heuristics, keeping all suggestions unverified until user confirmation (Wine/Proton prefixes and Windows Registry entries remain out of scope with warnings).
- [x] Make missing or unconfirmed save locations visible before archiving and support user-verified locations and versioned save backups.
  - [x] Show absent, unconfirmed, confirmed, and missing-on-disk verified save selections in the archive wizard, including when the selector is collapsed.
  - [x] Persist user-verified save locations in SQLite (`verified_save_locations`) and support independent, immutable, timestamped save backup versions (`coldshelf-save-backup.toml` v1.0) alongside existing shelf archive selection.
  - [x] Surface archived save sets in the game restore wizard and offer explicit creation/selection of an original directory before preview and confirmation.
- [x] Detect and explain potential cloud-sync conflicts during restore; require an explicit user decision rather than silently overwriting progress.
  - [x] Inspect local client metadata (`remotecache.vdf`, `localconfig.vdf`, Ubisoft `settings.yaml`/`.upload`/`.metadata`, Xbox `wgs`/`containers.index`), Ludusavi `cloud` flags, OS sync paths/NTFS Cloud Filter attributes (OneDrive/Nextcloud/Dropbox), Steam `userdata/<account>/<app>/remote` layout, and running store/sync clients (`sysinfo`), requiring explicit risk confirmation or choosing **Restore to a separate folder instead** (`CloudConflictReport.remote_server_checked` always remains `false`; remote cloud servers are not queried).
- [x] Verify discovery, missing saves, version selection, conflicts and safe restoration with isolated tests; update format and user documentation if behavior or schemas change.
  - [x] Real-environment archive check (Windows, 0.56.2, 2026-12-08): 20XX archived successfully; its manifest lists one save set with five files, all present in the archive.
  - [x] Real-environment restore check (Windows, 0.57.2, 2026-12-08): 20XX's five restored save files matched their archived copies by SHA-256; a repeated restore reported five conflicts and retained matching safety copies and displaced files.
  - [x] Safe real-host store check (Windows, 0.58.0 -> 0.59.0, 2026-12-08): Read-only discovery and local cloud-conflict inspection ran across all installed stores on host (`Steam`, `Epic`, `Gog`, `Ubisoft`, `Xbox`, `Ea`, `Amazon`, `Manual`; 22 scanned games) without modifying real files, plus disposable v1/v2 save backup/restore & safety-copy conflict verification in `%TEMP%\coldshelf-phase217-live` (subsequently deleted).
  - [x] Isolated automated verification passed across Windows, Linux Docker, and Vitest (`save_discovery`, `cloud_conflict`, `catalog::saves_repo`, `save_backups` multi-version restore comparison + conflict preservation + stale token/tamper rejection + Steam `remotecache`/`localconfig` preview, `ipc_contract`, and `saveProtection.test.tsx`); `SPEC.md`, `ARCHITECTURE.md`, `README.md`, and `MANUAL_TESTING.md` updated.

### Phase 2.18 — Interrupted Restore Recovery
- [x] Extend game and save restore workflows with durable operation state and a safe recovery strategy for interruption or partial installation.
  - [x] Warn about replacement and partial game restores in the desktop wizard and require explicit acknowledgement.
  - [x] Persist desktop game and save operation notices (`restore-operations/<id>.json` with OS file locking, `fsync`/temp-rename durability, stage tracking, and workspace `.coldshelf-op-<id>/`) across errors or process interruption until recovered or dismissed.
  - Sudden hardware power-loss write-cache durability depends on host OS/storage hardware and remains outside automated CI.
- [x] Show the destination, existing-file conflicts and recovery choices before changes; support safe resume or rollback where the target filesystem permits it, and report unsupported cases explicitly.
  - [x] Preview destination path, existing conflicting paths from the first volume's checksum list (plus save conflict/cloud previews), required vs available space, filesystem capability (`RestoreRecoveryPreflight`), and recovery strategy choices (`backup_and_rollback` vs `direct_replace_no_rollback`) without modifying the destination.
  - [x] Support safe same-filesystem rollback (restoring pre-existing conflicting files + Steam `.acf`, removing only newly added files/empty created dirs, and preserving unrelated files and save safety copies on failure) and verified-stage resume (`rollback_restore_operation_cmd`, `resume_restore_operation_cmd`), while reporting read-only/network/cross-filesystem/no-hard-link targets explicitly.
- [x] Test interruption at multiple stages, existing destination files, insufficient space and recovery failure without risking unrelated files.
  - [x] Verified across Windows, Linux Docker (`restore_recovery`, `roundtrip`, `save_backups`, `restore_journal`), and Vitest (`restoreOperations.test.tsx`, `studio.and.restore.test.tsx`, `saveProtection.test.tsx`, `restorePermissions.test.tsx`), including real OS child-process crash mid-install, read-only conflicting files, Steam `.acf` rollback, mid-rollback interruption, insufficient space, unsupported filesystems, tampered-stage/missing-backup recovery failures, and a disposable Windows CLI host check.

### Phase 2.19 — Game Recoverability Overview
- [x] Present archive integrity, save inclusion, launcher and license dependencies, known restore steps and offline-play verification separately for each game or archive.
  - [x] Show session-only game-payload verification, structured save-set count, source-specific guidance and unverified launch/activation limitations during archive inspection.
  - [x] Allow users to record or remove their own dated offline-play report for an archive location; ColdShelf does not run or independently verify that test.
  - [x] Organized `RecoverabilityOverview` (`MediaView`), `GameRecoverabilityOverview` (`GameDetailModal` & `ShelfView` Case Inspector), and `src/utils/recoverability.ts` into 5 distinct sections (`Archive integrity`, `Save inclusion`, `Launcher & license dependencies`, `Known restore steps`, `Offline-play verification`) with honest status badges, standalone save-backup + verified-location counts, incomplete-metadata callouts, and one-click archive inspection across mounted devices and Vault entries.
- [x] Distinguish verified facts from unknown or unavailable information; do not imply that file integrity guarantees activation, server availability or offline play.
- [x] Test incomplete metadata, multiple copies and archives, and the distinction between unverified and confirmed states.
  - [x] Test that changing archive identity at the same path reloads save information and that mismatched archive identities are reported instead of displaying another archive's save sets.
  - [x] Verified across isolated frontend (`src/__tests__/recoverability.test.tsx`: 21 tests) and Rust (`crates/coldshelf-core/src/manifest.rs`, `src-tauri/src/commands/restore.rs`) test suites covering incomplete manifests/game metadata, multi-copy & multi-archive switching, unavailable media, archive identity mismatches, copy-isolated offline-play attestations, and unverified vs historical vs session-verified vs user-reported states (real-drive/disconnected-media checks remain user-side per `MANUAL_TESTING.md`).

### Phase 2.20 — Store Integration Reliability
- [ ] Validate supported account integrations with real accounts on applicable Windows and Linux environments: sign-in, repeat and bulk sync, expiration, partial results and sign-out during in-flight work.
- [x] Show the last successful sync and distinguish stale, partial and failed results without replacing a complete cached library with incomplete data.
  - [x] Preserve the previous sync time on warning-bearing fallback refreshes and avoid reporting a new complete-sync time for incomplete Steam, Amazon, EA, Ubisoft, Xbox and PlayStation link paths.
  - [x] Retain cached titles during partial EA and Xbox session imports, and known Xbox package identities unless mappings conflict.
  - [x] Added `AccountSyncStatus` (`Complete`, `Partial`, `Failed`, `Expired`, `Unknown`) + `last_sync_attempt_at` on `LinkedAccountInfo`, persisted single/bulk sync failures with `classify_account_error` & `build_failed_sync_account`, unified all 8 stores under `StoreOperations` sign-out serialization + per-window callback nonces, and surfaced distinct status pills (`Complete`, `Stale (>7d)`, `Partial`, `Failed`, `Session Expired`, `Unverified`), **Last complete sync** vs **Last attempt**, cached-library-retained notices, and mid-sync **Sign Out** in `AccountsSettings.tsx` across all 10 locales.
- [x] Document provider-specific limitations and unverified scenarios; never include credentials, cookies, tokens or credential-bearing URLs in test evidence.
  - [x] Added `sanitize_account_error` (plus `reqwest::Error::without_url()` across store adapters) to strip query/fragment parameters and redact token/cookie patterns before logging or UI display, documented provider caveats in `README.md` and collapsible per-card notes in `AccountsSettings.tsx`, and expanded [MANUAL_TESTING.md](./MANUAL_TESTING.md) with 6 concrete scenarios and a separate Real-Account & Platform Verification table.
- [x] Add isolated regression tests for failure and concurrency paths; record real-account and platform coverage separately from automated tests.
  - [x] Verified via isolated Rust (`crates/coldshelf-core/src/accounts/mod.rs`, `src-tauri/src/auth_webview/*.rs`, `src-tauri/src/commands/accounts.rs`, `ipc_contract.rs`) and Vitest (`src/__tests__/accountSyncReliability.test.tsx`, `i18n.parity.test.ts`) regression suites; real-account Windows and Linux Desktop checks remain `NOT RUN` and tracked separately in [MANUAL_TESTING.md](./MANUAL_TESTING.md).

### Phase 2.21 — Application Backup Lifecycle
- [x] Extend existing scheduled application backups with an explicit retention policy, free-space warnings, last-success status and a way to inspect or rehearse recovery.
  - [x] Show available space when measurable, warn below 1 GiB, pre-check estimated backup size + `16 MiB` headroom (`insufficientSpace` / `lowSpaceWarning`), and separate `scheduled-backup.json` (**Last successful backup**) from `scheduled-backup-state.json` (**Last attempt**, pruning metrics, and errors) so failed attempts never overwrite last-success state.
  - [x] Added explicit opt-in `ScheduledBackupRetentionPolicy` (disabled by default, cleared when scheduling is turned off or application data is restored) with dry-run `preview_scheduled_backup_retention_cmd`, explicit confirmation UI, strict `ColdShelf-<YYYYMMDDTHHMMSSZ>-<uuid>.coldshelf-backup` filename matching, `availableBackups` list inspection, and isolated sandbox + optional empty non-overlapping disposable-folder recovery rehearsal (`rehearse_application_backup_cmd` + `ColdShelfCatalog::rehearse_snapshot`).
- [x] Clearly distinguish application data backups from game archives, saves, excluded account links and credentials.
  - [x] Added `BackupScopeCard` and concise scope/exclusion notices in `ApplicationBackupSettings.tsx` and `ScheduledBackupSettings.tsx` across all 10 locales (`en`, `tr`, `es`, `fr`, `de`, `pt`, `zh`, `ru`, `ja`, `ar`), explicitly separating SQLite catalog, settings, and personal artwork from game files, physical game archives, save files/save backups, account links, OAuth tokens, cookies, and OS-keyring credentials.
- [x] Evaluate optional encryption and safe key handling before choosing an implementation; never imply that existing unencrypted backups are protected.
  - [x] Surfaced explicit `BackupEncryptionState::Unencrypted` (`Unencrypted (v1)`) badges and warnings across preview, rehearsal, and settings cards, and documented the full key-management evaluation (symmetric passphrase vs asymmetric `age`/X25519 + offline recovery kit vs OS-keyring-only key) and v2 decision gates in [SPEC.md](./SPEC.md#11-application-data-backup-format-coldshelf-backup-v1-retention-invariants--optional-encryption-evaluation).
- [x] Test retention boundaries, insufficient space and restore recovery; automatic deletion must require explicit user configuration and preserve recoverable backups.
  - [x] Verified via isolated Rust (`catalog::snapshot`, `state`, `application_backup`, `application_restore`, `scheduled_backup`, `ipc_contract` on Windows + Linux Docker CI) and Vitest (`applicationBackup.test.tsx`, `scheduledBackup.test.tsx`, `i18n.parity.test.ts` across 10 locales) covering count/age boundaries, strict file filtering, rescuing an older verified backup when newer backups fail inspection, aborting cleanup when zero backups verify, insufficient-space aborts without overwriting live data or pruning, and isolated/empty-folder recovery rehearsal (real disposable-volume and host-tray checks remain user-side per [MANUAL_TESTING.md](./MANUAL_TESTING.md)).

### Phase 2.22 — Archive Health Dashboard
- [x] Surface the last verification time, unavailable media, missing volumes and healthy, repairable or unrepairable status using existing verification and parity capabilities.
  - [x] `ArchiveHealthDashboard.tsx` and `periodic_verification.rs` surface historical `last_archive_verification_fallback` timestamps (including disconnected drives), `unavailable_media`, `missing_volumes`, `verification_failed`, `verified_no_parity`, `damaged_repairable` (with confirmed single-volume `repairShelfVolume` in-place repair + post-repair `scanShelfHealth` re-scan), `damaged_unrepairable` (repair withheld), and `healthy` badges, summary counts, and filter pills.
- [x] Provide optional periodic verification with clear resource and media-availability expectations; do not treat an unverified archive as healthy.
  - [x] Added opt-in `PeriodicVerificationPolicy` (`enabled: false`, `intervalDays: 30` [`1..=365`], `maxArchivesPerRun: 3` [`1..=50`], `includeParityScan: false`, reset on application backup/restore), bounded batch runner (`run_periodic_verification_pass` with oldest/never-verified rotation and active-job deferral), and `PeriodicVerificationSettings.tsx` with explicit confirmation and resource/media-availability expectations; unverified and offline archives never count as healthy.
- [x] Test disconnected media, incomplete multi-volume sets, verification failures and repair status without modifying unrelated archives.
  - [x] Verified via isolated Rust (`coldshelf-core::catalog::tests`, `coldshelf-app::periodic_verification::tests`, `state::tests`, `application_restore::tests`, `ipc_contract`, and full Linux Docker `cargo test --workspace -j 1` + `cargo clippy --workspace --all-targets -- -D warnings`) and Vitest (`archiveHealthDashboard.test.tsx`, `periodicVerification.test.tsx`, `i18n.parity.test.ts` across all 10 locales), including byte-for-byte unrelated-archive immutability checks (real removable media and multi-disc swaps remain tracked separately in [MANUAL_TESTING.md](./MANUAL_TESTING.md)).

### Phase 2.23 — Independent Copies, Network Storage & Devices
- [x] Show independently identified archive copies, their locations and individual verification status without treating a local sync folder as proof of a remote copy.
  - [x] Search registered folders and connected eligible removable volumes (`find_archive_locations_on_volumes`) for matching directory archive locations, returning `CopyStorageKind` (`RemovableDevice`, `LocalFixedFolder`, `LocalSyncFolder`, `NetworkOrVirtual`, `Unavailable`, `Unknown`), `CopyVerificationStatus` (`NeverVerified`, `VerifiedHistorical`, `StaleHistorical > 90d`), `ArchiveLocationMetadata` (`remoteVerified: false`), and `ArchiveCopiesSummary` (`sameVolumeCopies`, `localSyncFolderCopies`, `distinctMountedVolumes`, `remoteCopyVerified: false`).
  - [x] Remember inspected or discovered locations and check whether their manifests still match alongside storage-kind and verification-freshness telemetry; unavailable, changed, and stale locations remain recorded with attention summaries until forgotten.
  - [x] Surfaced same-volume duplicate warnings, local sync-folder remote-proof caveats (`Nextcloud / ownCloud`, `OneDrive`, `Dropbox`, `Google Drive`, `iCloud Drive`, `Syncthing`, `Proton Drive`, Windows cloud-filter attributes), and network boundary notices across `RecoverabilityOverview`, `RememberedArchiveLocations`, `ArchiveFoldersSettings`, and all 10 locales.
- [x] Evaluate NAS/network storage and cross-device workflows separately, including filesystem support, interrupted transfers, conflict handling and trust boundaries.
  - [x] Authored the dedicated **NAS / Network Storage & Cross-Device Workflow Evaluation** and explicit v2 decision gates in [SPEC.md Section 12](./SPEC.md#12-independent-copies-external-sync-folders--nas--network-storage-evaluation), keeping direct UNC/SMB/NFS/network write targets blocked (`BlockedNetworkOrVirtual`).
- [x] Document which operations are local, which remote state can actually be verified and which guarantees depend on an external sync client.
  - [x] Updated [SPEC.md](./SPEC.md), [ARCHITECTURE.md](./ARCHITECTURE.md), [README.md](./README.md), and [MANUAL_TESTING.md](./MANUAL_TESTING.md) with the local-vs-remote boundary table and sync-client dependencies.
- [x] Test disconnected and stale copies and any supported network workflows; do not advertise remote backup guarantees without verification.
  - [x] Verified via isolated Rust (`coldshelf-core::storage`, `coldshelf-app::commands::restore`, `ipc_contract`, and full Linux Docker `cargo test --workspace -j 1` + `cargo clippy --workspace --all-targets -- -D warnings`) and Vitest (`rememberedLocations.test.tsx`, `recoverability.test.tsx`, `i18n.parity.test.ts`) covering disconnected/unavailable drives, `>90d` stale timestamps, changed manifests, local sync-folder caveats, same-volume duplicate warnings, removable-device copy discovery, and UNC/`BlockedNetworkOrVirtual` write rejection (physical media and live NAS checks remain user-side per [MANUAL_TESTING.md](./MANUAL_TESTING.md)).

### Phase 2.24 — Emulator Profiles & Game Discovery
- [x] Evaluate emulator profiles, separate game/ROM folder scanning, per-game launch configuration and supported platforms while preserving existing emulator-bundled game discovery.
  - [x] Implemented `coldshelf-core::emulators` with 10 built-in presets (`Dolphin`, `PCSX2`, `DuckStation`, `PPSSPP`, `RPCS3`, `Cemu`, Windows-only `Xenia`, `xemu`, `RetroArch`, `Custom`), `AppSettings.emulatorProfiles`, separate ROM/game folder discovery (`follow_links(false)`, depth `<= 4`, skipped `bios`/`firmware`/`saves`/`shader_cache`/bundled-emulator subdirectories, `.m3u` & `.cue` deduplication, unpacked `RPCS3`/`Cemu`/`Xenia` folder detection, `single_file_rom` archival guard), SQLite `emulator_game_configs` overrides, `EmulatorProfilesSettings.tsx`, `EmulatorLaunchConfigPanel.tsx`, and shell-free argument-vector launching (`StoreHandoff::EmulatorLaunch`) across all 10 locales while leaving existing `stores::discovery::classifier` bundled-game discovery intact.
- [x] Define legal-use responsibilities and avoid promising distribution of protected game data or firmware.
  - [x] Surfaced explicit legal-use and non-distribution notices in `EmulatorProfilesSettings.tsx` (10 locales), `SPEC.md` Section 14, `README.md`, and `MANUAL_TESTING.md`, plus firmware-required badges/notes for `PCSX2`, `DuckStation`, `RPCS3`, and `xemu` without bundling or downloading copyrighted games, ROMs, BIOS/firmware, or decryption keys.
- [x] Test profile selection, discovery and launch behavior for supported configurations before claiming compatibility.
  - [x] Verified via isolated Windows + Linux Docker Rust tests (`coldshelf-core::emulators::tests`, `catalog::tests::emulator_game_config_crud_and_snapshot_allowlist`, `stores::discovery::tests::emulator_profile_scanning_preserves_existing_bundled_emulator_discovery`, `coldshelf-app::commands::launcher::tests`, `state::tests`, `ipc_contract.rs`), `cargo clippy --workspace --all-targets -- -D warnings`, and Vitest (`src/__tests__/emulatorProfiles.test.tsx`, `i18n.parity.test.ts` across all 10 locales), including Unix stub-script argv delivery in Linux Docker (real third-party emulator/firmware/BIOS runtime checks remain user-side per [MANUAL_TESTING.md](./MANUAL_TESTING.md)).

### Phase 2.25 — Advanced Game Actions & Activity
- [x] Evaluate per-game alternative launch actions, arguments and working directories alongside existing store and local launch handoffs.
  - [x] Implemented `coldshelf-core::game_actions` (`GameLaunchAction`, `ResolvedGameLaunchAction`, `GameActionLaunchResult`, `validate_game_launch_action`, `resolve_game_launch_action`, `build_game_action_command`, `spawn_game_launch_action`), SQLite `game_launch_actions` CRUD in `crates/coldshelf-core/src/catalog/game_actions_repo.rs` (allowlisted in `snapshot.rs`), 7 Tauri commands in `src-tauri/src/commands/game_actions.rs`, and `GameLaunchActionsPanel.tsx` in both `GameDetailModal.tsx` and compact `ConsoleGameSheet.tsx` across all 10 locales alongside existing store/manual/emulator handoffs, with `{install_dir}` expansion, Windows `.exe`/`.com`-only enforcement, Unix execute-bit validation, and shell-free `std::process::Command` execution.
- [x] Improve configurable process tracking for games with launchers or child processes while keeping local activity estimates distinct from store activity.
  - [x] Added `ProcessTrackingMode` (`Automatic`, `DirectOnly`, `LauncherToChild`), `LocalActivityTrackingConfig`, `LocalActivityTrackingStatus`, SQLite `local_activity_configs` persistence (bidirectional sync with legacy `local_activity_executables`, allowlisted in `snapshot.rs`), upgraded `src-tauri/src/activity_tracking.rs` (multi-executable deduplication, uncounted bootstrap `LauncherToChild` + multi-hop launcher chains + orphan continuation via `promoted_children` with PID/start-time checks, `DirectOnly`, per-game `ignored_executables`, and safe `allow_external_children` filtering OS shells/store clients), 4 tracking config IPC commands, and expanded `LocalActivity.tsx` with explicit store-separation and non-inferred tracking-gap disclosures across all 10 locales.
- [x] Test argument-safe execution, launch failures, process matching and tracking gaps on supported platforms.
  - [x] Verified via Windows + Linux Docker Rust tests (`coldshelf-core::game_actions::tests` including live Linux script execution with spaces/quotes/metacharacters and custom working dir plus Windows `.bat`/broken-PE spawn failure coverage, `catalog::activity::tests`, `catalog::game_actions_repo::tests`, `catalog::snapshot::tests`, `coldshelf-app::activity_tracking::tests`, `ipc_contract.rs`), `cargo clippy --workspace --all-targets -- -D warnings`, and Vitest (`src/__tests__/gameActionsAndActivity.test.tsx`, `localActivity.test.tsx`, `activitySetup.test.tsx`, `gameLauncher.test.tsx`, `i18n.parity.test.ts` across all 10 locales; real third-party launcher/sleep hardware checks remain user-side per [MANUAL_TESTING.md](./MANUAL_TESTING.md)).

### Phase 2.26 — Metadata & Library Management
- [x] Identify high-value metadata fields and filters, such as platform, edition, personal rating and missing information, based on demonstrated user needs.
  - Added optional personal platform/edition and 1–5 rating to existing per-copy data, history, desktop/console editors and bulk previews; added library filters and `#platform:`, `#edition:`, `#rating:`, `#missing:` tokens without inferring editions or ratings from store titles.
- [x] Evaluate field-level source selection while preserving existing personal overrides, collections, bulk editing and duplicate grouping.
  - Added saved source preferences for description, developer/publisher, release year, genres and artwork, with automatic/native/provider/disabled options and preservation enabled by default. Native and cross-library paths respect the same policy; explicit unavailable sources never silently substitute another provider.
- [x] Test metadata refresh, conflicting copies and user-owned values so enrichment does not silently replace personal data.
  - Passed Windows Rust workspace tests, IPC contract checks, Clippy, frontend typecheck, all 50 Vitest files (336 tests), and production build. Focused regressions cover disabled/native source paths, source save errors, forced-refresh preservation, per-copy conflicting filters, bulk clearing/history and cache clearing without losing personal data. Live provider and Linux desktop checks remain separate in [MANUAL_TESTING.md](./MANUAL_TESTING.md).

### Phase 2.27 — Playnite Interoperability & Ecosystem
- [x] Assessed Playnite library import and interoperability before committing to a general extension or theme system; identified portable data, conflicts and unsupported fields.
  - Playnite is Windows 10/11 desktop library and launcher software with local library data, .NET extensions, PowerShell scripts and themes. A future import may read a user-exported or Playnite-library backup, but must remain a read-only, explicit, previewed one-time import rather than live database synchronization.
  - Portable candidate fields are stable identity, title, platform/store information, installed-folder hints, emulator/ROM paths, launch actions and arguments, user-owned tags/categories/custom fields, play/completion status and locally available metadata/artwork. Absolute Windows paths, extension-owned values and media references require re-resolution or omission on another PC.
  - Unsupported or unsafe fields include `.NET`/PowerShell extension binaries, themes, extension settings/tokens, Playnite-internal database IDs, dynamic variable expressions, plugin-specific schemas and account credentials. ColdShelf must never execute imported themes, scripts or plugins.
  - Import conflicts require `Fix Match`-style identity resolution, copy-level platform/edition/rating preservation, existing personal-data protection and no silent fallback across metadata sources. It must not merge conflicting personal values or assume remote ownership/activity state.
- [x] Evaluated extension security, permissions, compatibility and maintenance separately; general ecosystem demand is not established.
  - Playnite extensions can execute in-process .NET code, themes are user-facing UI resources, and scripts/plugins are not sandboxed or permission-bounded by the ColdShelf trust model. There is no compatibility or security contract for third-party extension APIs or account sessions.
  - ColdShelf will not load Playnite `.dll` extensions, themes or scripts, provide an extension marketplace, or expose arbitrary process/filesystem/network permissions. Compatibility may be reconsidered only after a concrete, bounded import demand and independent format/API/security review.
- [x] Preserved the Phase 3 external-launcher bridge as future work; this interoperability assessment does not implement or authorize that bridge.
  - Existing Phase 2.25 launch actions, emulator launch configuration and store handoffs remain the only supported launcher surfaces. The Phase 3 Playnite / Decky Loader bridge stays excluded until a separate implementation and validation gate exists.

### Phase 2.28 — Performance, Accessibility & Device Validation
- [ ] Measure startup, browsing and resource use with representative large libraries and lower-end hardware; record dataset, platform and results.
- [ ] Validate keyboard and screen-reader access, high-DPI layouts and supported gamepads; document limitations rather than assuming accessibility.
- [ ] Validate real removable media and Steam Deck workflows where available, keeping automated CI coverage distinct from physical-device evidence.

Engineering & host benchmark update (2026-12-12, `0.71.0`): Added isolated `coldshelf benchmark` CLI (`100` / `500` / `2,500` synthetic games in `tempfile::tempdir()`), Linux/SteamOS mount safety (`unescape_linux_proc_mount`, `is_linux_system_mount`, `classify_linux_fs_drive_type`, `apply_linux_mount_safety`), frontend `useDeferredValue` search + Console Mode `60 + 48` progressive windowing + `BulkPersonalEditor` `80 + 80` windowing, reusable `useFocusTrap` across all modals/drawers, skip-to-main link, polite section announcer, `TopConsoleBar`/`LibraryFilterBar` ARIA names/pressed states, `ConsoleKeyboardModal` generic text placeholder, expanded `prefers-reduced-motion` + high-DPI/narrow-viewport responsiveness, and Steam Deck/Nintendo + non-standard controller mapping diagnostics across all 10 locales. On Windows 11 (`AMD Ryzen 5 5600X`, `31.9 GiB` RAM, `--release`), `coldshelf benchmark --sizes 100,500,2500 --json` measured `2,500` games (`2,375` deduplicated groups) at `10.04 ms` cold catalog load, `7.70 ms` warm load, `16.75 ms` exact dedup, `18.72 ms` fuzzy dedup, and `~66.8 MiB` RSS. Automated accessibility/focus-trap/performance/Linux-storage tests passed alongside full frontend + Windows Rust CI; low-end hardware, live screen-reader audio, physical controller buttons, real removable media, and real Steam Deck hardware workflows remain `NOT RUN` / `PARTIAL` in [MANUAL_TESTING.md](./MANUAL_TESTING.md), so this phase stays open.

### Phase 2.29 — Open-Source Theme & UI Ecosystem Evaluation
- [x] Evaluate whether Playnite's open-source desktop and console theme concepts can be adapted legally and safely to ColdShelf without importing theme code or third-party assets.
  - Inventory representative open-source Playnite themes and theme architecture only for research; record source repository, license, asset dependencies, target Playnite version and maintained/unmaintained status.
  - Separate visual concepts (layout, hierarchy, navigation, card proportions, typography) from implementation assets (XAML, DLL/plugin code, scripts, binaries, proprietary artwork and copyrighted fonts).
  - Do not import or execute Playnite theme code, `.dll` plugins or scripts. Any reusable source must be license-compatible, explicitly attributed and independently rewritten for React 19/Tailwind CSS; direct copying of incompatible or unclear-licensed implementation remains prohibited.
- [x] Define a native ColdShelf theme contract for desktop and console layouts before any theme system implementation.
  - Explore first-party theme presets for library, console, detail, settings and print-related surfaces, with a bounded token system for color, density, radius, typography, artwork framing, animation and gamepad focus behavior.
  - Keep archive/export logic, metadata providers, authentication, IPC bridges and filesystem/process permissions outside theme code; themes may style UI only and must not receive runtime/plugin execution privileges.
  - Preserve existing localization, keyboard/gamepad navigation, high-DPI behavior, reduced-motion preferences, WCAG contrast targets and both desktop and console interaction models.
- [x] Establish implementation and safety gates before committing to user-installable themes.
  - Require threat modeling and permission limits, format versioning, signed or integrity-checked packages, asset size/type/path validation, deterministic parsing and explicit opt-in installation.
  - Evaluate package maintenance, upgrade compatibility, third-party updates, crash isolation, screen-reader regressions and user-owned `Fix Match`, personal metadata and settings preservation.
  - External theme repositories and Playnite themes remain optional inspiration only; this phase does not authorize importing a theme, creating an extension marketplace or adding a Phase 3 external-launcher bridge.

Theme system update (2026-12-12, `0.72.0`):

- **Research:** 12 MIT-licensed Playnite themes and Playnite's theme architecture were inventoried in [THEMING.md](./THEMING.md), with each theme's repository, license, Theme API version, asset and extension dependencies, and maintenance status. Visual concepts were kept separate from XAML, `.pthm`, DLL, script, font and media assets. No Playnite code or asset was imported or executed.
- **Native contract:** `coldshelf_core::themes` defines theme contract v1: eight color tokens plus density, radius, UI scale, text scale, motion and an accent override. Separate desktop and console selections are stored under `AppSettings.appearance`, and up to 16 custom themes are allowed.
- **Presets and theme engine:** There are five first-party presets: Obsidian (the default, visually unchanged), Midnight, Emerald, Crimson and High Contrast. The `src/theme/` engine drives Tailwind v4 variables. The desktop appearance panel is in Settings, and Console Settings has a controller-friendly theme section. All 10 locales are covered.
- **Theme files:** Import and export use data-only `coldshelf-theme` v1 files. Imports enforce a 64 KiB cap, a strict schema, a SHA-256 integrity check and WCAG contrast and luminance gates. An explicit preview and confirmation come before saving. A damaged appearance block falls back to the defaults without resetting other settings.
- **Automated validation:** Rust contract and IPC tests and Vitest engine and component tests pass.
- **Not done:** Signed packages, asset packages, a marketplace and Playnite theme import remain unauthorized. Live screen-reader and visual checks of the non-default themes are tracked as `NOT RUN` in [MANUAL_TESTING.md](./MANUAL_TESTING.md).

### Phase 2.30 — Comprehensive Code-Based User Theming & SDK
- [x] **Custom CSS / Style Packages:** Support CSS-based themes so authors can customize layout, shadows, animations, and typography beyond the v1 color token contract (with CSS sanitization/scoping).
- [x] **Asset Packages:** Allow theme packages to bundle custom fonts, icons, and background images or videos with strict size, format, and path validation.
- [x] **Plugin / Component SDK:** Introduce a sandboxed, CSP-constrained UI component SDK in a later stage so authors can build custom interface components without filesystem, IPC, or process execution access.
- [x] **Security & Threat Model Gate:** Complete a dedicated threat model, permission review, and integrity/signing design before enabling any code-based theme or asset package execution.

Implementation summary (2026-12-29): Implemented `.cstheme` v2 (`CSTH\x02` + Zstd tar) in modular `coldshelf-core::themes` (`types`, `signing`, `assets`, `css`, `sdk`, `package`), using offline-cached `ring` Ed25519 signatures, bounded anti-zip-bomb extraction, magic-byte & static SVG validation, selector-scoped CSS sanitization (`z-index <= 25`, protected safety selectors, remote URL rejection), declarative JSON AST + `coldshelf-sdk://` CSP-isolated `sandbox="allow-scripts"` Component SDK v1 widgets, opt-in `codeThemesEnabled` + instant `themeSafeMode`, `coldshelf theme` CLI commands (`init`, `keygen`, `pack`, `verify`, `sdk-schema`), 6 Tauri IPC commands, frontend runtime/background/host components, security review preview UI, and 10-locale i18n parity. See [THEMING.md](./THEMING.md) and [SPEC.md Section 19](./SPEC.md#19-coldshelf-theme-package-format-cstheme-v2--component-sdk-v1). Automated Windows Rust, Clippy (`coldshelf-app`/`coldshelf-cli`), IPC contract, Vitest, and production build checks passed (pre-existing date-based test failure in `accountSyncReliability.test.tsx`, pre-existing Clippy warnings in `ubisoft.rs`/`archive/mod.rs`, and Linux Docker/live WebView visual checks noted in `PROGRESS.md`).

### Phase 2.31 — Visual Polish Backlog

Findings from a visual review on 2026-12-28 (`0.74.0`, Vite preview with built-in sample data in Edge headless at 1440×900 and 800 px widths; every tab plus Console Mode). All 16 items implemented and verified across Vitest, headless Visual QA (`1440`, `1024`, `800`, `390` px; Desktop & Console; `en`, `tr`, `de` — **57/57 passed**), and the live Tauri desktop app (`1,989` real games).

- [x] **Print Studio — 2D flat sheet canvas:** the `Front Cover` slot (dashed orange frame) sits offset to the right and does not line up with the white sheet. The cover title text is almost invisible (very light grey on white) and no artwork or placeholder is drawn. Fix the slot geometry and the empty-state placeholder.
- [x] **Print Studio — canvas hint bar:** the hint text runs into the zoom readout ("drop an image file" + "Zoom 1.00x · Pan (0, 0 mm)") and wraps awkwardly. Give them separate rows or truncate with a tooltip.
- [x] **Print Studio — side panel scroll:** the right panel is cut off mid-heading ("Front Cover & Framing") at the bottom. Add a fade or scroll indicator, and make the panel height follow the canvas.
- [x] **Library — "Compression Savings" card at narrow widths:** the `0 B` value wraps onto two lines and the `0 B Raw -> 0 B Physical (0 …` caption is cut off. Allow wrapping or stack the caption.
- [x] **Library — card sub-line truncation:** the size is cut off in the card footer ("Amazon Games · 176 …"). Shorten it or show the full text on hover.
- [x] **Library — shelf badge:** `ON SHELF: REMOVABLE USB (PREVIEW)` wraps to two lines and is cramped inside the cover. Use a shorter label with an icon and tooltip.
- [x] **Library — filter bar:** the secondary filter row wraps and leaves `Bulk edit` alone on its own line. The native `Favorite` checkbox, the selects and the text inputs have mismatched heights and styles. Unify them into one control style, and group `Bulk edit` with the toolbar.
- [x] **Library — hero banner and empty grid:** the right half of the featured banner is empty (no artwork or gradient focal point). Cover tiles show a large blank area when art is missing. Add a consistent fallback artwork, and left-aligned cards leave a wide empty area, so consider a better empty or sparse layout.
- [x] **Top navigation at ≤ 800 px:** the tab bar wraps and `E / RB` ends up alone on a second row. The Console Mode and drive chips drop to a third row. Collapse into a compact or scrollable bar and keep the `Q / LB` and `E / RB` hints on either side.
- [x] **Navigation contrast:** inactive tabs, the `Q / LB` and `E / RB` chips and the footer hint text are low contrast on the dark background. Check them against the WCAG targets.
- [x] **Physical Shelf:** spines are small and fill only a corner of a very wide shelf, leaving a large empty area below it. Spine labels and the `STEAM` / `USB` captions are tiny. Scale the shelf and spines to the viewport and add an empty-shelf state.
- [x] **Storage & Cold Media:** the page is mostly empty below two cards. The `Inspect Archive Folder` field label sits very close to the input border. Review spacing and add helper content or an empty state.
- [x] **Console Mode — layout height:** at 900 px height the detail panel is overlapped by the bottom controller HUD, so the `Play with Steam` and `Details & Copies` buttons are cut off, and a page scrollbar appears in a shell meant to fit one screen. Fit the layout to the viewport or reserve HUD space.
- [x] **Console Mode — filter buttons:** `Favorite`, `Play status`, `Filter personal tags`, `Filter collections` and `Bulk edit` use the plain desktop button style and clash with the console look. Restyle them, or hide the row until the user navigates up.
- [x] **Console Mode — card sizes and alignment:** the focused card is larger than the unfocused one, so card bottoms and titles do not align and the focus jump looks uneven. The title is repeated inside the tile (centre and bottom). Keep a baseline and show the title once.
- [x] **Visual QA automation:** add screenshot checks (1440, 1024, 800 and 390 px, Desktop and Console, `en` + a long-text locale such as `tr` / `de`) so these regressions are caught in CI.

Verification summary (2026-12-30, `0.76.0`): Added reusable `GameArtworkFallback.tsx`, faithful aligned dev-mock `buildMockWrapScene`, Print Studio hint separation and viewport-capped side-panel height sync with scroll indicator, unified `h-8` Library filter toolbar with grouped `Bulk edit`, hero showcase frame & sparse-grid helper, non-wrapping stat cards & single-line shelf badges, responsive `Q / LB | scrollable tabs | E / RB` top bar with WCAG AA (`>= 4.5:1`) contrast across all 5 built-in presets, scaled Physical Shelf spines + empty-shelf 3-step state + quick bar, Storage & Cold Media spacing + guidance panel, docked single-screen Console Mode (`h-dvh`) with chamfered console filter pills and uniform `w-48` single-title cartridges, 10-locale i18n parity, `src/__tests__/visualPolish.test.tsx`, zero-dependency `scripts/visual-qa.mjs` (`npm run qa:visual`), and CI artifact upload in `.github/workflows/ci.yml`. Verified **57/57** headless Chrome Visual QA captures (`1440`, `1024`, `800`, `390` px; Desktop & Console; `en`, `tr`, `de`), **7/7** live Tauri desktop app captures (`target/debug/coldshelf-app.exe` with `1,989` real games), zero mock leakage in `dist/assets/*.js`, and zero Rust file changes (pre-existing date-based test failure in `src/__tests__/accountSyncReliability.test.tsx:362` noted in `PROGRESS.md`).

---

## Phase 3 — Hardware Ecosystem & Direct Optical Burning *(DO NOT IMPLEMENT YET)*

- [ ] Modular Serial/HID trigger interface for Arduino/ESP32 RFID & NFC physical shelf docks.
- [ ] Native direct optical disc burning (Windows IMAPI2 / Linux `xorriso`/`growisofs`).
- [ ] Optional bridge plugins for external launchers (Playnite / Steam Deck Decky Loader).
