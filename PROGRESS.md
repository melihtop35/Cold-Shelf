# ColdShelf Engineering Progress Log (`PROGRESS.md`)

Chronological log of architectural decisions, implementation milestones, verification results, and blockers.

---

## 2026-11-26 — Phase 0: Foundation, Governance & Specifications

### Summary
- Initialized Git repository and monorepo layout directly in workspace root.
- Authored [LICENSE](./LICENSE) (Source-Available / All Rights Reserved — PR-only contribution until v1.0 open-source transition) and [CONTRIBUTING.md](./CONTRIBUTING.md) (Contributor License Grant + strict clean-room policy).
- Froze Archive Format Specification v1.0 in [SPEC.md](./SPEC.md):
  - `coldshelf.toml` schema, `.coldshelf/checksums.b3` & `volumes.b3` standard `b3sum` format.
  - 2 GiB max payload chunk rule for universal FAT32 + ISO 9660 compatibility.
  - Standard optical media presets (`cd_700`, `dvd5`, `dvd9`, `bd25`, `bd50`, `custom`) and sequential `Disk1.iso` / `Disk2.iso` naming.
- Froze System Design & IPC Contracts in [ARCHITECTURE.md](./ARCHITECTURE.md):
  - Decoupled `coldshelf-core` library with zero GUI dependencies.
  - Clean-room Steam/GOG/Epic/Manual store adapter contracts (Xbox/UWP explicitly out of scope).
  - Tauri v2 command & event stream contracts + Phase 2/3 extension seams.
- Initialized [ROADMAP.md](./ROADMAP.md) covering Phases 0–3.

### Known Environment Blocker (Rust Toolchain Pending)
- Environment audit on this Windows host found **Node.js v26.13.1**, **npm 11.20.0**, **Git 2.55.0**, and **Microsoft Edge WebView2** installed, while **Rust (`rustc`/`cargo`/`rustup`)** and **Visual Studio C++ Build Tools (`cl.exe`)** are not yet installed.
- Per user direction, the Rust workspace (`Cargo.toml`, `crates/coldshelf-core`, `crates/coldshelf-cli`, `src-tauri`) is being scaffolded completely now, while the Rust build/test verification gate in `ROADMAP.md` remains unchecked (`[ ]`) until the toolchain is installed:
  - `winget install Rustlang.Rustup`
  - Visual Studio 2022 Build Tools with **"Desktop development with C++"** workload.

### Scaffold & Verification Results (2026-11-26)
- **Rust Workspace & Tauri v2 Backend:** Scaffolded `Cargo.toml`, `crates/coldshelf-core`, `crates/coldshelf-cli`, and `src-tauri` (including valid placeholder PNG/ICO assets under `src-tauri/icons/` and `get_app_info` IPC command). Compilation and tests (`cargo test` / `cargo clippy`) remain pending local Rust + Visual Studio C++ Build Tools installation.
- **Frontend (`src/`):** Scaffolded React 19 + TypeScript (strict) + Tailwind CSS v4 + `react-i18next` (`en.json` default + `tr.json` secondary) + `LanguageSwitcher` + `useGamepad` hook + 5 localized Phase 0 views.
- **Frontend Build Verification (PASSED):**
  - `npm install`: added 92 packages cleanly.
  - `npm run typecheck` (`tsc --noEmit`): passed with 0 errors.
  - `npm run build` (`tsc --noEmit && vite build`): passed in `2.15s`, emitting `dist/index.html` (`0.50 kB`), `dist/assets/index-B69aEmmK.css` (`19.02 kB`), and `dist/assets/index-BcctGxWL.js` (`296.14 kB`).
- **Docker Dev/Test Environment & Full Phase 0 Verification (PASSED):**
  - Added [Dockerfile](./Dockerfile), [docker-compose.yml](./docker-compose.yml), and [.dockerignore](./.dockerignore) (`rust:1-bookworm` + Node 22 + Tauri v2 GTK/WebKitGTK deps + isolated `node_modules`/`cargo` named volumes).
  - Ran `docker compose run --rm dev sh -c "npm run typecheck && npm run build && cargo check --workspace && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo run -p coldshelf-cli -- info"`:
    - `npm run typecheck` & `npm run build`: passed (`2.39s`).
    - `cargo check --workspace` & `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 errors / 0 clippy lints.
    - `cargo test --workspace`: passed (`coldshelf-core`: 2 passed, 0 failed — `round_trip_toml_manifest`, `rejects_unsupported_spec_version`).
    - `coldshelf info`: printed `ColdShelf CLI v0.1.0 (Archive Spec v1.0)`.

---

## 2026-11-26 — Phase 1: MVP Core Engine, CLI, Tauri Backend & Localized UI

### Summary
- **Phase 0 Commit:** Committed verified Phase 0 foundation (`2c32085`).
- **Store Detection Engine (`coldshelf-core::stores`):** Implemented clean-room Valve KeyValues (`vdf.rs`) parser, Steam (`libraryfolders.vdf` + `appmanifest_*.acf`), GOG (`goggame-*.info`), Epic (`LauncherInstalled.dat`, `.item`, `.egstore`), and Manual DRM-free adapters.
- **Smart Media Advisor (`coldshelf-core::advisor`):** Implemented directory size walk, extension entropy weights, and stratified Zstd level-1 sampling producing Flash/USB/HDD and CD/DVD/BD recommendations.
- **Archiver & Splitter (`coldshelf-core::archive`):** Implemented streaming `tar -> zstd -> blake3 -> ChunkedVolumeWriter` (2 GiB FAT32/ISO-safe chunks), `.coldshelf/checksums.b3`, `.coldshelf/volumes.b3`, `store_snapshot/`, `coldshelf.toml` v1.0 generation, progress callbacks, and cooperative cancellation.
- **Pure-Rust ISO 9660 + Joliet (`coldshelf-core::iso`):** Implemented streaming ISO writer (`Disk1.iso`, `Disk2.iso`, ...) and bounded streaming ISO reader (`IsoImage`) without OS mount or optical drive requirements.
- **Restorer & Store Injection (`coldshelf-core::restore`):** Implemented unified Directory/ISO `VolumeSource`, sibling volume auto-discovery, `VolumeProvider` multi-volume swap callback, chunk + stream + file BLAKE3 verification (including active-chunk BLAKE3 check on Zstd stream errors), path-traversal isolation, and post-restore Steam `.acf` + `steam://validate/<appid>` registration.
- **CLI & Tauri v2 Studio (`coldshelf-cli`, `src-tauri`, `src/`):** Implemented `info`/`scan`/`advise`/`pack`/`verify`/`restore` CLI commands, `sysinfo` removable media watcher, Tauri IPC commands/events, and 5 fully localized (`en`/`tr`) React views.

### Phase 1 Verification Results (Linux Docker `dijitalmiras-dev`, PASSED)
- `npm run typecheck` (`tsc --noEmit`): passed with 0 errors.
- `npm run build` (`vite build`): passed in `2.71s`.
- `cargo test --workspace`:
  - `coldshelf-core` unit tests: 7 passed, 0 failed.
  - `coldshelf-core` integration tests (`tests/roundtrip.rs`): 2 passed, 0 failed (single-volume Steam roundtrip + `.acf`, multi-volume split ISO roundtrip with `VolumeProvider` swaps, and corrupted chunk `ChecksumMismatch` check).
- `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 errors and 0 warnings.
- `coldshelf-cli` E2E ISO smoke test (`advise -> pack --preset custom --custom-mb 1 --iso -> verify -> restore -> diff -r`): `VERIFIED OK`, `RESTORED OK`, byte-identical directory diff (`CLI_SMOKE_OK`).

---

## 2026-11-26 — Phase 1 Real-Host Windows Verification & Live Store Audit

### Toolchain & Native Build Verification (Windows `x86_64-pc-windows-msvc`, PASSED)
- Installed native toolchain verified: `rustc 1.100.0`, `cargo 1.100.0`, Visual Studio 2022 Build Tools (`Desktop development with C++`).
- `cargo build --workspace`: compiled cleanly on Windows.
- `cargo test --workspace`: all 7 unit tests and 2 integration round-trip tests passed (`0 failed`).
- `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 errors and 0 warnings.

### Windows Store Discovery Fixes & Audit
- **GOG `.info` Integer Schema Version Fix:** Real GOG Galaxy `goggame-1163487128.info` uses `"version": 1` (integer) alongside `"buildId"`. Updated `GogInfoFile.version` in `crates/coldshelf-core/src/stores/gog.rs` to `Option<serde_json::Value>` and added `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games` + `HKLM\SOFTWARE\GOG.com\Games` Windows Registry discovery via `winreg`.
- **Steam Registry & Runtime Filtering:** Added `HKCU\Software\Valve\Steam\SteamPath` registry lookup and excluded `Steamworks Common Redistributables` (`appid == "228980"`).
- **Test Isolation:** Added `scan_paths_only` and `scan_games_isolated` so unit/integration tests remain isolated from host-installed games.
- **`coldshelf scan --json` Result:** Detected all **11** real installed games on the Windows host (8 Steam, 1 GOG `The Coma: Recut`, 2 Epic `Astro Duel 2` & `TWD The Telltale Definitive Series`).

### Non-Destructive Real-Game Round-Trip Test (`Astro Duel 2`, 571 files / 108,094,888 B)
- `coldshelf advise`: estimated `41.78 MiB` (`40.5%` of `103.09 MiB`); actual Zstd-6 archive compressed to `63,713,804 B`.
- **Mode A (Standard Archive):** `pack -> verify -> restore` restored all **571** files with `0` SHA-256 differences against the original installation.
- **Mode B (Split ISO, `--preset custom --custom-mb 25 --iso`):** Generated 3 sequential ISOs (`Disk1.iso`, `Disk2.iso`, `Disk3.iso`), ran `verify` and `restore` directly from `Disk1.iso` across all 3 ISOs, restoring all **571** files with `0` SHA-256 differences.
- Cleaned up temporary test directory (`%TEMP%\coldshelf-live-test`); original game directory untouched.

---

## 2026-11-26 — Phase 2 Kickoff (Phases 2.1 & 2.2)

- Expanded [ROADMAP.md](./ROADMAP.md), [SPEC.md](./SPEC.md), and [ARCHITECTURE.md](./ARCHITECTURE.md) for Phase 2.1 (Amazon Games adapter, strict dynamic OS-level removable storage enforcement, Best-Fit single-media recommender, Unified 3-state Game Status + SQLite Catalog) and Phase 2.2 (OS-keyring credentials + Steam/GOG/Epic/Amazon owned-library sync + Library UI filters).
- Enforced strict host safety policy: zero writes to any connected physical drive during testing; all automated tests isolated inside `tempfile::tempdir()`.

### Phase 2.1 + 2.2 Verification & Strictly Read-Only Host Audit (PASSED)
- **Automated Verification Gates:**
  - `npm run typecheck` (`tsc --noEmit`): 0 errors.
  - `npm run build` (`vite build`): `2.12s` clean bundle.
  - `cargo test --workspace`: **14** unit tests + **2** roundtrip integration tests passed (`0 failed`), all strictly inside `tempfile::tempdir()`.
  - `cargo clippy --workspace --all-targets -- -D warnings`: 0 errors, 0 warnings.
- **Read-Only Dynamic Storage Classification (`coldshelf storage`):**
  - `C:\` (`NTFS`, `Bus: Nvme`, `StandardData`, `899.79 / 1906.72 GiB`) -> `BlockedInternalFixed`
  - `D:\` (`Yeni Birim`, `NTFS`, `Bus: Sata`, `StandardData`, `223.40 / 223.55 GiB`) -> `BlockedInternalFixed`
  - `E:\` (`Ventoy`, `exFAT`, `Bus: Usb`, `StandardData`, `113.84 / 115.43 GiB`) -> `EligibleRemovable`
  - `F:\` (`VTOYEFI`, `FAT`, `Bus: Usb`, `EfiSystemPartition`, `4.30 / 31.74 MiB`) -> `FilteredSystemBootOrSmall`
  - `G:\` (`7_8GB`, `FAT32`, `Bus: Usb`, `StandardData`, `7.25 / 7.25 GiB`) -> `EligibleRemovable`
- **Full Installed Store Scan (`coldshelf scan`):** 12/12 real games detected across Steam (8), Epic (2), GOG (1), and Amazon Games (1: `10 Second Ninja X`).
- **Dry-Run Best-Fit Matrix (`coldshelf recommend`, zero bytes written):**
  - `10 Second Ninja X` (`350.20 MiB` req) -> `G:\ (7_8GB)`
  - `The Coma: Recut` (`870.15 MiB` req) -> `G:\ (7_8GB)`
  - `Darksiders Genesis` (`5.56 GiB` req) -> `G:\ (7_8GB)`
  - `Warframe` (`30.83 GiB` req) -> `E:\ (Ventoy)`
  - `Baldur's Gate 3` (`85.70 GiB` req) -> `E:\ (Ventoy)`

### Smart Media Advisor Calibration (2026-11-26)
- Upgraded `advise_media` in `crates/coldshelf-core/src/advisor/mod.rs` to size-weighted multi-offset Zstd sampling (top 32 largest files + 16 stratified files, start/mid/end 128 KiB slices) plus a `+12%` conservative safety margin (`1.12x`, capped at `1.03x` original + tar headers).
- `cargo test --workspace`: **15** unit tests + **2** roundtrip integration tests passed (`0 failed`).
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 errors, 0 warnings.
- Read-only `coldshelf recommend` check on `Astro Duel 2` now estimates `73.01 MiB` (`70.8%`), safely above the Phase 1 measured `60.76 MiB` (`63,713,804 B`) archive size. `Darksiders Genesis` (`8.20 GiB` req) and `Baldur's Gate 3` (`120.71 GiB` req) now avoid false fits on `G:\` (`7.25 GiB`) and `E:\` (`113.84 GiB`), respectively.

### Phase 2.3 + 2.4 Completion & Full Verification (2026-11-26)
- **Phase 2.3 (Media Artwork & 300 DPI A4 Print Studio):**
  - Added `crates/coldshelf-core/src/artwork/mod.rs` with OS keyring SteamGridDB v2 API key storage (`save_steamgriddb_api_key`, `has_steamgriddb_api_key`), cover/hero/logo fetching + Steam public CDN fallback (`fetch_game_artwork`), and archive embedding (`embed_artwork_into_archive` into `.coldshelf/artwork/`).
  - Added `crates/coldshelf-core/src/print_studio/mod.rs` pure-Rust 300 DPI A4 PDF 1.4 generator (`generate_case_pdf`) supporting PS4/PS5 Blu-ray wrap (`273x161mm`), Standard DVD wrap (`273x183mm`), CD Jewel booklet+tray, and 6-up USB/SD/Disc sticker sheets with crop marks, dashed spine folds, 90° rotated spine labels, and JPEG `/DCTDecode` XObject cover embedding.
  - Added CLI `coldshelf print-case`, Tauri commands (`save_steamgriddb_key`, `has_steamgriddb_key_cmd`, `fetch_game_artwork_cmd`, `generate_case_pdf_cmd`), and localized `PrintStudioView.tsx` + `SettingsView.tsx` SteamGridDB card.
- **Phase 2.4 (Sync-Back & Reed-Solomon `GF(2^8)` Bit-Rot Parity Recovery):**
  - Added `crates/coldshelf-core/src/parity/mod.rs` systematic Cauchy Reed-Solomon encoder/decoder over `GF(2^8)` (`generate_volume_parity`, `scan_shelf_health`, `repair_shelf_volume`) storing `.coldshelf/parity/parity_meta.json` and `shard_pXXX.rs` shards; wired optional `--parity` / `parityRedundancyPct` directly into `pack_archive`.
  - Added `crates/coldshelf-core/src/syncback/mod.rs` (`compute_sync_diff`, `apply_sync_back`) rejecting read-only `.iso` targets, staging atomic updates, preserving artwork + `archive_id`, and regenerating parity when configured.
  - Added CLI `coldshelf pack --parity`, `coldshelf sync-back`, and `coldshelf health [--repair]`, Tauri commands, and localized `ArchiveWizard.tsx` / `MediaView.tsx` controls.
- **Final Verification Gates (PASSED — zero writes to connected physical media):**
  - `npm run typecheck && npm run build`: exit 0 (`dist/` built in `2.07s`).
  - `cargo build --workspace`: exit 0.
  - `cargo test --workspace -j 1`: **22** unit tests + **3** roundtrip integration tests passed (`0 failed`), all strictly inside `tempfile::tempdir()`.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (0 errors, 0 warnings).

---

## 2026-11-26 — Phase 2.5 Kickoff: Console Experience, Visual Polish & Strict UI Testing

- Updating [ROADMAP.md](./ROADMAP.md), [SPEC.md](./SPEC.md) (`v1.1` `.coldshelf/extras/` backward-compatible extension), and [ARCHITECTURE.md](./ARCHITECTURE.md) before implementation.
- Fixing `GameEntry` camelCase serde mapping (`installPath` / `storeAppId` / `sizeBytes`) causing `recommend_best_fit_cmd` missing `gamePath` errors, adding Back/Change Game navigation in Archive Wizard, implementing Phase 2.5 ("Görsel Şölen") modules, and setting up Vitest + Testing Library user-flow tests.

### Phase 2.5 Verification & Completion (PASSED — 2026-11-26)
- **Bugfixes Verified:**
  - `crates/coldshelf-core/src/model.rs`: Added `#[serde(rename_all = "camelCase")]` to `GameEntry` (+ `ipc_dto_serde_uses_camel_case_contract` unit test) so `selectedGame.installPath` reaches `recommend_best_fit_cmd({ gamePath, compressionLevel })` accurately.
  - `src/components/ArchiveWizard.tsx`: Added **Back to Library**, **Change Game**, quick game switcher dropdown, Extras file picker, and missing-install-path guard.
- **Phase 2.5 Features Implemented:**
  - `2.5.1`: `StatsHeroStrip.tsx` + `ColdShelfCatalog::compute_catalog_stats` (`get_catalog_stats_cmd`).
  - `2.5.2`: `src/utils/ambientPalette.ts` (HTML5 Canvas color extraction + `--ambient-*` CSS vars) + Settings toggle.
  - `2.5.3`: `MediaRitualOverlay.tsx` + `src/utils/soundFx.ts` (Web Audio lock-in chime) + Settings toggle hooked to `coldshelf://media-mounted`.
  - `2.5.4`: `ShelfView.tsx` interactive 3D Virtual Shelf spines + CSS 3D `rotateY` front/back Case Inspector + Gamepad/Keyboard navigation.
  - `2.5.5`: `.coldshelf/extras/` bundling in `archive/mod.rs` (`pack_archive`), `coldshelf.toml` v1.1 `[extensions.extras]`, ISO & directory `list_archive_extras` / `read_archive_extra_preview_cmd`, CLI `--extra`, and `ExtrasViewer.tsx` inside `RestoreWizard.tsx`.
- **Automated Verification Gates (zero writes to connected physical media):**
  - `npm run test` (Vitest + Testing Library): **2 test files, 5 tests passed** (`i18n.parity.test.ts` + 5 simulated user flows in `app.userflow.test.tsx`).
  - `npm run typecheck && npm run build`: exit 0 (`dist/` built cleanly in `2.15s`).
  - `cargo test --workspace -j 1`: **23 unit tests + 4 roundtrip integration tests passed** (`0 failed`), strictly isolated in `tempfile::tempdir()`.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).

---

## 2026-11-26 — Phase 2.6 Kickoff: Multi-Game Vault & Smart Bundle Planner

- Updating [SPEC.md](./SPEC.md) (`v1.2` `coldshelf-vault.toml` multi-game layout), [ROADMAP.md](./ROADMAP.md), and [ARCHITECTURE.md](./ARCHITECTURE.md) before code implementation.
- Strict host safety policy remains enforced: zero writes to any connected physical drive during automated tests or dry-run `coldshelf plan-vault` verification.

### Phase 2.6 Verification & Read-Only Host Dry-Run (PASSED — 2026-11-26)
- **Automated Verification Gates (strictly inside `tempfile::tempdir()`, zero writes to physical drives):**
  - `npm run test` (Vitest + Testing Library): **2 test files, 7 tests passed** (`i18n.parity.test.ts` + Flows 1–7 in `app.userflow.test.tsx`, including Companion bundle apply, `start_vault_archive_job`, and Multi-Game Vault Media Ritual restore).
  - `npm run typecheck && npm run build`: exit 0 (`dist/` built cleanly in `2.42s`).
  - `cargo build --workspace`: exit 0.
  - `cargo test --workspace -j 1`: **26 unit tests + 5 roundtrip integration tests passed** (`0 failed`), covering franchise/Valve-universe clustering, 0/1 knapsack Space Maximizer vs Max Game Count scenarios, and `pack-vault -> append -> inspect -> verify -> single-game restore` round-trip.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- **Strictly Read-Only Live Host Dry-Run (`coldshelf plan-vault`):**
  - `coldshelf.exe plan-vault --drive E:\` (`Ventoy`, `113.84 GiB` free, Auto Best-Fit):
    - `[BEST_FIT] Space Maximizer (Optimal Fit)` — 4 games (`Counter-Strike 2` ~60.82 GiB, `Dead Cells` ~1.08 GiB, `Dying Light 2: Reloaded Edition` ~51.62 GiB, `TBH: Task Bar Hero` ~230.44 MiB) -> `113.74 GiB / 113.84 GiB` (**99.9% used**, `105.92 MiB` left).
    - `[MAX_COUNT] Max Game Count (9 Titles)` — 9 games -> `103.50 GiB / 113.84 GiB` (**90.9% used**, `10.34 GiB` left).
  - `coldshelf.exe plan-vault --drive G:\ --anchor "The Coma: Recut"` (`7_8GB`, `7.25 GiB` free, Anchor `gog:1163487128`):
    - `[BEST_FIT] Space Maximizer Companion Pack` — 6 games (`The Coma: Recut [ANCHOR]` + `10 Second Ninja X` + `Astro Duel 2` + `Dead Cells` + `TBH: Task Bar Hero` + `Wallpaper Engine`) -> `3.08 GiB / 7.25 GiB` (**42.5% used**, `4.17 GiB` left).

---

## 2026-11-26 — Phase 2.7 Kickoff: Keyless Universal Metadata Engine & Unified Console UI Overhaul ("Tactile Hardware Vault")

- Updated [ROADMAP.md](./ROADMAP.md) and [ARCHITECTURE.md](./ARCHITECTURE.md) with Phase 2.7 architecture (`coldshelf-core::metadata` 3-tier keyless resolver, SQLite `game_metadata` cache, progressive `coldshelf://metadata-updated` stream, Top Console Bar, Artwork-First Hero + 2:3 posters, `useInputMode` + HUD footer, and Slide-Over Hardware Drawers).
- Host safety policy unchanged: zero writes to physical drives during tests.

### Phase 2.7 Verification Gates (PASSED — 2026-11-26)
- **Automated Verification Gates (strictly inside `tempfile::tempdir()`, mock JSON fixtures, zero writes to physical drives):**
  - `npm run test` (Vitest + Testing Library): **2 test files, 8 tests passed** (`i18n.parity.test.ts` + Flows 1–8 in `app.userflow.test.tsx`, covering Slide-Over Archive/Restore drawers, standalone `Physical Shelf` tab, live progressive `coldshelf://metadata-updated` Hero enrichment, `Q`/`E` tab switching, and adaptive HUD footer).
  - `npm run typecheck && npm run build`: exit 0 (`dist/` built cleanly in `2.33s`).
  - `cargo build --workspace`: exit 0.
  - `cargo test --workspace -j 1`: **32 unit tests + 5 roundtrip integration tests passed** (`0 failed`), including title normalization, Steam `storesearch`/`appdetails` JSON fixtures, GOG catalog JSON fixture, Tier 1 offline Steam `librarycache` extraction, and SQLite `game_metadata` persistence.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).

---

## 2026-11-26 — Phase 2.8: Production Hardening, Modular Refactoring, CI/CD, IPC Contract & Parity Optimization

### 1. Distribution, Reproducibility & Repository Polish
- **Real Brand Identity & Icons:** Authored [assets/brand/coldshelf-logo.svg](./assets/brand/coldshelf-logo.svg) ("Tactile Hardware Vault" obsidian + archival amber/orange cartridge/vault emblem) and generated full desktop raster assets under `src-tauri/icons/` (`32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, `icon.icns`), replacing all tiny placeholders.
- **Deterministic Builds (`Cargo.lock`):** Removed `Cargo.lock` from `.gitignore` so workspace builds across developer machines and CI are 100% reproducible.
- **GitHub Actions CI & PR Governance:** Added [.github/workflows/ci.yml](./.github/workflows/ci.yml) (Frontend typecheck/vitest/build + Windows/Ubuntu Rust `test`/`clippy`/`build` matrix) and [.github/PULL_REQUEST_TEMPLATE.md](./.github/PULL_REQUEST_TEMPLATE.md) (verification checklist + Source-Available `LICENSE`, `CONTRIBUTING.md` Contributor License Grant, Clean-Room, and Zero-Hardcoding acknowledgments).
- **Production `README.md` & Asset Protocol:** Rewrote [README.md](./README.md) with value-comparison table, store & media matrices, feature overview, `coldshelf-cli` quickstart, and build instructions. Enabled `protocol-asset` and scoped `assetProtocol` paths in `src-tauri/Cargo.toml` / `src-tauri/tauri.conf.json`.

### 2. Architecture Refactoring & Rust <-> TypeScript IPC Synchronization
- **Unified `metadata` & `artwork` Pipeline:** Consolidated duplicated HTTP download, URL extension detection, cache naming, and Steam CDN logic into `crates/coldshelf-core/src/metadata/{mod.rs, providers.rs}` with pluggable optional SteamGridDB support; slimmed `crates/coldshelf-core/src/artwork/mod.rs` to a clean compatibility facade.
- **Decomposed Oversized Files (Zero Regressions):**
  - `src/components/ArchiveWizard.tsx` -> `src/components/archive-wizard/` (`ArchiveWizard.tsx`, `DriveAndIsoSelector.tsx`, `VaultPlannerPanel.tsx`, `ExtrasSelector.tsx`, `ArchiveProgressPanel.tsx`, `types.ts`, `index.ts`)
  - `src/components/SettingsView.tsx` -> `src/components/settings/` (`SettingsView.tsx`, `GeneralSettings.tsx`, `StorePathsSettings.tsx`, `AccountsSettings.tsx`, `MetadataSettings.tsx`, `index.ts`)
  - `src-tauri/src/commands.rs` -> `src-tauri/src/commands/` (`mod.rs`, `library.rs`, `archive.rs`, `restore.rs`, `vault.rs`, `storage.rs`, `accounts.rs`, `media.rs`)
  - `crates/coldshelf-cli/src/main.rs` -> `crates/coldshelf-cli/src/commands/` (`mod.rs`, `scan.rs`, `archive.rs`, `vault.rs`, `restore.rs`, `media.rs`) + slim CLI dispatch
  - `crates/coldshelf-core/src/vault_planner/mod.rs` -> `affinity.rs`, `knapsack.rs`, `scenarios.rs`, `mod.rs`
  - `crates/coldshelf-core/src/restore/mod.rs` -> `source.rs`, `verify.rs`, `extract.rs`, `store_register.rs`, `mod.rs`
- **`ts-rs` IPC Synchronization & Latent Drift Fix:** Derived `ts_rs::TS` across shared IPC structs/enums, generated [src/types/generated/ipc-types.ts](./src/types/generated/ipc-types.ts), and re-exported from [src/types/ipc.ts](./src/types/ipc.ts). The new [src-tauri/tests/ipc_contract.rs](./src-tauri/tests/ipc_contract.rs) contract test caught and resolved a real latent mismatch (`MediaPreset::Cd700` serialized as `"cd700"` instead of `SPEC.md`/`en.json`/`tr.json` `"cd_700"` — fixed with `#[serde(rename = "cd_700", alias = "cd700")]`).

### 3. Medium-Game Compression & Reed-Solomon Parity Benchmark (Ephemeral `%TEMP%\coldshelf-bench`)
- **Target Selected Dynamically via `coldshelf scan --json`:** `Darksiders Genesis` (`10,795,814,353` bytes / `10.05 GiB` raw -> `10,343,878,674` bytes / `9.63 GiB` = `9,864.69 MiB` Zstd-6 compressed). Zero writes to removable drives or original game files; all temporary artifacts were written strictly to `%TEMP%\coldshelf-bench` and deleted immediately (`Test-Path "$env:TEMP\coldshelf-bench"` = `False`).
- **Bottleneck Findings & Optimizations:**
  1. Initial `pack` bottleneck: `HashingReader` invoked `CliProgress` every 8 KiB with unthrottled `eprint! + stderr.flush()` (producing 33.8 MB stderr log and hitting the 600s watchdog at 21.2%) plus single-threaded Zstd. Fixed via `1 MiB` `BufReader`, `4 MiB` / `150ms` progress throttling, and `zstdmt` (1–8 worker threads).
  2. Parity bottleneck (`crates/coldshelf-core/src/parity/mod.rs`): Unoptimized full-buffer `fs::read` + bit-by-bit `gf_mul` exceeded `10 GiB` RAM on the 9.63 GiB archive. Optimized (100% format-identical) with precomputed 64 KiB `GF_MUL_TABLE`, streaming 1 MiB file BLAKE3 hashing, seekable `LogicalPayloadReader`/`LogicalPayloadWriter`, bounded 4 MiB stripe buffers, and `rayon` parallel 64 KiB sub-block XOR/LUT loops + parallel shard hashing.

| Operation / Metric | Before (`parity/mod.rs` unoptimized) | After (Optimized `parity/mod.rs` + `zstdmt`) | Gate Target |
| :--- | :--- | :--- | :--- |
| `pack` (Zstd-6, no parity) | `455.69s` (cold cache, `22.59 MiB/s`, `200.04 MiB` RSS) *(after `CliProgress`/`zstdmt` fix; raw unthrottled hit `600s` at 21.2%)* | **`86.68s`** (`118.77 MiB/s`, `175.67 MiB` peak RSS) | — |
| `pack --parity 5` total elapsed | **Aborted at `363.01s`** (exceeded 10 GiB RSS watchdog) | **`99.88s`** | — |
| **Isolated Reed-Solomon Parity** | **Failed (OOM risk > 10 GiB)** | **`13.19s` -> `747.66 MiB/s`** | **`>= 150 MiB/s`** (PASS) |
| **Peak RSS (`pack --parity 5`)** | **`10,733.73 MiB` (~10.48 GiB)** | **`194.64 MiB`** (**55x reduction**) | **`<= 512 MiB`** (PASS) |
| `health` verification scan | Skipped (parity generation aborted) | **`6.04s`** (`1,632.96 MiB/s`, `73.38 MiB` peak RSS) | **`<= 512 MiB`** (PASS) |

### 4. Final Verification Gates & Production Tauri Artifacts (PASSED)
- `npm run typecheck`: exit 0 (0 errors).
- `npm test` (Vitest): **3 test files, 15 tests passed** (`i18n.parity.test.ts` 1, `ambientPalette.test.ts` 7, `app.userflow.test.tsx` 7).
- `npm run build`: exit 0 (`dist/` built in `2.45s`).
- `cargo test --workspace -j 1`: **36 `coldshelf-core` unit tests** (including multi-file multi-stripe boundary repair & naive-reference equivalence) + **5 `roundtrip` integration tests** + **2 `ipc_contract` tests** passed (`0 failed`).
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- `npm run tauri build`: exit 0, producing:
  - `target/release/coldshelf-app.exe` (`17,219,072` B / `16.42 MiB`)
  - `target/release/bundle/msi/ColdShelf_0.1.0_x64_en-US.msi` (`6,492,160` B / `6.19 MiB`)
  - `target/release/bundle/nsis/ColdShelf_0.1.0_x64-setup.exe` (`4,649,236` B / `4.43 MiB`)
- Guardrail checks: `crates/coldshelf-core/src/accounts/amazon.rs` untouched (`git diff --quiet` exit 0); `%TEMP%\coldshelf-bench` completely deleted (`Test-Path` = `False`).

---

## 2026-11-26 — Phase 2.9: Direct In-App Store Login Overhaul & Interactive Vector Box Art Print Studio

### 1. Part A — Direct In-App Store Login (`src-tauri/src/auth_webview.rs`, `coldshelf-core::accounts`, UI)
- **Zero-Infostealer Isolated Auth Webview Broker:** Implemented [src-tauri/src/auth_webview.rs](./src-tauri/src/auth_webview.rs) opening secondary per-store `WebviewWindow` instances with dedicated `data_directory` storage (`<config_dir>/coldshelf/auth_sessions/<store>`). Never reads external browser or third-party launcher cookies/tokens on disk; signing out deletes OS keyring credentials AND wipes the isolated store webview session directory.
- **Direct One-Click Store Flows:**
  - **Steam:** First-party `steamcommunity.com/login/home/` flow automatically capturing `SteamID64`, persona name, and web session `webapi_token` (using `IPlayerService/GetOwnedGames/v1/?access_token=...` + `rgGames` JSON fallback for private profiles) with zero manual Steam Web API key.
  - **GOG:** Automatic `on_navigation` interception of `embed.gog.com/on_login_success?code=...` and OAuth2 token persistence in OS keyring.
  - **Epic Games:** Isolated webview script extracting `authorizationCode` from `/id/api/redirect` JSON cleanly into OS keyring.
  - **Amazon Games:** PKCE S256 OAuth helper (`crates/coldshelf-core/src/accounts/amazon.rs`) plus resilient local SQLite catalog reconciliation fallback (`link_amazon_with_fallback`) so local owned titles always stay synced cleanly.
- **UI & Library Discovery:** Overhauled `AccountsSettings.tsx` with one-click `"Sign in with [Store]"`, account status badge/username/count/timestamp, `Sync Now` / `Sign Out`, and a collapsible `"Advanced / Manual Token Fallback"` disclosure; added non-installed cloud badges & sign-in CTA in `LibraryView.tsx`.

### 2. Part B — Interactive Vector Box Art & 300 DPI UTF-8 Print Studio (`coldshelf-core::print_studio`, `catalog`, `src/components/print-studio/`)
- **Unified Metadata Hydration & WCAG Adaptive Palette:** Added `resolve_single_game_metadata_cmd` on-demand hydration when picking any installed, archived, or cloud game in Print Studio, plus `extract_palette_from_image` (`crates/coldshelf-core/src/print_studio/palette.rs`) enforcing `>= 4.5:1` WCAG 2.1 contrast.
- **Parametric `BoxArtDesign` & 6 Exact-mm Templates:** Added versioned `BoxArtDesign` (`ts-rs`) across `bluray_case` (`273×161 mm`), `dvd_case` (`273×183 mm`), `cd_jewel` (`120×120` + `150×118 mm`), `game_card` (`63×88 mm` front/back), `papercraft_insert` (`240×150 mm` fold holder with USB/MicroSD cut guides), and `sticker_sheet` (6x A4 media labels).
- **True UTF-8/Turkish Vector PDF Engine:** Replaced legacy Latin-only PDF generation with `krilla` + embedded `dejavu` TrueType fonts (`Sans`, `Sans Bold`, `Sans Mono`) rendering full Turkish Unicode (`ğ, Ğ, ş, Ş, ı, İ, ö, Ö, ü, Ü, ç, Ç`), pure-Rust vector QR matrices (`qrcode`), 300 DPI PNG/JPEG/WebP imagery, bleed/crop marks, dashed fold guides, and a `50 mm` calibration ruler (`crates/coldshelf-core/src/print_studio/pdf_vector.rs`).
- **Persistent Output Folder, OS Open/Reveal & History Gallery:** Replaced `%TEMP%` defaults with persistent `Documents/ColdShelf/PrintStudio/` (configurable in `StorePathsSettings`), added `open_path_in_os_cmd` / `reveal_path_in_folder_cmd`, added SQLite `print_designs` CRUD + sequential `#001` catalog numbering in `ColdShelfCatalog`, and built modular `src/components/print-studio/` (`GamePickerSidebar`, live drag-to-pan 2D/3D `BoxArtSvgCanvas`, `CustomizationInspector` with Auto-Design Smart Reset, and `SavedDesignsGallery`).

### 3. Verification Gates (PASSED — 2026-11-26)
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- `cargo test --workspace -j 1`: **54 Rust tests passed, 0 failed** (`47` `coldshelf-core` unit tests including UTF-8 Turkish vector PDF across all 6 templates, WCAG adaptive palette, QR matrix, `print_designs` SQLite CRUD inside `tempfile::tempdir()`, Steam/GOG/Epic/Amazon account parsers + `5` `roundtrip` integration tests + `2` `ipc_contract` tests verifying `src/types/generated/ipc-types.ts` parity).
- `npm run typecheck`: exit 0 (`0 errors`).
- `npm test` (Vitest): **3 test files, 17 tests passed** (`i18n.parity.test.ts` 100% EN/TR key parity, `ambientPalette.test.ts` 7 tests, `app.userflow.test.tsx` Flows 1–10).
- `npm run build`: exit 0 (`dist/` built cleanly in `2.60s`).
- Host safety verified: zero writes outside workspace / `tempfile::tempdir()`.

---

## Phase 2.10 — Crash Root-Cause Audit, Stability/Performance Optimization, Extended Store Fix & Multi-Source Metadata Engine

### 1. Crash & Stability Root-Cause Report (Part A)
1. **WebView2 Auth Login Crash (`src-tauri/src/auth_webview.rs`, `commands/accounts.rs`):**
   - **Root Cause:** Synchronous `win.close()` inside `WebviewWindowBuilder::on_navigation` caused re-entrant Windows WebView2 COM navigation panics; duplicate `open_store_login_webview` calls raced on the same `data_directory` while WebView2 still held file handles; and `wipe_auth_session_dir` could fail silently under active locks.
   - **Fix:** Made auth commands `async fn`, focused an already-open auth window instead of rebuilding on duplicate label, deferred `win.close()` via `defer_close_webview` (`60ms` delay + `app_handle.run_on_main_thread(...)`), cleanly resolved pending receivers on `WindowEvent::CloseRequested`/`Destroyed`, retried `wipe_auth_session_dir` up to 8×350ms, and enforced explicit `15–25s` HTTP timeouts across OAuth/XBL/XSTS/TitleHub/PSN requests.
2. **Main-Thread IPC Blocking & SQLite Contention (`src-tauri/src/commands/*`, `crates/coldshelf-core/src/catalog/mod.rs`):**
   - **Root Cause:** Blocking SQLite queries, Windows registry/filesystem walks, HTTP metadata enrichment, and PDF generation ran synchronously inside Tauri commands on the GUI thread, while SQLite lacked `WAL` mode and `busy_timeout`.
   - **Fix:** Converted blocking IPC commands (`accounts`, `library`, `storage`, `media`, `restore`, `archive`, `vault`) to `async fn` + `tauri::async_runtime::spawn_blocking`; configured `WAL` journal mode, `synchronous = NORMAL`, and `busy_timeout(5000ms)` in `catalog/mod.rs`.
3. **Non-Test Panics & Diagnostics (`archive/mod.rs`, `print_studio/pdf_vector.rs`, `src-tauri/src/diagnostics.rs`):**
   - **Root Cause:** Remaining non-test `.expect()` / `.unwrap()` calls could panic on malformed/missing inputs, and crashes left no local trace.
   - **Fix:** Eliminated all non-test `.unwrap()` / `.expect()` calls across `crates/coldshelf-core/src` and `src-tauri/src`, replacing them with structured `Result` / `.unwrap_or(...)` fallbacks; installed a global Rust panic hook + 2 MiB rotating `<app_log_dir>/coldshelf.log` and `log_frontend_error_cmd`.
4. **Frontend Crashes, Render Storms & Memory Churn (`src/`):**
   - **Root Cause:** Unhandled component/async errors blanked the screen; React 19 StrictMode could leak `listen()` unlisteners; unbatched `coldshelf://metadata-updated` triggered full library re-renders; `useInputMode` / `useGamepad` dispatched redundant `setState` calls inside `requestAnimationFrame`; and full-resolution poster sampling in `ambientPalette.ts` stressed canvas memory.
   - **Fix:** Added themed `ErrorBoundary` wrapping root + views, global `window.error` & `unhandledrejection` traps, StrictMode-safe `subscribeEvent`, `200ms` metadata update batching, RAF `setState` equality guards + proper cleanup, `100ms` debounced `32×32` offscreen canvas palette extraction with in-memory URL caching, `loading="lazy"` + `decoding="async"` posters, and safe `<img>` `onError` guards.

### 2. Xbox & Extended Store Detection Audit (Part B)
- **Root Causes Found:**
  1. `PathBuf::from(env::var_os("SystemDrive")).join("XboxGames")` produced drive-relative `C:XboxGames` instead of `C:\XboxGames` across `xbox.rs`, `ea.rs`, `gog.rs`, and `epic.rs`.
  2. `XboxAdapter` ignored `.GamingRoot` (`"RGBX"` magic + UTF-16LE relative folder pointer) across mounted fixed volumes.
  3. `XboxAdapter` did not query `HKLM\SOFTWARE\Microsoft\GamingServices\{PackageRepository\Root, GameConfig}` or `HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages` for `WindowsApps`/protected installs.
- **Fixes Applied (`stores/mod.rs`, `stores/xbox.rs`, `stores/{ea,ubisoft,epic,gog}.rs`, `accounts/{xbox,playstation}.rs`):**
  - Added `join_drive_root` + dynamic `mounted_fixed_drive_roots()` (`GetLogicalDriveStringsW` / `GetDriveTypeW == DRIVE_FIXED`).
  - Implemented 3-tier dynamic Xbox discovery (`.GamingRoot` `RGBX` parsing, `MicrosoftGame.config` + `AppxManifest.xml` parsing with `ms-resource:` indirect string fallback and DLC/framework exclusion, GamingServices/AppModel registry discovery, and `inspect_xbox_archival_capability` separating readable GDK folders from OS-protected `WindowsApps`/EFS packages without panicking).
  - Updated `StoreKind::is_archivable()` / `GameEntry::is_archivable()` and `UnifiedGameEntry.archival_blocked_reason` (`"protected_xbox_package"` vs `"catalog_only_store"`).
  - Upgraded Xbox Live MSA OAuth2 -> XBL -> XSTS -> TitleHub flow (`accounts/xbox.rs`) and hardened PSN NPSSO session fallback + catalog-only modeling (`accounts/playstation.rs`).
- **Live Read-Only Host Discovery Audit (`cargo run -p coldshelf-cli -- scan --json`):**
  - Detected **16 installed games total** with zero writes to host drives/directories:
    - **Xbox (3):** `DOOM: The Dark Ages` (`9PH9X0760B0T`, `112033269174` B), `Minecraft Dungeons II` (`9P5786PJB9RP`, `9746835424` B), `Minecraft Launcher` (`9PGW18NPBZV5`, `6488638` B) — while cleanly excluding `DOOM- The Dark Ages Void DOOM Slayer Skin` DLC, `GameSave`, and system UWP packages.
    - **Steam (8), Epic (2), GOG (1), Amazon (1), EA (1: `EA SPORTS FC 27`, `16425884`, `75926575292` B)**.

### 3. High-Accuracy Multi-Source Keyless Metadata Engine (Part C)
- Built `crates/coldshelf-core/src/metadata/matcher.rs` (`MIN_MATCH_CONFIDENCE = 0.65`, generic algorithmic acronym/initialism matching, demo/OST/DLC penalties, zero-overlap rejection) and `providers_extended.rs` (Microsoft Store DisplayCatalog `bigIds`, Epic GraphQL, GOG Catalog `api.gog.com`, Amazon `ProductDetails.sqlite`, PCGamingWiki Cargo, Wikipedia).
- Enforced Steam Exact-ID Lock (flat + hashed `librarycache/<appid>/<hash>/` -> Steam CDN chain -> `appdetails` — never falling back to fuzzy search on another title), native Xbox/Epic/GOG/Amazon lookup paths, and scored cross-store fallback.
- Bumped `CURRENT_METADATA_SCHEMA_VERSION = 2` (auto-invalidating unlocked stale entries on startup while preserving user overrides) and added the non-intrusive Playnite-style **Fix Match** modal (`search_metadata_candidates_cmd` / `apply_metadata_match_cmd` setting `user_locked = true`) with full EN/TR i18n parity.

### 4. Final Verification Gates (PASSED — 2026-11-26)
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- `cargo test --workspace -j 1`: **72 Rust tests passed, 0 failed** (`65` `coldshelf-core` unit tests + `5` `roundtrip` integration tests + `2` `ipc_contract` tests verifying `src/types/generated/ipc-types.ts` parity).
- Non-test `.unwrap()` / `.expect()` audit across `crates/coldshelf-core/src` and `src-tauri/src`: **0 occurrences**.
- `npm run typecheck`: exit 0 (`0 errors`).
- `npm test` (Vitest): **4 test files, 21 tests passed** (`ambientPalette.test.ts` 7, `i18n.parity.test.ts` 1, `stability.and.fixmatch.test.tsx` 3, `app.userflow.test.tsx` 10).
- `npm run build`: exit 0 (`dist/` built cleanly in `2.81s`).
- Host safety verified: zero writes outside workspace / `tempfile::tempdir()`.

---

## Phase 2.11 — Playnite-Grade Store Auth/Sync Overhaul, Live Sync Progress, Aspect-Aware Artwork, Game Detail Drawer & Advisor Ceiling Fix

### 1. Part A — Smart Media Advisor Incompressible Ceiling Fix (`crates/coldshelf-core/src/advisor/mod.rs`, `DriveAndIsoSelector.tsx`)
- **Root Cause:** Applying a flat `1.12x` safety multiplier capped at `1.03x` caused already-compressed/encrypted games (~0.99 sampled ratio) to display `103.0%` (`> original_bytes`), even though Zstd emits uncompressed raw blocks (~0.1–0.2% framing + tar headers) for incompressible data.
- **Fix:**
  - Computed realistic tar + Zstd frame ceiling: `max_possible_archive_bytes = original_bytes + (original_bytes / 500) + (file_count * 1024) + 65_536`, applying `+12%` sampling safety margin ONLY when `base_ratio < 0.96` and clamping strictly to `<= max_possible_archive_bytes` (max `1.005` ratio).
  - Added `is_mostly_incompressible: bool` (`estimated_ratio >= 0.96`) to `MediaAdvisorReport`, surfacing an amber tip banner in `DriveAndIsoSelector.tsx` with a one-click `Use Fast Zstd-1` button when `compressionLevel > 1`.

### 2. Part B — Aspect-Ratio-Aware Artwork Pipeline, Multi-Source Search & Game Detail Modal
- **Header-Only Dimension Inspection & Portrait Preference (`coldshelf-core::metadata`):**
  - Added `inspect_image_dimensions_bytes`, `inspect_image_dimensions_path`, `classify_cover_aspect`, and `is_preferred_portrait` (`height > width`, `0.50..=0.88`) using `image::ImageReader`.
  - Expanded vertical poster sources with Lutris Public Keyless API (`lutris.net/api/games`), PCGamingWiki Cargo cross-store Steam/GOG ID hints, GOG v2/catalog `boxArtImage`/`coverVertical` preference, and Microsoft Store `Poster`/`BoxArt` `Height > Width` filtering, keeping landscape banners strictly as fallback if no vertical poster exists.
  - Added `CoverAspect` (`portrait | landscape | square`), `cover_aspect`, `cover_width`, `cover_height` to `GameRichMetadata` and SQLite `game_metadata`, bumping `CURRENT_METADATA_SCHEMA_VERSION = 3` so previously cached wide/mis-cropped covers re-fetch cleanly.
- **Anti-Cropping Landscape Rendering & Fix Match Fixes:**
  - Updated `LibraryView.tsx` (`PosterCard`) and `PrintStudioView.tsx` / `BoxArtSvgCanvas.tsx` (2D SVG & 3D preview) to render landscape covers with a blurred ambient background copy behind an uncropped centered `object-contain` / `xMidYMid meet` foreground.
  - Fixed `FixMetadataModal.tsx` Steam candidate thumbnails via `previewUrl` / `heroUrl` / Steam `header.jpg` fallback cycling on `onError` + `referrerPolicy="no-referrer"`, and filtered out `< 25%` low-confidence noise when higher-scoring candidates exist.
- **Interactive Game Detail Modal (`src/components/GameDetailModal.tsx`):**
  - Clicking any game card (or pressing `Enter` / Gamepad `A` while focused) opens `GameDetailModal` with full-bleed Hero Banner, Logo, Poster, Developer/Publisher/Year/Genres/Description, hardware & store telemetry (`Store`, `AppID`, `Status`, `Install Size`, `Install Path`, `Physical Shelf / Vault`), and direct actions (`Archive to Cold Storage`, `Restore from Shelf`, `Design Box Art`, `Fix Metadata Match`, `Open Install Folder`), closing on `Esc`, Gamepad `B`, or backdrop click.

### 3. Part C — Live Sync Progress & Playnite-Grade Store Auth/Sync Overhaul
- **Live Progress Stream & UI Fixes (`src-tauri`, `TopConsoleBar.tsx`, `AccountsSettings.tsx`):**
  - Added `AccountSyncProgress` (`coldshelf://account-sync-progress`) emitted across `auth_webview.rs` and `commands/accounts.rs`, displaying real-time game counts and page progress in both `TopConsoleBar` and the syncing store card in `AccountsSettings`.
  - Fixed `AccountsSettings` `authBanner` (`latestRef` subscription stability + `tone: "success" | "warning" | "error"`): cancelled logins and local fallback warnings render in amber warning styling with `<AlertTriangle />`, never green success.
- **OAuth Popups & User-Agent (`src-tauri/src/auth_webview.rs`):**
  - Added `on_new_window` (`NewWindowResponse::Create`) sharing the store's isolated `data_directory` and `MODERN_DESKTOP_UA` so Google/Apple/Microsoft SSO popups (e.g., GOG "Sign in with Google") open and complete cleanly.
- **Store Sync Overhauls (`crates/coldshelf-core/src/accounts/*`):**
  - **Steam:** Extracts `webapi_token` from `store.steampowered.com/pointssummary/ajaxgetasyncconfig`, queries `GetOwnedGames/v1` with `skip_unvetted_apps=0`, and falls back automatically to `rgGames` / authenticated `steamcommunity.com/profiles/{id}/games/?tab=all` HTML parsing on 401/403.
  - **Epic Games:** Full `nextCursor` pagination on `library-service.live.use1a.on.epicgames.com/library/api/public/items?includeMetadata=true`, filters out Unreal Engine (`namespace == "ue"`) and DLC/addon entries, merges launcher assets, and displays real `displayName` instead of raw UUIDs.
  - **Xbox:** Requests `maxItems=1000` + continuation tokens from TitleHub without over-filtering PC/Game Pass titles, queries `collections.mp.microsoft.com/v7.0/beneficiaries/me/products`, and deduplicates across local/TitleHub/Collections by `StoreId`/`TitleId`/normalized title.
  - **EA App:** Uses `ORIGIN_JS_SDK` -> `nucleus:rest` OAuth token extraction and queries `service-aggregation-layer.juno.ea.com/graphql` (with `gateway.ea.com` + `consolidatedentitlements` fallback).
  - **Ubisoft Connect:** Uses `connect.ubisoft.com/login` with `Ubi-AppId` (`314d4fef-e568-454a-ae06-43e3bece12a6`) and `Ubi-RequestedPlatformType: uplay`, querying `public-ubiservices.ubi.com` owned applications with actionable error diagnostics.
  - **Amazon Games:** Implements Device Registration (`A2UMVHOX7UP4V7`) + PKCE S256 (`/ap/signin` -> `api.amazon.com/auth/register`) and `NextToken`-paginated `gaming.amazon.com/api/distribution/entitlements` while preserving local `ProductDetails.sqlite` fallback.

### 4. Verification Gates (PASSED — 2026-11-26)
- `npm run typecheck` (`tsc --noEmit`): exit 0 (0 errors).
- `npm test` (Vitest): **4 test files, 23 tests passed** (`ambientPalette.test.ts` 7, `i18n.parity.test.ts` 1, `stability.and.fixmatch.test.tsx` 5, `app.userflow.test.tsx` 10).
- `npm run build` (`vite build`): exit 0 (`dist/` built cleanly in `2.43s`).
- `cargo test --workspace -j 1`: **81 Rust tests passed, 0 failed** (`74` `coldshelf-core` unit tests + `5` `roundtrip` integration tests + `2` `ipc_contract` tests verifying `src/types/generated/ipc-types.ts` parity), all strictly inside `tempfile::tempdir()`.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- Non-test `.unwrap()` / `.expect()` audit across `crates/coldshelf-core/src` and `src-tauri/src`: **0 occurrences**.
- Host safety verified: zero writes outside workspace / `tempfile::tempdir()`.


---

## Phase 2.12 — Built-In Duplicate Hider (Multi-Store Game Grouping & Top-Right Store Emblem Badges)

### 1. Multi-Tier Deduplication Engine & SQLite Exclusions (`crates/coldshelf-core/src/dedup/mod.rs`, `catalog/mod.rs`)
- **Non-Destructive Grouping:** Underlying SQLite `shelf_archives`, `owned_games`, and `game_metadata` remain keyed strictly by `(store, store_app_id)`. Grouping runs algorithmically at read/presentation time without hardcoding any game titles or franchise exceptions.
- **Sequel & Variant Guard + 3-Tier Matching:**
  - Extracts normalized title tokens, variant markers (`demo`, `soundtrack`/`ost`, `vr`, `remake`, `artbook`, `playtest`/trailing `beta`, `sdk`/`dedicated server`), and Arabic/Roman numeral sequences (ignoring parenthesized `(YYYY)` release years) so distinct sequels and variants never merge.
  - Matches cross-store entries via **Tier 1** (`canonical_id` resolved in `coldshelf-core::metadata` or matching locked/high-confidence `metadata.title + release_year`), **Tier 2** (strict normalized base title after trademark cleanup & generic trailing edition suffix removal), and **Tier 3** (guarded `0.5 * Jaro-Winkler + 0.5 * token Jaccard >= 0.90` with `<= 2` year delta when known), enforced inside a disjoint-store Union-Find structure.
- **Deterministic Primary Selection & Exclusions:** Prefers archivable `Installed` -> blocked `Installed` -> `ArchivedOnShelf` -> `OwnedCloudOnly`, breaking ties by configurable `storePriorityOrder` (`GOG -> Steam -> Epic -> Amazon -> EA -> Ubisoft -> Xbox -> PlayStation -> Manual`). Persists `dedup_exclusions` and `canonical_id` in SQLite (`ColdShelfCatalog`).

### 2. Tauri IPC, Vector Store Icons, Multi-Store Badges, Copy Switcher & Settings UI
- **Tauri Settings & Async Commands (`src-tauri/src/{state.rs, commands/library.rs, lib.rs}`):** Added `hideDuplicates`, `fuzzyDuplicateMatching`, and `storePriorityOrder` to `AppSettings`; registered `get_grouped_library_cmd`, `unmerge_duplicate_copy_cmd`, `reset_dedup_exclusions_cmd`, and `list_dedup_exclusions_cmd`; exported `StoreCopyStatus`, `StoreBadgeInfo`, and `GroupedGameEntry` in `src/types/generated/ipc-types.ts`.
- **UI & i18n (`src/`):** Added crisp inline vector `<StoreIcon />` SVGs for all 9 stores, rendered top-right multi-store badge pills (`data-testid="card-store-badges"`) on every `LibraryView` poster card with installed/shelf/cloud visual distinction and tooltips, upgraded `GameDetailModal` with an interactive **"Available Copies (N Stores)"** switcher + **"Split Duplicate (Show Separately)"** override button, made store/status/search filters group-aware, and added Duplicate Hider & store priority controls in `GeneralSettings` with 100% EN/TR i18n parity.

### 3. Verification Gates (PASSED — 2026-11-26)
- `npm run typecheck` (`tsc --noEmit`): exit 0 (`0 errors`).
- `npm test` (Vitest): **4 test files, 25 tests passed, 0 failed** (`ambientPalette.test.ts` 7, `i18n.parity.test.ts` 1, `stability.and.fixmatch.test.tsx` 7, `app.userflow.test.tsx` 10).
- `npm run build` (`vite build`): exit 0 (`dist/` built in `2.57s`).
- `cargo test --workspace -j 1`: **86 Rust tests passed, 0 failed** (`79` `coldshelf-core` unit tests including dedup priority, sequel/variant guard, canonical ID, fuzzy toggle, year-mismatch remake protection, and SQLite `dedup_exclusions` inside `tempfile::tempdir()`, + `5` `roundtrip` integration tests + `2` `ipc_contract` tests).
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (`0 errors, 0 warnings`).
- Non-test `.unwrap()` / `.expect()` audit across `crates/coldshelf-core/src` and `src-tauri/src`: **0 occurrences**.
- Host safety verified: zero writes outside workspace / `tempfile::tempdir()`.

### 4. Hotfix — Same-Store SKU/Promo Dedup & GOG `getFilteredProducts` Pagination (`2026-11-27`)
- **Root Cause Found on Live SQLite Inspection:**
  1. `coldshelf-core::dedup::are_entries_duplicate` returned `false` whenever `a.store == b.store`, leaving duplicate SKUs on GOG (e.g., identical titles under distinct product IDs, `... - Amazon Prime` redemption SKUs, `(Classic)` / `Remastered`, and `GOTY Edition Deluxe`) unmerged even when their normalized base titles matched identically.
  2. `accounts::gog::fetch_owned_games` queried `/user/data/games` (which returns extra non-game/promo product IDs without filtering) rather than paginated `account/getFilteredProducts?mediaType=1&page={n}`.
- **Fixes Applied:**
  - Enabled **Tier 1 & Tier 2** matching for same-store entries while keeping **Tier 3** fuzzy matching strictly cross-store, simplified Union-Find so multi-SKU + cross-store groups collapse cleanly with deduplicated per-store badges, expanded `GENERIC_EDITION_PHRASES` (`amazon prime`, `prime gaming`, `twitch prime`, `humble bundle`, `gog/steam/epic/windows/pc edition`, `extended edition`, `remaster`, `classic`, `original`, `deluxe`), and added `"upgrade"`, `"dlc"`, `"expansion"`, and `"season pass"` to the Variant Guard.
  - Added copy tab disambiguator (`#{storeAppId}`) inside `GameDetailModal.tsx` when a group has multiple copies from the same store.
  - Upgraded [crates/coldshelf-core/src/accounts/gog.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/gog.rs) to paginate `https://embed.gog.com/account/getFilteredProducts?mediaType=1&page={page}` (`isGame != false`) with live `coldshelf://account-sync-progress` emission and `/user/data/games` fallback.
  - Cleared ColdShelf's local app cache/state (`%APPDATA%\coldshelf` and `%LOCALAPPDATA%\dev.coldshelf.studio`) for a clean resync without touching game installations or removable drives.
- **Hotfix Verification (PASSED — 2026-11-27):** `cargo test --workspace -j 1` (**88 Rust tests passed**: `81` unit + `5` `roundtrip` + `2` `ipc_contract`), `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings), `npm run typecheck`, `npm test` (**4 files, 25 tests passed**), `npm run build`, and `0` non-test `.unwrap()`/`.expect()` calls.

### 5. Cross-Library Metadata & Transparent Logo Gap-Filling Upgrade (`2026-11-27`)
- **Problem Identified:** Store-native lookups (e.g., Microsoft Store DisplayCatalog or GOG `api.gog.com`) stopped before searching secondary libraries when `cover_path`, `hero_path`, `description`, and `developer` were populated—leaving transparent `logo_path`, `genres`, `publisher`, `release_year`, and `canonical_id` missing (rendering text `<h2>` fallback titles instead of transparent game logos unless the user manually ran Fix Match -> Steam).
- **Architectural Upgrades (Zero-Hardcoding Compliant):**
  - Bumped `CURRENT_METADATA_SCHEMA_VERSION` from `3` to `4` in [crates/coldshelf-core/src/model.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/model.rs) so older unlocked metadata caches automatically refresh cleanly once.
  - Implemented 8-pillar completeness tracking (`is_metadata_complete`, `metadata_missing_fields_count`) and gap-prioritizing candidate ranking (`rank_candidates_for_gaps`) plus shared `enrich_missing_fields_cross_library` across Steam Exact-ID, Xbox DisplayCatalog, Epic GraphQL, GOG Exact-ID, Amazon/EA/Ubisoft/PSN/Manual pipelines, and manual Fix Match overrides ([crates/coldshelf-core/src/metadata/mod.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/metadata/mod.rs)).
  - Prioritized locally **installed** games before cloud-only titles in [src-tauri/src/commands/library.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/commands/library.rs) `prepare_enrichment_targets` so visible PC titles receive transparent logos, heroes, portrait box art, and full specs first.
  - Added shared `mergeGroupMetadata` in [src/types/ipc.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/ipc.ts) consumed by both `LibraryView` Hero Stage and `GameDetailModal` so multi-store copies share complete artwork/logos seamlessly per field.
- **Verification Gates (PASSED — 2026-11-27):** `npm run typecheck`, `npm test` (**4 files, 25 tests passed**), `npm run build` (`2.65s`), `cargo test --workspace -j 1` (**90 Rust tests passed**: `83` unit + `5` `roundtrip` + `2` `ipc_contract`), `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings), and `0` non-test `.unwrap()`/`.expect()` calls.


---

## Phase 2.13 — Post-Beta Modular Refactoring, Strict `ts-rs` IPC Unification & `SPEC.md` Synchronization (`2026-11-27`)

### 1. Part A — Modular Decomposition of 7 Oversized "God Files" (Zero Regressions)
1. **Metadata Engine ([crates/coldshelf-core/src/metadata/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/metadata/mod.rs)):**
   - Replaced `mod.rs` (`87,583` B) + `providers.rs` (`38,602` B) + `providers_extended.rs` (`44,930` B) with focused submodules: `mod.rs` (`2,569` B), `types.rs` (`7,537` B), `artwork_io.rs` (`12,076` B), `steam_local.rs` (`20,487` B), `matcher.rs` (`12,373` B), `pipeline.rs` (`45,490` B), `tests.rs` (`18,946` B), plus `providers/{mod.rs (2,484 B), steam.rs (8,852 B), gog.rs (13,429 B), epic.rs (7,221 B), xbox.rs (9,678 B), open_sources.rs (23,800 B)}`. Preserved all public exports including `pub use providers as providers_extended;`.
2. **Vector PDF Renderer ([crates/coldshelf-core/src/print_studio/pdf/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/pdf/mod.rs)):**
   - Replaced `pdf_vector.rs` (`71,765` B) with `mod.rs` (`8,768` B), `fonts.rs` (`5,321` B), `primitives.rs` (`15,410` B), `panels.rs` (`31,380` B), `wrap_case.rs` (`2,029` B), `cd_jewel.rs` (`2,578` B), `game_card.rs` (`1,417` B), `papercraft.rs` (`3,874` B), and `sticker_sheet.rs` (`5,286` B). Kept `pub use pdf as pdf_vector;` backward compatibility in `print_studio/mod.rs`.
3. **SQLite Catalog ([crates/coldshelf-core/src/catalog/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/catalog/mod.rs)):**
   - Split `mod.rs` (`49,491` B) alongside `shelf_sync.rs` (`27,223` B) into `mod.rs` (`5,798` B), `games.rs` (`13,015` B), `metadata_repo.rs` (`11,634` B), `print_designs.rs` (`4,920` B), `dedup_repo.rs` (`2,857` B), and `tests.rs` (`11,638` B).
4. **Tauri Auth WebView Broker ([src-tauri/src/auth_webview/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/auth_webview/mod.rs)):**
   - Converted `auth_webview.rs` (`37,080` B) into `mod.rs` (`1,568` B), `window.rs` (`13,173` B), `steam.rs` (`4,917` B), and `oauth_stores.rs` (`19,374` B).
5. **Print Studio SVG Canvas ([src/components/print-studio/canvas/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/canvas/BoxArtSvgCanvas.tsx)):**
   - Split `BoxArtSvgCanvas.tsx` (`59,330` B -> `120` B re-export) into `canvas/{BoxArtSvgCanvas.tsx (21,786 B), SvgPanels.tsx (23,619 B), SvgPrintMarks.tsx (4,914 B), StickerSheetSvg.tsx (4,069 B), PapercraftSvg.tsx (3,341 B), types.ts (1,649 B), CdJewelSvg.tsx (1,538 B), WrapCaseSvg.tsx (1,425 B), GameCardSvg.tsx (1,304 B)}`.
6. **Print Studio Customization Inspector ([src/components/print-studio/inspector/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/inspector/CustomizationInspector.tsx)):**
   - Split `CustomizationInspector.tsx` (`44,799` B -> `161` B re-export) into `inspector/{CustomizationInspector.tsx (3,889 B), ArtworkFramingControls.tsx (19,275 B), TemplatePaletteControls.tsx (11,900 B), TextAndTelemetryControls.tsx (7,598 B), LayoutTogglesControls.tsx (1,577 B), types.ts (1,103 B)}`.
7. **Library View ([src/components/library/](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/library/LibraryView.tsx)):**
   - Split `LibraryView.tsx` (`40,975` B -> `110` B re-export) into `library/{LibraryView.tsx (13,952 B), GamePosterCard.tsx (13,963 B), LibraryHeroBanner.tsx (8,334 B), LibraryFilterBar.tsx (5,714 B), CloudConnectBanner.tsx (1,184 B), types.ts (1,297 B)}`.

### 2. Part B — Strict `ts-rs` IPC Unification & Event Constant Hygiene
- Derived `ts_rs::TS` on 5 previously unexported Rust IPC types (`ArtworkSlot`, `JobStartedDto`, `JobFinishedPayload<T>`, `JobErrorPayload`, `MediaRemovedPayload`) across `src-tauri/src/{watcher.rs, commands/mod.rs, commands/media.rs}`, exposed `pub mod watcher`, and registered all 5 + serde round-trip assertions in [src-tauri/tests/ipc_contract.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/tests/ipc_contract.rs).
- Regenerated [src/types/generated/ipc-types.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/generated/ipc-types.ts) (`17,390` B -> `17,695` B, `+305` B for the 5 newly generated IPC bindings).
- Extracted standalone browser-preview fixtures into [src/types/ipcMocks.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/ipcMocks.ts) (`19,242` B) and slimmed [src/types/ipc.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/ipc.ts) from **`33,190` B -> `20,754` B** (`-12,436` B / `-37.5%`), removing all redundant manual inline job/slot union types, eliminating duplicate type re-exports, and introducing centralized `IPC_EVENTS` constants consumed across `App.tsx`, `ArchiveWizard.tsx`, `RestoreWizard.tsx`, and `AccountsSettings.tsx`.

### 3. Part C — `SPEC.md` Synchronization (`14,791` B -> `19,488` B)
- Audited `manifest.rs`, `model.rs`, `archive/mod.rs`, `vault/mod.rs`, `parity/mod.rs`, `syncback/mod.rs`, `advisor/mod.rs`, `iso/mod.rs`, `restore/`, and `print_studio/` and updated [SPEC.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/SPEC.md) to Revision `1.3`:
  - Synced exact `StoreKind` (all 9 variants + Xbox UWP vs readable GDK rules), `StoreManifestFormat` (all 9 variants including `manual_none`), `Platform` (`windows`, `linux`), `MediaPreset::usable_payload_bytes`, and `camelCase` `[extensions].extras` (`ExtraFileEntry`).
  - Documented exact Multi-Game Vault `coldshelf-vault.toml` v1.2 (`rel_dir`, `games/<slug>/` append/remove rules), Reed-Solomon `GF(2^8)` `parity_meta.json` & `shard_p{idx:03}.rs` layout/math, Smart Media Advisor (`128 KiB` slices, `32 + 16` sampling capped at `16 MiB`, `+12%` margin when ratio `< 0.96`), Writable Sync-Back constraints (`read_only = false`, `.coldshelf/artwork` preservation), Restore Target Resolver + Store Registration, and all 6 Print Studio A4 exact-mm geometries.
- Updated [ARCHITECTURE.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/ARCHITECTURE.md) (`v1.6`) to reflect every new submodule tree.

### 4. Verification Gates (PASSED — 2026-11-27)
- `cargo test -p coldshelf-app --test ipc_contract` (without `UPDATE_TS_BINDINGS`): **2 passed, 0 failed**.
- `cargo test --workspace -j 1`: **99 Rust tests passed, 0 failed** (`92` `coldshelf-core` unit tests + `5` `roundtrip` integration tests + `2` `ipc_contract` tests), strictly inside `tempfile::tempdir()`.
- `cargo clippy --workspace --all-targets -- -D warnings`: **exit 0 (`0 warnings, 0 errors`)**.
- `npm run typecheck` (`tsc --noEmit`): **exit 0 (`0 errors`)**.
- `npm test` (Vitest): **8 test files, 40 tests passed, 0 failed**.
- `npm run build` (`vite build`): **exit 0 (`dist/` built in `3.85s`)**.
- `.github/workflows/` protection check (`git diff --name-only -- .github/workflows/`): **0 modified files**.

---

## Phase 2.14 — True-to-Life Closed 3D Cases, Tri-Fold Papercraft, Modular Media Trays, Fixed 3D Controls & 1:1 STL Export (`2026-11-27`)

### 1. Single Source of Truth & Closed 1:1 Millimeter 3D Case Geometry
- Added [crates/coldshelf-core/src/print_studio/physical_specs.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/physical_specs.rs) (`PhysicalCaseSpec`, `TriFoldEnvelopeSpec`, `MediaHolderSpec`, `PhysicalSpecsBundle`) and exported `PHYSICAL_SPECS` into [src/types/generated/ipc-types.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/generated/ipc-types.ts) via `ts-rs` and [src-tauri/tests/ipc_contract.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/tests/ipc_contract.rs) so 2D SVG, A4 Vector PDF, Three.js 3D models, and 1:1 binary STL share identical millimeter dimensions:
  - **Blu-ray Case:** `135.0 × 171.0 × 14.0 mm` (`wall >= 1.8 mm`, `back = 7.0`, `front = 7.0`, `wrap = 273.0 × 161.0 mm`).
  - **Standard DVD Case:** `135.0 × 190.0 × 14.0 mm` (`wall >= 1.8 mm`, `back = 7.0`, `front = 7.0`, `wrap = 273.0 × 183.0 mm`).
  - **CD Jewel Case:** `142.0 × 125.0 × 10.4 mm` (`wall >= 1.6 mm`, `back = 6.4`, `front = 4.0`, `booklet = 120 × 120 mm`, `inlay = 150 × 118 mm`).
- Rebuilt [src/components/print-studio/physicalModels3d.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/physicalModels3d.ts) so Blu-ray, DVD, and CD Jewel cases are completely enclosed 3D shells with top/bottom/right/spine perimeter walls, recessed clear protective wrap film (`polygonOffset` anti-z-fighting), interior retention clips, and a smooth **Open Angle (`0°–120°`)** slider & toggle in [src/components/print-studio/BoxArt3DViewer.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/BoxArt3DViewer.tsx).

### 2. True Tri-Fold Envelope Papercraft (`papercraft_insert`)
- Redesigned `papercraft_insert` across [crates/coldshelf-core/src/print_studio/pdf/papercraft.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/pdf/papercraft.rs), [src/components/print-studio/canvas/PapercraftSvg.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/canvas/PapercraftSvg.tsx), [src/components/print-studio/boxArtTextureRenderer.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/boxArtTextureRenderer.ts), and `physicalModels3d.ts`:
  - **Left Inner Tuck Panel (`76.0 mm`) < Center Base Media Pocket (`78.0 mm`) < Right Outer Cover Flap (`79.5 mm`)**, plus `16.0 mm` top/bottom tapered tuck/glue flaps (`6.0 mm` taper) and a `12.0 × 36.0 mm` interlocking tuck tab (`245.5 × 156.0 mm` A4 landscape trim).
  - Synchronized 4-phase sequential 3D fold animation (`0% -> 100%`) with proper Z-offset layering (`inner panel -> top/bottom flaps -> outer cover -> tuck tab`).

### 3. Modular Internal Media Holders & 1:1 Watertight Binary STL Export
- Extended `BoxArtDesign` in [crates/coldshelf-core/src/print_studio/model.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/model.rs) with `media_holder: MediaHolderKind` (`optical_disc`, `micro_sd`, `full_sd`, `modular_usb`), `usb_cradle: UsbCradleSpec` (`usb_a`/`usb_c`, `12..30 × 4..15 × 18..75 mm`), and `micro_sd_backup_slot`, persisted in SQLite `print_designs` and selectable live in [src/components/print-studio/inspector/TemplatePaletteControls.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/inspector/TemplatePaletteControls.tsx).
- Implemented pure-Rust Z-up, bed-aligned (`min_z == 0.0 mm`) watertight 2-manifold binary STL exporter in [crates/coldshelf-core/src/print_studio/stl.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/stl.rs) (`HeightGridSolid` & `PolarTraySolid` with discrete Z-slice wall subdivision) supporting **Mode A (`snap_in_adapter`)** and **Mode B (`full_printable_case`)**, wired via `export_case_stl_cmd` ([src-tauri/src/commands/media.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/commands/media.rs)) into `Documents/ColdShelf/PrintStudio/Models3D/`.

### 4. Fixed 3D Viewer PNG Snapshot & Lighting Presets
- **Lighting Presets Root Cause & Fix:** Previous `lightingMood` effect only tinted `keyLight` and `rimLight`, leaving ambient light, hemisphere bounce, fill light, `RoomEnvironment` IBL intensity, and ACES tone-mapping exposure unchanged. Extracted [src/components/print-studio/lightingPresets.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/lightingPresets.ts) (`studio` 6500K, `warm_shelf` 3000K tungsten + warm bounce, `cold_vault` 8500K steel-blue + cyan/amber rims) driving all 6 scene lights, environment intensity, exposure, pedestal material, and stage CSS backdrop, with direct selectable preset buttons.
- **PNG Snapshot Root Cause & Fix:** `<a download>` fails silently in Tauri WebView2 and alpha-transparent WebGL frames lack backdrop context. `handleSaveSnapshot` now renders a synchronous opaque 2x frame with the active preset background immediately before `toDataURL("image/png")`, persists it via `save_studio_snapshot_png_cmd` to `Documents/ColdShelf/PrintStudio/Snapshots/`, and surfaces **Open Image** & **Show in Folder** actions.

### 5. Verification Gates (PASSED — 2026-11-27, Uncommitted Working Tree)
- `cargo test -p coldshelf-app --test ipc_contract` (without `UPDATE_TS_BINDINGS`): **2 passed, 0 failed**.
- `cargo test --workspace -j 1`: **103 Rust tests passed, 0 failed** (`96` `coldshelf-core` unit tests including binary STL `84 + 50*N` & 2-manifold watertightness + exact millimeter bounding boxes across Blu-ray/DVD/CD Jewel & all 4 media holders + tri-fold clearance math + SQLite `print_designs` ModularUSB persistence, `5` `roundtrip` integration tests, `2` `ipc_contract` tests), strictly inside `tempfile::tempdir()`.
- `cargo clippy --workspace --all-targets -- -D warnings`: **exit 0 (`0 warnings, 0 errors`)**.
- `npm run typecheck` (`tsc --noEmit`): **exit 0 (`0 errors`)**.
- `npm test` (Vitest): **9 test files, 45 tests passed, 0 failed** (including `i18n.parity.test.ts`, `templateLayout.test.ts`, and `printStudio3d.test.tsx`).
- `npm run build` (`vite build`): **exit 0 (`dist/` built in `3.66s`)**.

---

## Phase 2.15 — Store Account WebView Auth & Owned-Library Count Accuracy Fixes (`2026-11-27`)

### Root Causes & Fixes
1. **WebView2 Fingerprint Consistency ([src-tauri/src/auth_webview/window.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/auth_webview/window.rs)):**
   - Removed the hardcoded `MODERN_DESKTOP_UA` (`Chrome/131.0.0.0`) override from both the main login WebView and SSO popups so Edge WebView2 sends its authentic Chromium User-Agent matching its `Sec-CH-UA` and TLS handshake.
2. **Epic Games Over-Counting & Unresolved Sandbox Titles ([crates/coldshelf-core/src/accounts/epic.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/epic.rs)):**
   - Excluded all Fab / Unreal Marketplace records (`namespace == "ue" | "fab"`, `sandboxName == "fab-*"`), plus `DEMO | TRIAL | MOD | ENGINE | PLUGIN | ASSET | SUBSCRIPTION`.
   - Added batched parallel Epic Catalog API bulk lookups (`catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace/{ns}/bulk/items`) to filter out DLCs (`mainGameItem`), add-ons/soundtracks/editors/devkits via catalog `categories`, replace generic `"Live"` / `"* Production"` sandbox labels with real localized game titles, and deduplicate redundant editions within the same `(namespace, normalized_title)` while keeping playable Windows `appName` IDs.
3. **Amazon Games OAuth Capture ([crates/coldshelf-core/src/accounts/amazon.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/amazon.rs), [src-tauri/src/auth_webview/oauth_stores.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/auth_webview/oauth_stores.rs)):**
   - Added the missing `openid.ns.oa2` (`http://www.amazon.com/ap/ext/oauth/2`) and `openid.ns.pape` parameters and switched `openid.return_to` to `https://www.amazon.com/ap/maplanding`, paired with `amazon_init_script()` backup extraction and Animus SHA-256 `hardwareHash` + `com.amazon.agslauncher.win` headers.
4. **EA App OAuth & Juno Pagination ([crates/coldshelf-core/src/accounts/ea.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/ea.rs), [src-tauri/src/auth_webview/oauth_stores.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/auth_webview/oauth_stores.rs)):**
   - Switched primary login to `client_id=EADOTCOM-WEB-SERVER&redirect_uri=https://www.ea.com/login_check`, followed by a guarded single silent token exchange (`client_id=ORIGIN_JS_SDK&redirect_uri=nucleus:rest&prompt=none`), paginated `service-aggregation-layer.juno.ea.com/graphql` (`limit: 200`), and surfaced API fallback errors instead of silently discarding them.
5. **Ubisoft Connect Updated App IDs & Session Capture ([crates/coldshelf-core/src/accounts/ubisoft.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/ubisoft.rs), [src-tauri/src/auth_webview/oauth_stores.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/auth_webview/oauth_stores.rs)):**
   - Updated `UBI_APP_ID` / `UBI_GENOME_ID` to current official Ubisoft Connect IDs (`f35adcb5-1911-440c-b1c9-48fdc1701c68` / `5b36b900-65d8-47f3-93c8-86bdaa48ab50`), intercepted `/profiles/sessions` across `fetch`/`XHR`/`localStorage`/`sessionStorage`, and added `Ubi-AppId` + `/ownedgames` fallbacks.
6. **Xbox Cloud Owned Library + PC Game Pass Catalog ([crates/coldshelf-core/src/accounts/xbox.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/xbox.rs), [src/components/settings/AccountsSettings.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/settings/AccountsSettings.tsx)):**
   - Resolved numeric XUID via Profile API when XSTS omits `xid`, hardened `titlehub.xboxlive.com` fallbacks, fixed `collections.mp.microsoft.com` XSTS RelyingParty (`http://mp.microsoft.com/`) + DisplayCatalog v7 title resolution, detected active Game Pass subscriptions, and added `catalog.gamepass.com/sigls/v2` PC Game Pass catalog sync plus a localized `includeXboxGamePass` toggle (`en.json` / `tr.json`).
7. **Steam & GOG Deduplication Audit ([crates/coldshelf-core/src/accounts/steam.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/steam.rs)):**
   - Replaced sort-then-`dedup_by` in Steam/EA/Ubisoft/Xbox/Epic parsers with `BTreeMap` keying by `store_app_id` before alphabetical sorting so non-adjacent duplicate IDs can never survive.
8. **Print Studio 3D Stability, Texture Swap Optimization & Non-Destructive Fit/Fill Framing ([BoxArt3DViewer.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/BoxArt3DViewer.tsx), [physicalModels3d.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/physicalModels3d.ts), [BoxArtSvgCanvas.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/canvas/BoxArtSvgCanvas.tsx)):**
   - Memoized `screenshotUrls`, separated structural `geometryKey` from texture updates with in-place `updateTextures(...)`, preserved initial hinge/fold state across rebuilds, switched the WebGL loop to dirty-flag + settled-damping rendering, added image decode caching (`IMAGE_CACHE`) + 45 ms texture debounce, and fixed Blu-ray top lip / outer sleeve z-fighting (`depthWrite: false`).
   - Replaced SVG internal `preserveAspectRatio="slice"` truncation and `isLandscapeCover` override with shared uncropped `computeSlotImageRect(...)` geometry (`preserveAspectRatio="none"` masked only by the panel `clipPath`), expanded `offsetX`/`offsetY` range to `±100 mm`, and replaced ambiguous toggle buttons with explicit `Fill (Cover)` / `Fit (Contain)` segmented controls.


---

## Phase 2.15 — Single-Source Unified Render Engine, 1:1 Shared 3D Specs, Zero Mock Leakage, Capabilities Audit, CLI/README Parity & Brand Ownership (`2026-11-27`)

### 1. Single-Source Vector Scene IR Engine ([crates/coldshelf-core/src/print_studio/scene.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/scene.rs))
- Eliminated the 3x layout duplication across 2D SVG preview, 3D WebGL canvas drawing, and Vector PDF rendering by introducing `BoxArtScene`, `ScenePrimitive`, `ScenePanelRegion`, `SceneInteractiveSlot`, `SceneBuildOptions`, and `build_box_art_scene(&design, &options)` in Rust (exported to TypeScript via `ts-rs`).
- **Thin PDF Painter:** Deleted `pdf/panels.rs`, `pdf/wrap_case.rs`, `pdf/cd_jewel.rs`, `pdf/game_card.rs`, `pdf/papercraft.rs`, and `pdf/sticker_sheet.rs`; `pdf/` (`mod.rs`, `fonts.rs`, `primitives.rs`) now iterates `scene.primitives` directly into `krilla` draw calls.
- **Thin 2D SVG Painter:** Deleted `SvgPanels.tsx`, `WrapCaseSvg.tsx`, `CdJewelSvg.tsx`, `GameCardSvg.tsx`, `PapercraftSvg.tsx`, `StickerSheetSvg.tsx`, and `SvgPrintMarks.tsx`; added `build_box_art_scene_cmd` and `<SceneSvgRenderer />` ([src/components/print-studio/canvas/SceneSvgRenderer.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/canvas/SceneSvgRenderer.tsx)) with 60 FPS `requestAnimationFrame` local drag-to-pan preview in `BoxArtSvgCanvas.tsx`.
- **Unified 3D SVG-to-Canvas Rasterizer:** Replaced ~30.5 KB of hand-coded Canvas 2D drawing in [src/components/print-studio/boxArtTextureRenderer.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/print-studio/boxArtTextureRenderer.ts) (`12,679` bytes) with `serializeSceneToSvgString` + `rasterizeScenePanelToCanvas` (data-URI safe to prevent canvas tainting), consumed by `BoxArt3DViewer.tsx` with `includePrintMarks = false` (plus `targetDiscOnly = true` for disc labels).

### 2. Sole-Authority `physical_specs.rs` & Zero-Drift Contract
- Expanded [crates/coldshelf-core/src/print_studio/physical_specs.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/print_studio/physical_specs.rs) into `PhysicalSpecsCatalog` covering all cases, `CdJewelLayoutSpec`, `GameCardSpec`, `StickerSheetSpec`, `CalibrationRulerSpec`, `TriFoldEnvelopeSpec`, `MediaHolderSpec`, and `TemplateGeometryCatalog`.
- Exposed `get_physical_specs_cmd` and generated deterministic [src/types/generated/physical-specs.json](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/generated/physical-specs.json) verified by `physical_specs_json_matches_rust_authority` in `ipc_contract.rs` (`< 0.01 mm` tolerance).
- Refactored `templates.ts`, `physicalModels3d.ts`, `layoutMetrics.ts`, and `crates/coldshelf-core/src/print_studio/templates.rs` to read exclusively from `PhysicalSpecsCatalog` / `PHYSICAL_SPECS` with zero duplicated millimeter constants.

### 3. Zero Mock Leakage & Tauri v2 Capabilities Audit
- Moved preview mocks from `src/types/ipcMocks.ts` to [src/test/ipcMocks.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/test/ipcMocks.ts) and gated dynamic `await import(...)` strictly behind `import.meta.env.DEV || import.meta.env.MODE === "test"` in [src/types/ipc.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/types/ipc.ts).
- Added `IpcBridgeUnavailableError` and surfaced localized connection error + Retry UI in [src/App.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/App.tsx) instead of silently falling back to fake games in production.
- Audited [src-tauri/capabilities/default.json](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/capabilities/default.json) (`"windows": ["main"]` strictly isolating `coldshelf-auth-*` windows with zero internal IPC permissions) and [src-tauri/tauri.conf.json](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/tauri.conf.json) (`assetProtocol.scope` including `$DOCUMENT/ColdShelf/PrintStudio/**` and `$CONFIG/coldshelf/cache/**`).

### 4. `coldshelf export-stl` CLI Parity, `README.md` Overhaul & Official Ownership (`meganss`)
- Implemented `coldshelf export-stl` in [crates/coldshelf-cli/src/commands/media.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-cli/src/commands/media.rs) with `--template`, `--holder`, `--mode`, `--usb-connector`, `--usb-dims`, `--output` (defaulting to `Documents/ColdShelf/PrintStudio/Models3D/`), and `--json`, verified by [crates/coldshelf-cli/tests/export_stl_cli.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-cli/tests/export_stl_cli.rs).
- Overhauled [README.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/README.md) with the 8-store matrix, all beta features, and updated CLI quickstart (`export-stl`, `plan-vault`, `pack --parity`, `health --repair`), and synced [SPEC.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/SPEC.md), [ARCHITECTURE.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/ARCHITECTURE.md), and [ROADMAP.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/ROADMAP.md).
- Established official ownership & attribution under **meganss** (`https://meganss.com.tr`) across [LICENSE](file:///C:/Users/Melih/Desktop/Dijital%20Miras/LICENSE), [Cargo.toml](file:///C:/Users/Melih/Desktop/Dijital%20Miras/Cargo.toml), member crates, [package.json](file:///C:/Users/Melih/Desktop/Dijital%20Miras/package.json), [src-tauri/tauri.conf.json](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/tauri.conf.json), [CONTRIBUTING.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/CONTRIBUTING.md), `GeneralSettings.tsx`, `ConsoleHudFooter.tsx` (via `open_external_url_cmd`), and the outer A4 margin credit (`ColdShelf • meganss.com.tr` in `scene.rs`), with 100% EN/TR i18n parity.

### 5. Verification Gates & Production Build Artifacts (PASSED — 2026-11-27, Uncommitted Working Tree)
- `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract` followed by `cargo test -p coldshelf-app --test ipc_contract` (without env var): **4 passed, 0 failed** (`ts_rs_bindings_match_checked_in_file`, `physical_specs_json_matches_rust_authority`, `capabilities_and_tauri_conf_security_and_brand_audit`, `serde_json_contract_round_trip_matches_camel_case_and_manifest_schemas`).
- `cargo test --workspace -j 1`: **110 Rust tests passed, 0 failed** (`100` `coldshelf-core` unit tests + `5` `roundtrip` integration tests + `1` `export_stl_cli` test + `4` `ipc_contract` tests), strictly inside `tempfile::tempdir()`.
- `cargo clippy --workspace --all-targets -- -D warnings`: **exit 0 (`0 warnings, 0 errors`)**.
- `npm run typecheck`: **exit 0 (`0 errors`)**.
- `npm test` (Vitest): **9 test files, 49 tests passed, 0 failed**.
- `npm run build` (`vite build`): **exit 0** (`dist/assets/index-CSHkRoCY.js` `1,292.80 kB`, `dist/assets/index-Bjfsdc5N.css` `57.71 kB`).
- **Zero-Mock Production Bundle Audit (`Select-String` on `dist/assets/*.js`):** `MOCK_LEAK_HITS=0` (0 matches for `Sample Title A`, `Sample Title B`, `Removable USB (Preview)`, `f47ac10b-58cc-4372-a567-0e02b2c3d479`, `ipcMocks`).
- `npm run tauri build` (Windows x64 Release): **exit 0**
  - `target/release/coldshelf-app.exe`: **28,527,104 bytes** (`27.21 MiB`)
  - `target/release/bundle/msi/ColdShelf_0.1.0_x64_en-US.msi`: **10,805,248 bytes** (`10.30 MiB`)
  - `target/release/bundle/nsis/ColdShelf_0.1.0_x64-setup.exe`: **7,621,032 bytes** (`7.27 MiB`)

---

## Phase 2.16 — Cross-Platform Store Handoff Audit, Low-Hardware Performance Optimization, Store-Themed Actions & Documentation Sync (`2026-12-02`)

### 1. Zero-Hardcoding Store Discovery & Worker Caps (`crates/coldshelf-core`)
- Updated [gog.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/stores/gog.rs) to enumerate `mounted_fixed_drive_roots()` (`<drive>:\GOG Games`) rather than only `SystemDrive` + Registry/ProgramFiles.
- Updated [steam.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/stores/steam.rs) to include `dirs::data_dir()/Steam` (`XDG_DATA_HOME`) and Linux Snap (`~/snap/steam/common/.local/share/Steam`).
- Clamped parallel metadata catalog resolution workers in [epic.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/epic.rs) and [xbox.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/xbox.rs) via `available_parallelism().clamp(1, 4)` to protect low-core hardware.

### 2. Cross-Platform Store & Local Executable Handoff (`launcher.rs`, `media.rs`)
- Eliminated `cmd /C start` shell invocation in [media.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src-tauri/src/commands/media.rs) (`open_path_in_os_cmd`, `open_external_url_cmd`), delegating all OS launches to `open_target_safely` (`ShellExecuteExW` on Windows, `open` on macOS, `xdg-open` on Linux).
- Extended `StoreHandoff` (now generated via `ts-rs` in `ipc_contract.rs`) with `ManualLaunch` and `StoreWebFallback`, added Windows + Linux handling across all 9 stores (direct GOG/Manual contained executable launches, Linux Steam URI detection, and graceful HTTPS browser web fallback when a native client is absent), and tuned Amazon readiness polling to `500 ms` steps / `25 s` cap (`ui >= 1`).

### 3. Low-Hardware Startup Throttling & Adaptive Polling (`watcher.rs`, `state.rs`, `library.rs`, `accounts.rs`, `src/`)
- Added `WatcherControl` (`Condvar` wakeups on focus/visibility restore), active polling backoff (`5 s -> 10 s -> 15 s`), `30 s` hidden polling interval, and topology-gated SQLite reconciliation so idle watcher ticks avoid database opens.
- Added instant SQLite-cache-first catalog rendering (`get_cached_grouped_library_cmd`), 15s `installed_scan_cache`, single post-bulk-sync staggered metadata enrichment (`<= 2` workers, `1200 ms` delay, `200 ms` pacing), diff-based React updates ([libraryDiff.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/utils/libraryDiff.ts)), bounded LRU artwork loading ([artworkCache.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/utils/artworkCache.ts)), visibility-aware timer/RAF pausing ([LibraryView.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/library/LibraryView.tsx), [useGamepad.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/hooks/useGamepad.ts), [useInputMode.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/hooks/useInputMode.ts)), `React.memo`, CSS `content-visibility: auto`, and progressive `60 + 48` grid windowing.

### 4. Store-Themed Modal Design, PlayStation (Beta) Parity & Documentation Sync
- Created [storeTheme.ts](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/utils/storeTheme.ts) (`STORE_THEME`, `getStoreButtonTheme`) with WCAG AA (`>= 4.5:1`) button contrast, store-specific modal shell borders, hero radial glows, background store glyph watermarks, telemetry stripe accents, and active copy tab tints inside [GameDetailModal.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/GameDetailModal.tsx) and [StoreIcon.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/StoreIcon.tsx).
- Upgraded [playstation.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/playstation.rs) and [accounts/mod.rs](file:///C:/Users/Melih/Desktop/Dijital%20Miras/crates/coldshelf-core/src/accounts/mod.rs) with paginated `gamelist/v2` played games (media-app filtered) + `trophy/v1` trophy titles, normalized-title deduplication (`merge_playstation_titles`), best-effort `onlineId` profile lookup, and manual NPSSO / `ssocookie` JSON linking (`link_playstation_npsso_cmd`), marking PlayStation explicitly with **BETA** badges and notices in [AccountsSettings.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/settings/AccountsSettings.tsx) and [GameDetailModal.tsx](file:///C:/Users/Melih/Desktop/Dijital%20Miras/src/components/GameDetailModal.tsx) (console catalog-only, untested live account).
- Removed the hardcoded game title from `gameDetail.ubisoftLaunchNotice` and synchronized [README.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/README.md), [ARCHITECTURE.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/ARCHITECTURE.md), [SPEC.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/SPEC.md) (`RealJewel 0°–180°` STL & holder geometry + `0.2.1` schema producer refs), [ROADMAP.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/ROADMAP.md), and [CONTRIBUTING.md](file:///C:/Users/Melih/Desktop/Dijital%20Miras/CONTRIBUTING.md).

## 2026-12-05 — Local Archive Folders

- Added persistent archive-folder registration and one-off folder selection for single-game and Vault jobs, with local-volume capacity checks and fixed-drive root protection.
- Added registered-folder discovery and catalog protection for temporarily missing folder archives; the shelf inspector reports an unavailable manifest. Archive output cannot overlap its source or overwrite a nonempty new destination.
- Nextcloud and similar clients provide synchronization and on-demand hydration; direct NAS connections and confirmation of remote upload are outside ColdShelf's scope.
- Validation: `cargo test -p coldshelf-core --lib --test roundtrip` passed (230 unit tests, 3 ignored; 9 round-trip tests); `cargo test -p coldshelf-app --test ipc_contract` and `npm run typecheck` passed. Focused archive/settings/shelf and localization Vitest tests passed. A live Nextcloud sync was not tested.

## 2026-12-08 — Save Discovery and Recoverability: Initial Work

- Added unverified candidates for common save-named directories immediately inside a game installation, in addition to Steam userdata candidates. Selection and confirmation remain explicit; candidate discovery does not establish save completeness.
- Added an individual-archive recoverability overview with session-only game-payload verification, structured save-set counts and explicit launch, license and offline limitations. Save extras are not covered by game-payload verification. A late verification result is discarded after another inspection.
- Validation: `cargo test -p coldshelf-core save_discovery --lib` passed (2 tests on Windows); `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (24 tests); `npm run build` passed. The Unix-only linked-directory test was not run on this host.
- `cargo clippy -p coldshelf-core --lib -- -D warnings` failed on an existing `unnecessary_sort_by` warning in `catalog/personal.rs`; the same check passed with `-A clippy::unnecessary_sort_by`. Phases 2.17–2.23 remain incomplete, including real-account and physical-media validation.

## 2026-12-08 — Scheduled Backup Space Visibility

- Scheduled backup settings show measurable available space, report unavailable measurements separately, and warn below 1 GiB. Stale refresh results do not replace newer status or a changed folder's status; the warning does not estimate backup size.
- Validation: `npx vitest run src\__tests__\scheduledBackup.test.tsx src\__tests__\i18n.parity.test.ts` passed (7 tests); `cargo test -p coldshelf-app scheduled_backup --lib` passed (3 tests); `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npm run build` passed with a Vite chunk-size warning. Retention and the other outstanding Phase 2.17–2.23 work remain pending.

## 2026-12-08 — Save Restore Cloud Risk Confirmation

- Save restore previews explicitly state that cloud sync and cloud saves are not checked, and require the user to acknowledge the overwrite risk before each restore. Reopening the preview requires a fresh acknowledgement; actual cloud conflict detection remains pending.
- Validation: `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (22 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

## 2026-12-08 — Partial Store Refresh Timestamps

- Amazon, EA, Ubisoft and Xbox refreshes retain the previous sync timestamp when they report a fallback warning rather than presenting a partial refresh as a new complete sync. Missing EA and Xbox sessions now produce a warning instead of silently appearing current. Existing timestamps may reflect older behavior.
- Validation: `cargo test -p coldshelf-core accounts::tests --lib` passed (4 tests; 1 credential-manager test ignored). Live account and platform verification remain pending.

## 2026-12-08 — Archive Restore Guidance

- The recoverability overview now shows source-specific Steam and Epic restore guidance and the PlayStation catalog-only limitation; other stores retain general guidance. Activation and offline readiness are still explicitly unverified.
- Validation: `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (22 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

## 2026-12-08 — Historical Archive Verification

- Successful desktop game-payload verifications are recorded in the catalog by archive ID and canonical location and displayed as historical evidence, not current health. Failed verification does not update the recorded success; save extras are not covered. Catalog backup validation accepts the new table.
- Validation: `cargo test -p coldshelf-core verification_history_is_persistent_and_scoped_to_archive_and_location --lib` passed; `cargo test -p coldshelf-app verification_history_records_success_but_not_corrupted_attempts --lib` passed, including separate copies and corruption; `cargo test -p coldshelf-app application_backup --lib` passed (3 tests); `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (23 tests); `npm run build` passed with a Vite chunk-size warning. Periodic verification, unavailable-media status and a complete health dashboard remain pending.

## 2026-12-08 — Visible Save Selection State

- The archive wizard's collapsed save selector now shows when no locations are selected, or selected locations remain unconfirmed; confirming selection does not establish save completeness.
- Validation: `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (22 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

## 2026-12-08 — Game Restore Risk Confirmation

- The desktop restore wizard warns that existing files may be replaced and an interruption may leave a partial game without automatic rollback. It requires acknowledgement and resets it when the source or destination changes. This does not implement interruption recovery and does not change the CLI.
- Validation: `npx vitest run src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (18 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

### Broader Regression Checks
- `cargo test -p coldshelf-core --lib` passed (286 passed, 4 ignored); `cargo test -p coldshelf-app --lib` passed (81 passed, 2 ignored); the five focused frontend suites passed (32 tests).
- Desktop Clippy with `-D warnings -A clippy::unnecessary_sort_by` failed on existing `suspicious_open_options`, `needless_borrows_for_generic_args` and `needless_return` warnings outside these changes. It passed with those three warning classes also allowed. These checks do not replace the pending real-account, removable-media and Linux verification.

## 2026-12-08 — Inspect Last Scheduled Backup

- Scheduled backup settings can inspect the last successful backup and display its size, file count and unavailable configured paths without starting a restore; inspection failures remain visible.
- Validation: `npx vitest run src\__tests__\scheduledBackup.test.tsx src\__tests__\i18n.parity.test.ts` passed (8 tests); `npm run build` passed with a Vite chunk-size warning.
- Follow-up race check: the same Vitest command passed (9 tests), including a folder change during inspection; `npm run build` passed.

## 2026-12-08 — Registered Archive Location Discovery

- Archive inspection can search registered folders for matching directory archives and Vault entries, open a found location and show its historical verification. Results are deduplicated by canonical path; folder errors remain visible. This does not verify physical separation, remote copies or current integrity, and does not search ISO images or unregistered folders.
- Validation: `cargo test -p coldshelf-app --lib verification_history_records_success_but_not_corrupted_attempts` passed, including distinct locations, a Vault, an unavailable folder and a Vault path escaping its root; `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts` passed (9 tests); `npm run build` passed with a Vite chunk-size warning. Network, removable-media and Linux workflows remain unverified; Phase 2.23 remains open.

## 2026-12-08 — Additional Store Restore Guidance

- The recoverability overview now gives GOG, Amazon, EA, Ubisoft, Xbox and manually added games separate guidance. Client recognition, platform requirements, activation and offline use remain unverified.
- Validation: `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (30 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Live store and platform verification remains pending.

## 2026-12-08 — Game Restore Conflict Preview

- The desktop restore wizard can inspect existing target paths listed in volume one's checksum file before a game restore. It reports errors, limits the displayed names to 500, and discards results when source or destination changes. This read-only point-in-time preview does not verify the game payload, guarantee a complete conflict list, or provide rollback.
- Validation: `cargo test -p coldshelf-app --lib game_restore_preview_is_read_only_and_lists_existing_paths` passed with a real archive, missing and blocked targets and preservation checks; `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\recoverability.test.tsx` passed (30 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Durable recovery and interruption testing remain pending.

## 2026-12-08 — Account Sync Status Corrections

- An EA refresh that succeeds without a display name retains the prior label rather than incorrectly reporting a missing session; failed fetches retain cached entries and show a warning. A Steam WebView link known to be incomplete no longer receives a successful-sync timestamp.
- Validation: `cargo test -p coldshelf-core --lib accounts::tests` passed (6 tests; 1 Credential Manager test ignored). Live account and Linux verification remain pending.

## 2026-12-08 — Sibling Volume Availability

- Archive inspection can check the first volume and conventional sibling names, identify volumes not found there, and report mismatched or unreadable candidates. Other media may be supplied during restore; matching manifests do not verify payloads or current health.
- Validation: `cargo test -p coldshelf-app --lib game_restore_preview_is_read_only_and_lists_existing_paths` passed, including a three-volume manifest fixture with a mismatched sibling; `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (31 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Real removable media, disconnected network storage and Linux remain unverified.

## 2026-12-08 — Game-Named Save Candidates

- Save discovery additionally suggests exact install-folder-name matches in Documents/My Games and local data's Saved/SaveGames, without following child links. These remain unverified candidates, not a guarantee of game identity or save completeness.
- Validation: `cargo test -p coldshelf-core --lib save_discovery` passed (3 tests); `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\i18n.parity.test.ts` passed (6 tests). The Unix-only linked-path test and real-game/platform checks were not run on this host.

## 2026-12-08 — Shelf Archive Selection

- When a game has multiple cataloged archives, the shelf inspector lets users select which archive to inspect, restore or remove. The selection is locked while a removal is being confirmed; this exposes existing archives, not independent save-only versioning.
- Validation: `npx vitest run src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\recoverability.test.tsx` passed (32 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

## 2026-12-08 — Steam Save Destination Hint

- Save restore previews flag destinations matching the archived Steam game's userdata remote path layout. This is a path-pattern hint, not proof of a Steam installation, active cloud sync or a remote conflict; other cloud locations remain undetected.
- Validation: `cargo test -p coldshelf-core --lib identifies_only_matching_steam_userdata_remote_layout` and `cargo test -p coldshelf-core --lib save_restore_requires_unchanged_preview_and_preserves_existing_data` passed; `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\i18n.parity.test.ts` passed (6 tests); `npm run build` passed with a Vite chunk-size warning. Real Steam Cloud state was not checked.
- Combined regression: `cargo test -p coldshelf-core --lib` passed (290 tests; 4 ignored), and `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\scheduledBackup.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\recoverability.test.tsx` passed (43 tests; jsdom reported unimplemented canvas and scroll methods).

## 2026-12-08 — Incomplete Account Session Imports

- Incomplete Steam refreshes no longer advance the last complete-sync time. Amazon fallback and incomplete EA, Ubisoft, Xbox and PlayStation link paths no longer claim a complete sync. Partial EA and Xbox session imports retain cached games; Xbox also retains known package identities unless an incoming mapping conflicts.
- Validation: `cargo test -p coldshelf-core --lib accounts::tests` passed (9 tests; 1 Credential Manager test ignored); `cargo clippy -p coldshelf-core --lib -- -D warnings -A clippy::unnecessary_sort_by` passed. Live account, provider and Linux verification remain pending.

## 2026-12-08 — Desktop Restore Operation Notices

- Game and save restores persist a local source and destination notice before starting. Successful operations clear their notice; failed or process-interrupted operations remain visible until explicitly reviewed and dismissed. File locks prevent dismissing a running operation across app processes. Notices may also remain after a failure before any target change; they do not resume or roll back work. CLI restores and sudden power-loss durability remain outside this implementation.
- Validation: `cargo test -p coldshelf-app --lib restore_journal::tests` passed (4 tests, including a separate process exiting without cleanup); `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\restoreOperations.test.tsx src\__tests__\restorePermissions.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (24 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning.

## 2026-12-08 — Shelf Health Overview

- The shelf can check cataloged locations and conventional sibling manifests sequentially, display historical payload verification and run an on-demand parity scan of an individual directory volume. ISO parity scans are disabled; unavailable locations, mismatched manifests and changes during the scan are reported. This does not verify saves, all volumes, remote copies or current health based on historical results.
- Validation: `npx vitest run src\__tests__\archiveHealthDashboard.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (24 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Real removable media, Linux and periodic checks remain unverified.

## 2026-12-08 — User-Reported Offline Play

- Archive inspection can record or remove an explicitly confirmed user report of a successful offline test, keyed by archive ID and canonical location. The catalog snapshot preserves reports. These are dated user statements, not automatically verified launch, license or current offline-play guarantees.
- Validation: `cargo test -p coldshelf-core --lib offline_play_reports_are_scoped_to_archive_and_location_and_survive_snapshot`, `cargo test -p coldshelf-app --lib game_restore_preview_is_read_only_and_lists_existing_paths`, and `cargo test -p coldshelf-app --test ipc_contract` passed (1, 1 and 4 tests); `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (34 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. No live offline-play test was performed.

## 2026-12-08 — Remembered Archive Locations

- Archive inspection can remember inspected or discovered locations and explicitly check matching, unavailable or changed manifests, alongside separate verification history. Forgetting removes only the catalog record; catalog snapshots include the records. Matching manifests do not prove current payload integrity, separate devices or remote synchronization.
- Validation: `cargo test -p coldshelf-core --lib remembered_locations_are_scoped_and_can_be_forgotten_without_deleting_files` and `cargo test -p coldshelf-app --lib game_restore_preview_is_read_only_and_lists_existing_paths` passed (1 test each); `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\rememberedLocations.test.tsx src\__tests__\recoverability.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx` passed (36 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Physical media, network storage and Linux remain unverified.
- Combined regression: `cargo test -p coldshelf-core --lib` passed (295 tests; 4 ignored), `cargo test -p coldshelf-app --lib` passed (86 tests; 2 ignored), and `npm test` passed (11 tooling and 269 UI tests; jsdom reported unimplemented canvas and scroll methods). Strict desktop Clippy reports existing warnings; `cargo clippy -p coldshelf-app --lib -- -D warnings -A clippy::unnecessary_sort_by -A clippy::suspicious_open_options -A clippy::needless_borrows_for_generic_args -A clippy::needless_return` passed with those warning categories allowed.

## 2026-12-08 — Recoverability Archive Identity Check

- The recoverability overview reloads save-set information when the archive ID changes at the same location and checks that ID against the manifest used to list saves. A mismatch is reported; an old request cannot replace the new archive's result. The separate save-restore workflow retains its existing call contract.
- Validation: `cargo test -p coldshelf-core --lib save_restore_requires_unchanged_preview_and_preserves_existing_data` passed (1 test); `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests); `npx vitest run src\__tests__\recoverability.test.tsx src\__tests__\saveProtection.test.tsx src\__tests__\studio.and.restore.test.tsx src\__tests__\i18n.parity.test.ts` passed (40 tests; jsdom reported unimplemented canvas and scroll methods); `npm run build` passed with a Vite chunk-size warning. Phase 2.17–2.23 work and its real-environment gates remain incomplete.
- A read-only Windows directory check reached the supplied removable volume and local Nextcloud folder; it did not verify archives, a remote upload or another device. The installed desktop application reported version 0.51.8, so it was not used as evidence for the current 0.55.3 code.

## 2026-12-08 — Phase 2.17–2.23 Verification Pass

- Added [MANUAL_TESTING.md](./MANUAL_TESTING.md) with safe, phase-by-phase Windows/Linux/account/media/network checks and explicit limitations. Linked it from [ROADMAP.md](./ROADMAP.md) and [CONTRIBUTING.md](./CONTRIBUTING.md).
- Fixed strict Clippy findings in revision ordering, a test slice, lock-file open options, test settings initialization, autostart return expressions, and Linux process-stat parsing.
- Validation passed: `npm run ci:local` completed all 7 steps, including `npm run typecheck`, `npm test` (11 tooling checks and 271 Vitest tests across 46 files), `npm run build` (existing large-chunk warning), Windows `cargo test --workspace -j 1` / strict Clippy, and Linux Docker Rust tests/strict Clippy. Windows app/core/roundtrip counts were 86/295/9 passed (6 ignored core/app tests); Linux counts were 84/298/10 passed (2 ignored core tests).
- Strict Clippy fixes covered reverse revision sorting, borrowed test slices, explicit non-truncating lock-file opens, default settings test initialization, autostart return expressions, and Linux process-stat iterator use.
- Phases 2.17–2.23 remain incomplete: independent versioned save backups and real cloud-conflict detection, safe interrupted-restore resume/rollback, complete provider status semantics and real account/platform coverage, backup retention/rehearsal, periodic/current archive-health checks, and verified NAS/cross-device workflows still need implementation or user-run environment checks. No live-account, physical-media, or NAS acceptance testing was performed.

## 2026-12-08 — Library Game Modal Layering

- Raised the library content stacking layer while its modal overlay is open, keeping game details above the fixed bottom hint bar. Added a regression test for opening and closing the game details modal.
- Validation: `npm exec vitest run src/__tests__/libraryViewModes.test.tsx` passed (2 tests); `npm run typecheck` passed.

## 2026-12-08 — Responsive Game Modal Actions

- Made the desktop game modal's available actions share a flexible row, including duplicate splitting; labels wrap and buttons move to additional rows when space is too narrow.
- Validation: `npm exec vitest run src\__tests__\gameLauncher.test.tsx src\__tests__\libraryViewModes.test.tsx` passed (36 tests; jsdom reported unimplemented scroll methods); `npm run build` passed with a Vite chunk-size warning. Browser preview checks with six actions in Turkish, German, Japanese and Arabic showed one row at viewport widths of 800 and 1000 pixels and no button overflow at 380 pixels.

## 2026-12-08 — Compact Save Selection and Duplicate Candidates

- Combined discovered and manually selected save paths into one compact list with in-place Add/Remove controls, selected file counts and sizes, and the existing explicit confirmation. Windows drive-path spelling variants no longer produce duplicate rows or selections; case-sensitive Linux paths remain distinct. Steam discovery also deduplicates equivalent roots by canonical location. Discovery coverage remains limited to the documented patterns.
- Validation: `npm exec vitest run src\__tests__\saveProtection.test.tsx src\__tests__\archiveWizard.test.tsx` passed (19 tests); `cargo test -p coldshelf-core --lib save_discovery::tests` passed (4 tests on Windows); `cargo clippy -p coldshelf-core --lib -- -D warnings` passed; `npm run build` passed with the existing Vite chunk-size warning.
- Browser-only synthetic preview checks confirmed in-place selection, duplicate-path merging and confirmation reset; Turkish, German and Arabic layouts had no panel or button overflow at 320, 480 and 900 pixels. These checks did not archive or restore real saves and do not complete Phase 2.17 acceptance testing.

## 2026-12-08 — Offline Save-Location Database and Automatic Candidates

- Bundled a pinned Ludusavi primary manifest with MIT license/provenance notices, also packaged as desktop resources. Automatic read-only local discovery uses exact store IDs, normalized titles/aliases or unambiguous install-directory matches across stores, with existing heuristics retained. Candidates remain unselected until the user adds and confirms them; source, database revision, match and incomplete-coverage warnings are localized in all ten languages.
- Added an explicitly requested Internet update, bounded YAML/download/decompression validation, atomic cache replacement and in-memory reuse. Failed updates keep the previous database; stale UI responses cannot replace another game's results. Database traversal rejects unsupported paths/registry entries, traversal and links below its trusted roots, with node/depth/result budgets. Native Windows/Linux rules are supported; recursive globs, secondary manifests and Wine/Proton prefixes are not. This does not guarantee every game's complete saves or finish Phase 2.17.
- Validation: `cargo test -p coldshelf-core --lib save_discovery::` passed (15 Windows tests); `cargo test -p coldshelf-app --test ipc_contract` passed (4 tests; types initially generated with `UPDATE_TS_BINDINGS=1`); `cargo clippy -p coldshelf-core --lib --tests -- -D warnings` and `cargo clippy -p coldshelf-app --lib -- -D warnings` passed. `npm exec vitest run src\__tests__\saveProtection.test.tsx src\__tests__\archiveWizard.test.tsx src\__tests__\i18n.parity.test.ts` passed (27 tests), and `npm run build` passed with the existing Vite chunk-size warning.
- Synthetic browser checks verified automatic discovery without selection, in-place Add/Remove and preservation after a simulated update failure; Turkish, German and Arabic layouts had no panel/button overflow at widths 320, 480 and 900. No real save archival/restore, live desktop database update or Linux runtime acceptance test was performed.

## 2026-12-08 — Content-Driven Game Detail Layout

- Made the game description full width, with store/local activity cards immediately below its natural height instead of stacking beside a short description. Activity cards align at the top in two columns on wide screens and stack on narrower screens; manual games retain one full-width local activity card.
- Validation: `npm exec vitest run src\__tests__\gameLauncher.test.tsx src\__tests__\localActivity.test.tsx` passed (36 tests); `npm run build` passed with the existing Vite chunk-size warning. Synthetic browser checks passed 18 short/long/empty-description cases in English/Turkish at widths 380, 800 and 1280: full-width descriptions, a consistent 16-pixel gap before activity cards and no horizontal modal overflow. A manual-game fixture also confirmed no empty second column.

## 2026-12-08 — Continuous Store Activity Background

- Removed the fixed 192-pixel height from the store activity glow layer. The existing store gradients now fill the card's natural height instead of ending abruptly partway through its content; other store-themed surfaces are unchanged.
- Validation: `npm exec vitest run src\__tests__\gameLauncher.test.tsx` passed (34 tests); `npm run build` passed with the existing Vite chunk-size warning. Synthetic browser checks confirmed full interior background coverage without horizontal overflow for Steam, Epic, GOG and Amazon at widths 320 and 480, including short unsupported-activity and tall achievement-list cards; the Steam card was visually inspected.

## 2026-12-08 — Restore Wizard Interactive Affordance & Hover Polish

- Updated all buttons, target-candidate chips, and clickable checkbox/radio option rows across `src/components/RestoreWizard.tsx`, `src/components/RestoreOperations.tsx`, `src/components/SaveRestore.tsx`, `src/components/ExtrasViewer.tsx`, and the Restore modal/drawer close buttons in `src/App.tsx` and `src/components/console/ConsoleShell.tsx` so every clickable control displays `cursor-pointer`, elevated surface/border contrast, explicit `enabled:hover:` / `hover:` visual feedback, active press feedback, and `disabled:cursor-not-allowed` when disabled.
- Added a regression test in `src/__tests__/restorePermissions.test.tsx` verifying that rendered buttons and toggle inputs/labels inside `RestoreWizard` retain pointer cursor and hover emphasis classes.
- Validation: `npm run build` (`tsc --noEmit && vite build`) passed with the existing Vite chunk-size warning; `npx vitest run src/__tests__/restorePermissions.test.tsx src/__tests__/restoreOperations.test.tsx src/__tests__/saveProtection.test.tsx src/__tests__/studio.and.restore.test.tsx src/__tests__/backgroundJobs.test.tsx src/__tests__/consoleMode.test.tsx` passed (6 test files, 48 tests).

## 2026-12-08 — Save Restore in the Game Wizard

- The restore wizard now loads archive-identity-checked save sets above the game controls and explains that saves require a separate confirmation. An explicit action can create a missing original save directory when its parent exists; the existing verified preview, conflict safety copies and cloud-risk acknowledgement remain mandatory. No real save files were restored during this change.
- Validation: `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\restorePermissions.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx src\__tests__\backgroundJobs.test.tsx` passed (41 tests; jsdom reported unimplemented scroll/canvas methods); `npm run typecheck`, `cargo test -p coldshelf-core save_restore_requires_unchanged_preview_and_preserves_existing_data -j 1` and `cargo check -p coldshelf-app -j 1` passed.

## 2026-12-08 — Save Restore Diagnostics

- Added local diagnostic events for save-set listing, original-directory preparation, preview and confirmed restoration, including outcomes, durations, counts and errors. The events do not log save contents or preview tokens. The existing game restore log alone did not establish whether the save restore was attempted or failed.
- Validation: `cargo test -p coldshelf-app --lib save_restore_diagnostics_record_success_and_failure_without_changing_results -j 1` and `cargo check -p coldshelf-app -j 1` passed. No real save restore was performed.

## 2026-12-08 — Save Restore Decision Before Game Restore

- The game restore wizard now previews save files immediately after a destination is chosen and requires each listed save set to be restored or explicitly skipped before starting the game restore. Conflict preview and cloud-risk acknowledgement remain mandatory; saves inside the game target should instead be restored after game extraction.
- Validation: `npx vitest run src\__tests__\saveProtection.test.tsx src\__tests__\restorePermissions.test.tsx src\__tests__\i18n.parity.test.ts src\__tests__\studio.and.restore.test.tsx src\__tests__\backgroundJobs.test.tsx` passed (43 tests; jsdom reported unimplemented scroll/canvas methods); `npm run typecheck` passed. A temporary, subsequently removed Rust test restored the real 20XX archive to a disposable directory and byte-compared all five files against their archived extras; the real save destination was not modified.

## 2026-12-08 — Phase 2.17 Non-Steam Save Discovery, Verified Locations & Independent Versioned Save Backups

- Extended `coldshelf-core::save_discovery` for non-Steam stores (`ubisoft_savegames` + Ludusavi `<root>` Ubisoft launcher resolution, `gog_galaxy_storage`, Windows `Saved Games` / `Documents/<name>` / `AppData/Roaming` / `LocalLow` + bounded 1-level developer folders, Linux `xdg_data` / `xdg_config`, and `™`/`®` title normalization), keeping all discovered suggestions as unverified candidates and rejecting symlinks/junctions. Wine/Proton prefixes and Windows Registry entries remain unsupported and report `unsupported_entries`.
- Added persisted user-verified save locations in SQLite (`verified_save_locations`, allowed in `snapshot_personal_artwork_references`) and surfaced missing-on-disk verified paths, unverified candidate counts, and absent selections in `SaveSelector` even while collapsed.
- Added `coldshelf-core::save_backups` (`coldshelf-save-backup.toml` v1.0) for immutable, timestamped, BLAKE3-verified save snapshots stored under `<app_config_dir>/coldshelf/save_backups` (configurable via `AppSettings.saveBackupsDir` in Settings) and managed via `GameSaveBackups` in `GameDetailModal` without altering game archives or touching real user directories/OneDrive.
- Shared safe restore primitives in `restore::saves` (`preview_save_backup_restore` + `restore_save_backup` with preview tokens, safety copies, displaced originals, and restore operation journal notices). Steam's `userdata/<account>/<app>/remote` warning remains a path-pattern hint only; actual cloud-sync status and remote save state are not detected (Phase 2.17 bullet 3 remains open).
- Validation (all isolated in `tempfile::tempdir()` / Vitest mocks):
  - `npm run typecheck`: passed (0 errors).
  - `npm test`: passed (11 tooling checks + 46 Vitest files / 291 tests, including 10-language `i18n.parity.test.ts` and `saveProtection.test.tsx`).
  - `npm run build`: passed (existing Vite large-chunk warning).
  - `cargo test --workspace -j 1`: Windows passed (`coldshelf-core` 312 lib + 9 `roundtrip` + 6 `save_backups` [2 ignored]; `coldshelf-app` 88 lib + 4 `ipc_contract` [2 ignored]; `coldshelf-cli` 1 `export_stl_cli`); Linux Docker (`rust:1-bookworm`) passed (`coldshelf-core` 315 lib + 10 `roundtrip` + 6 `save_backups` [2 ignored]; `coldshelf-app` 86 lib + 4 `ipc_contract`; `coldshelf-cli` 1 `export_stl_cli`).
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 errors and 0 warnings on both Windows and Linux Docker.
  - Real cloud-sync state detection and a live desktop UI walkthrough of the new independent save-backup panel were not performed.

## 2026-12-08 — Phase 2.17 Full Store Save Discovery (Xbox/EA/Epic) & Local Cloud-Sync Conflict Detection

- Extended `coldshelf-core::save_discovery` (and `stores::xbox::xbox_package_identity_name`) to cover **all** ColdShelf stores with `xbox_wgs`, `xbox_roaming_state` (`LocalAppData/Packages/<Identity>_*/`), `documents_ea` (`Documents/Electronic Arts`), `documents_bioware` (`Documents/BioWare`), and `epic_launcher_saves` (`LocalAppData/EpicGamesLauncher/Saved/Saves`), keeping every discovered suggestion as `"confidence": "candidate"` with no-follow traversal and symlink/reparse-point rejection.
- Exposed Ludusavi `cloud` flags in `save_discovery::database::Game` / `manifest::cloud_support` and added `coldshelf-core::cloud_conflict` (`detect_cloud_conflicts`, `CloudConflictReport`) to inspect local sync metadata (Steam `remotecache.vdf` tracked/AutoCloud/pending `syncstate` & `localconfig.vdf` `CloudEnabled`, Ubisoft `settings.yaml` `syncsavegames` & `.upload`/`.metadata`, Xbox `wgs`/`containers.index`), OS sync paths/NTFS Cloud Filter attributes (OneDrive, Nextcloud, Dropbox), Ludusavi `cloud` support, Steam `userdata/<account>/<app>/remote` layout, and active local launcher/OneDrive processes collected via `sysinfo` in `src-tauri` (`build_cloud_conflict_context`).
- Wired `SaveRestorePreview.cloud_report` into `preview_save_restore_with_context` and `preview_save_backup_restore_with_context`, updated `ipc_contract` TypeScript generation (`src/types/generated/ipc-types.ts`), created shared `src/components/CloudConflictPanel.tsx` used by both `SaveRestore` and `GameSaveBackups` (showing risk level, signals/evidence, honest `remoteServerChecked: false` disclosure, mandatory risk confirmation, and a **"Restore to a separate folder instead"** decision button), updated all 10 locale files cleanly, and marked all Phase 2.17 items `[x]` in `ROADMAP.md` along with `SPEC.md`, `ARCHITECTURE.md`, `README.md`, and `MANUAL_TESTING.md`.
- Validation:
  - `npm run typecheck`, `npm test` (11 tooling checks + 46 Vitest files / 293 tests), and `npm run build` passed.
  - Windows `cargo test --workspace -j 1` (including `save_discovery` 20 lib, `cloud_conflict` 3 lib, `roundtrip` 9, `save_backups` 7, `ipc_contract` 4) and `cargo clippy --workspace --all-targets -- -D warnings` passed cleanly.
  - Linux Docker (`rust:1-bookworm`) `cargo test --workspace -j 1` (`coldshelf-core` 319 lib + 10 `roundtrip` + 7 `save_backups`; plus `coldshelf-app` & `coldshelf-cli`) and `cargo clippy --workspace --all-targets -- -D warnings` passed cleanly.
  - Read-only + disposable live-host verification across all installed stores on Windows (`22` scanned games across `Steam`, `Epic`, `Gog`, `Ubisoft`, `Xbox`, `Ea`, `Amazon`, `Manual`) confirmed Xbox/Ubisoft/Epic/Steam/Amazon save discovery and real local cloud-conflict detection (`XboxWgsContainer`, `UbisoftCloudSyncEnabled`, `OneDriveFolder`, `SteamRemoteCache`, `LudusaviCloudKnown`) without altering real saves, plus disposable v1/v2 save backup/restore and safety-copy verification in `%TEMP%\coldshelf-phase217-live` (subsequently deleted). Remote cloud servers are not queried; Wine/Proton prefixes and Windows Registry saves remain out of scope.

## 2026-12-08 — Phase 2.18 Interrupted Restore Recovery

- Implemented durable operation state and safe recovery across `coldshelf-core::restore::recovery` (integrated into `restore::extract`, `restore::saves`, and `save_backups`) and `src-tauri/src/restore_journal.rs`:
  - Persists locked, `sync_all()`-flushed `<app_data>/restore-operations/<uuid>.json` records across `preparing -> staging -> staged_verified -> installing -> registering -> completed | failed | rolling_back`, paired with same-filesystem `.coldshelf-op-<uuid>/` staging/plan/backup workspaces (`plan.json` + `stage/` + `backup/` + `store_backup/` for Steam `.acf`).
  - Added read-only `probe_filesystem_recovery` (`RestoreRecoveryPreflight`) checking destination existence, filesystem type, hard-link support, read-only mounts, network/virtual filesystems (`cifs`, `smb*`, `nfs*`, `sshfs`, `webdav`, `rclone`, `9p`, `virtiofs`), same-filesystem staging, and free space before modifying destinations.
  - Added `rollback_restore_operation` (`rollback_restore_operation_cmd`) and `resume_restore_operation` (`resume_restore_operation_cmd`), restoring backed-up originals (with BLAKE3 verification where recorded and Steam `.acf` rollback), removing only newly created files/empty dirs while leaving unrelated files untouched, verifying staged/partially installed files before resume, and retaining backups/safety copies/records if recovery fails (`RecoveryFailed`).
- Upgraded `RestoreWizard.tsx`, `CloudConflictPanel.tsx`, `RestoreOperations.tsx`, `src/types/ipc.ts`, `src-tauri/tests/ipc_contract.rs`, and all 10 locale files (`en`, `tr`, `es`, `fr`, `de`, `pt`, `zh`, `ru`, `ja`, `ar`) to show destination, conflicts, space telemetry, filesystem capability/unsupported reasons, recovery strategy radios (`backup_and_rollback` vs `direct_replace_no_rollback`), and Roll back / Resume / Dismiss actions.
- Updated `ROADMAP.md` (all Phase 2.18 items `[x]`), `SPEC.md`, `ARCHITECTURE.md`, `README.md`, and `MANUAL_TESTING.md`. Physical hardware power-loss write-cache behavior depends on the host OS/storage controller and remains outside automated CI.
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 297 tests, including `i18n.parity.test.ts`, `restorePermissions.test.tsx`, `restoreOperations.test.tsx`, `saveProtection.test.tsx`, `studio.and.restore.test.tsx`), and `npm run build` passed.
  - Windows `cargo test --workspace -j 1` (`coldshelf-core`: 316 lib [4 ignored], 9 `restore_recovery`, 9 `roundtrip`, 7 `save_backups`; `coldshelf-app`: 88 lib [2 ignored], 4 `ipc_contract`; `coldshelf-cli`: 1 `export_stl_cli`) and `cargo clippy --workspace --all-targets -- -D warnings` passed with 0 warnings.
  - Linux Docker (`rust:1-bookworm`) `cargo test --workspace -j 1` (`coldshelf-core`: 318 lib [2 ignored], 9 `restore_recovery`, 10 `roundtrip`, 7 `save_backups`; `coldshelf-app`: 86 lib, 4 `ipc_contract`; `coldshelf-cli`: 1 `export_stl_cli`) and `cargo clippy --workspace --all-targets -- -D warnings` passed with 0 warnings.
  - Disposable Windows live-host CLI check (`pack -> verify -> restore` over existing conflicting + unrelated files in `%TEMP%\coldshelf-phase218-live`, subsequently deleted) passed cleanly.

## 2026-12-09 — v0.60.1 Fast Tree-Scan Conflict Preview, Live Progress & Strategy Warning

- Optimized `coldshelf-core::restore::extract::preview_game_restore` with a single-pass directory-tree walk (`PreviewDirNode` + `scan_preview_dir` using one `Dir::entries()` call per existing directory, skipping missing subtrees cleanly, and preserving no-follow/case-folding/blocked-parent guarantees) and added `preview_game_restore_with_progress`. Previously, re-opening every ancestor directory per file caused thousands of redundant handle/stat syscalls on large games (e.g., 3,746 files) and made the check appear stalled.
- Updated `preview_game_restore_cmd` in `src-tauri/src/commands/restore.rs` to stream `coldshelf://task-progress` stages (`reading_checksums`, `scanning_conflicts`, `probing_filesystem`) via `TauriTaskProgressReporter` and record `game_restore_preview` start/completed/failed timing entries via `append_log`.
- Updated `src/components/RestoreWizard.tsx` to display a live `MiniProgressBar` and spinner (`Loader2`) while `game_restore_preview` is running, and switched the safety banner between `restoreSafety.warningSafe` (when `backup_and_rollback` is active) and `restoreSafety.warning` (when `direct_replace_no_rollback` is active) across all 10 locale files (`en`, `tr`, `ar`, `de`, `es`, `fr`, `ja`, `pt`, `ru`, `zh`).
- Stabilized `src/__tests__/restorePermissions.test.tsx:158` with `waitFor` for React 19 passive `SaveRestore` effect flushing under parallel Vitest runs, and added progress/warning coverage in `src/__tests__/studio.and.restore.test.tsx` and `crates/coldshelf-core/tests/restore_recovery.rs`.
- Bumped workspace version `0.60.0 -> 0.60.1` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 298 tests), and `npm run build` passed.
  - Windows `cargo test -p coldshelf-core --test restore_recovery -j 4` (10 passed), `cargo test -p coldshelf-app --lib commands::restore -j 4` (5 passed), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` verified on `0.60.1`. Linux Docker check skipped because the Docker Desktop daemon was not running on this host.

## 2026-12-09 — v0.60.2 Failing/Stalled Media Inspection Hardening & Diagnostics

- Hardened `coldshelf-core::restore::source::VolumeSource::open_path` to use a single `fs::metadata(path)` call instead of separate `is_file()`/`is_dir()` stats and to propagate genuine OS I/O/controller errors (converting only `ErrorKind::NotFound` to `VolumeNotFound`), avoiding doubled OS timeouts and hidden disk errors on failing removable drives.
- Added `inspect_media` start/completed/failed timing logs to `inspect_coldshelf_media` in `src-tauri/src/commands/storage.rs`.
- Updated `RestoreWizard.tsx` to load archive metadata and extras sequentially (`inspectColdShelfMedia` before `listArchiveExtras`) with a `manifestGeneration` stale-load guard, surface initial-mount inspect errors visibly instead of silencing them (`silentOnError = false`), and show a `5s` `views.restore.slowMediaHint` alert below loading/preview progress bars across all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Added initial-mount inspect error test coverage in `src/__tests__/studio.and.restore.test.tsx`.
- Bumped workspace version `0.60.1 -> 0.60.2` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 299 tests), and `npm run build` passed.
  - Windows `cargo test -p coldshelf-core --test restore_recovery -j 4` (10 passed), `cargo test -p coldshelf-app --lib commands::restore -j 4` (5 passed [85 filtered]), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.60.2`.

## 2026-12-09 — v0.60.3 Complete Multi-Phase Percentage Progress Across Restore, Rollback, Resume & Backups

- Eliminated silent post-extraction pauses during game restores by emitting structured percentage progress across every phase of `coldshelf-core::restore::{extract,recovery}`: `preparing_backup`, `backing_up_and_installing`, `registering_store`, and `cleaning_workspace` (`remove_workspace_with_progress`), and throttled redundant per-file `sync_all()` journal flushes in `install_planned_game_files` / `resume_game_operation` to every 64th file (still flushing on the 1st file, last file, whenever `hook.is_some()`, and before `record_failure`).
- Exposed `rollback_restore_operation_with_progress`, added percentage progress reporting to `resume_restore_operation` (`verifying_staged`, `backing_up_and_installing`, `cleaning_workspace`) and `create_save_backup_with_progress` (`backing_up_saves`), and wired `TauriTaskProgressReporter` across `restore_journal.rs`, `commands/{saves,restore}.rs`, and `application_backup.rs` (`packing_app_backup`, `inspecting_app_backup`).
- Updated `src/utils/i18nFormat.ts` (`isFileCountJobPhase`, `formatJobProgressSummary`), `RestoreWizard.tsx`, `BackgroundJobsDock.tsx`, and `TopConsoleBar.tsx` so file-count restore phases display accurate percentages and file counts instead of formatting counts as bytes, and added live percentage `MiniProgressBar` indicators to `RestoreOperations.tsx`, `GameSaveBackups.tsx`, `SaveRestore.tsx`, and `ApplicationBackupSettings.tsx`.
- Added localized stage labels (`common.filesUnit`, `views.archive.phases.*`, `progress.stages.*`) across all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`) and expanded tests in `crates/coldshelf-core/tests/restore_recovery.rs`, `src/__tests__/restoreOperations.test.tsx`, `src/__tests__/i18nFormat.test.ts`, `src/__tests__/applicationBackup.test.tsx`, and `src/__tests__/saveProtection.test.tsx`.
- Bumped workspace version `0.60.2 -> 0.60.3` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 301 tests), and `npm run build` passed.
  - Windows `cargo test -p coldshelf-core --test restore_recovery -j 4` (11 passed), `cargo test -p coldshelf-core --test save_backups -j 4` (7 passed), `cargo test -p coldshelf-app --lib commands::restore -j 4` (5 passed [85 filtered]), `cargo test -p coldshelf-app --lib application_backup -j 4` (3 passed [87 filtered]), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.60.3`.

## 2026-12-09 — v0.61.0 Multi-Store Post-Restore Registration & Launcher Re-Linking

- Added `StoreRegistrationStatus` (`registered`, `requires_elevation`, `manual_action_required`, `not_applicable`) and `requires_launcher_restart` to `RestorePostAction` in `crates/coldshelf-core/src/stores/mod.rs` (re-exported from `coldshelf-core` and reflected in `src-tauri/tests/ipc_contract.rs` / `src/types/generated/ipc-types.ts`), alongside shared `clean_store_install_path` (stripping Windows `\\?\` verbatim prefixes) and `write_file_atomic_no_symlink` helpers.
- Implemented automatic post-restore store registration and enriched snapshots across all supported PC storefronts:
  - **Epic Games (`stores/epic.rs`, `archive/mod.rs`):** Enriched `prepare_snapshot` and `copy_store_snapshot` (legacy `.item`), resolved `namespace`/`catalog_item_id`/`version`/`launchExecutable` across snapshot metadata, `.egstore/*.mancpn`, full EGLv2 `installations.jsonl` history (including previously `deleted: true` entries for existing archives such as `20XX`), `library-cache.json`, and `.item` manifests; atomically registered restored installs in EGLv2 `installations.jsonl` (tombstoning stale active entries and copying `.egstore/*.manifest` to match the active `installationId`) as well as existing legacy `.item` / `LauncherInstalled.dat`.
  - **Amazon Games (`stores/amazon.rs`):** Enriched `prepare_snapshot` from `GameInstallInfo.sqlite` and added atomic `DbSet` upsert via `PRAGMA table_info` column inspection while preserving existing `InstallVersion` / `ManifestSignatureKeyId` metadata.
  - **GOG Galaxy (`stores/gog.rs`), EA App (`stores/ea.rs`), Ubisoft Connect (`stores/ubisoft.rs`):** Restored snapshot manifest/state files (`goggame-*.info`, `__Installer/installerdata.xml`, `uplay_install.state`), validated allowlisted EA `[HKEY_LOCAL_MACHINE\...]` targets, wrote clean Windows HKLM registry install metadata (returning `RequiresElevation` on `PermissionDenied` instead of failing the restore), and returned store launch URIs (`goggalaxy://openGameView/<id>`, `origin2://game/launch/?offerIds=<id>`, `uplay://launch/<id>/0`).
  - **Xbox / GDK (`stores/xbox.rs`) & Steam (`stores/steam.rs`):** Restored missing `MicrosoftGame.config` and attempted `Add-AppxPackage -Register -DisableDevelopmentMode` on Windows with `msxbox://game/?productId=<id>` fallback; updated Steam `register_restored_game` to rewrite `"installdir"` in snapshot `.acf` files when restored into a renamed folder.
- Expanded `validate_restore_launch_uri` in `src-tauri/src/commands/launcher.rs` with strict validation for Steam, Epic, GOG, Amazon, EA, Ubisoft, and Xbox URIs, and updated `RestoreWizard.tsx`, `src/utils/i18nFormat.ts`, and all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`) with per-store registration messages, launcher buttons, and an admin-restart prompt when `requires_elevation` occurs.
- Updated section 3.2 of `ARCHITECTURE.md` and added isolated unit/UI tests across `crates/coldshelf-core/src/stores/*.rs`, `src-tauri/src/commands/launcher.rs`, `src/__tests__/i18nFormat.test.ts`, and `src/__tests__/studio.and.restore.test.tsx`.
- Bumped workspace version `0.60.3 -> 0.61.0` (`minor`).
- Validation:
  - `cargo test -p coldshelf-core -j 4` (326 unit [+4 ignored], 11 `restore_recovery`, 9 `roundtrip`, 7 `save_backups`), `cargo test -p coldshelf-app --lib -j 4` (88 passed, 2 ignored), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 302 tests), and `npm run build` passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.61.0`.

## 2026-12-10 — v0.62.0 Phase 2.19 Game Recoverability Overview

- Added `src/utils/recoverability.ts` with pure, defensive helpers (`analyzeArchiveMetadataCompleteness`, `analyzeGameMetadataCompleteness`, `getStoreRestoreGuideKey`, `getStoreDependencyKey`, `storeExpectsSnapshot`, `recoverabilityBadgeClasses`, `OfflineReportUiState`) to classify missing/unconfirmed archive and library metadata and map store dependency/restore guidance keys.
- Upgraded `src/components/OfflinePlayReport.tsx` (`onStatusChange`) and `src/components/RecoverabilityOverview.tsx` into 5 clearly separated sections (`1. Archive integrity`, `2. Save inclusion`, `3. Launcher & license dependencies`, `4. Known restore steps`, `5. Offline-play verification`) with honest status badges (`Verified this session` vs `Historical check only` vs `Not verified` vs `User-reported (unverified)` vs `Unavailable`), save-set file counts/source list, incomplete-manifest `role="note"` callouts, and multi-volume/missing-snapshot guidance.
- Added `src/components/GameRecoverabilityOverview.tsx` (collapsed by default with zero IPC calls until expanded, multi-copy isolation notice, multi-archive selector, monotonic async generation guard, archive identity mismatch protection, standalone save-backup + verified-location counts, store/GamePass/protected-Xbox dependency notes, and `Open in Storage & Media to verify` navigation) and wired it into `src/components/GameDetailModal.tsx`, `src/components/ShelfView.tsx`, `src/components/library/LibraryView.tsx`, `src/components/library/types.ts`, and `src/App.tsx`; also passed `manifest` to `RecoverabilityOverview` and added one-click **Inspect** buttons on mounted device and Vault rows in `src/components/MediaView.tsx`.
- Added `views.media.inspectArchiveAction` and `recoverability.*` translations across all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Expanded isolated test coverage in `src/__tests__/recoverability.test.tsx` (21 tests), `crates/coldshelf-core/src/manifest.rs` (`parses_manifest_with_incomplete_optional_metadata`), and `src-tauri/src/commands/restore.rs` (`save_sets_and_offline_reports_enforce_archive_identity_and_copy_isolation`), and updated `ROADMAP.md` (marking Phase 2.19 `[x]`), `README.md`, and `MANUAL_TESTING.md`.
- Bumped workspace version `0.61.0 -> 0.62.0` (`minor`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 306 tests, including `i18n.parity.test.ts` and `recoverability.test.tsx`), and `npm run build` passed.
  - `cargo test --workspace -j 4` (`coldshelf-core`: 327 unit [+4 ignored], 11 `restore_recovery`, 9 `roundtrip`, 7 `save_backups`; `coldshelf-app`: 89 unit [+2 ignored], 4 `ipc_contract`; `coldshelf-cli`: 1 `export_stl_cli`), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - `docker info` failed (Docker unavailable), so the Linux Docker Rust check was not run.
  - Post-bump `npm run typecheck`, `npx vitest run src/__tests__/i18n.parity.test.ts src/__tests__/recoverability.test.tsx`, and `cargo test -p coldshelf-app --test ipc_contract -j 4` verified on `0.62.0`.

## 2026-12-11 — v0.62.1 Steam Activity Error Reporting & Safe Activity Diagnostics

- Fixed `build_activity_result` in `crates/coldshelf-core/src/accounts/steam.rs` so failed Steam activity fetches populate `last_played_error` alongside `playtime_error` instead of leaving `last_played_error` as `None` (which previously displayed "No last-played date is available" on error), and preserved both sanitized API and Community fallback error messages when both paths fail.
- Added secret-free `[store_activity]` diagnostic logging (`log_store_activity_outcome`) to `get_steam_game_activity_cmd` and `get_store_game_activity_cmd` in `src-tauri/src/commands/accounts.rs` so failed or partial store-activity requests record sanitized field errors, store, `app_id`, `auth_mode`, and timing in `coldshelf.log` without logging tokens, cookies, API keys, SteamIDs, or URLs.
- Bumped workspace version `0.62.0 -> 0.62.1` (`patch`).
- Validation:
  - `cargo test -p coldshelf-core --lib accounts::steam -j 4` (11 passed [321 filtered]), `cargo test -p coldshelf-app --lib commands::accounts -j 4` (3 passed [89 filtered]), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - `npm run typecheck` and `npx vitest run src/__tests__/gameLauncher.test.tsx` (34 passed) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.62.1`.

## 2026-12-11 — v0.62.2 Steam Community `valve-ssr-data` Login & Sync Fix

- Added `extract_valve_ssr_json`, `parse_ssr_owned_games`, and `parse_authenticated_steam_games_page_html_for_user` in `crates/coldshelf-core/src/accounts/steam.rs` so Steam Community `/games/?tab=all` HTML pages migrated to React SSR (`#valve-ssr-data` with `UserConfig` + `renderContext.queryData` `OwnedGames`) parse cleanly alongside legacy `gameslist_config`/`rgGames` pages while still verifying `logged_in == true` and matching `steamid`.
- Added `steamLoginSecure` JWT token fallback in `link_steam_session_with_progress` and `sync_account` (`crates/coldshelf-core/src/accounts/mod.rs`) when Steam Community HTML sync fails and no separate `webapi_token` is cached.
- Updated `steam_init_script()` in `src-tauri/src/auth_webview/steam.rs` to extract `UserConfig` identity and `OwnedGames` rows from `#valve-ssr-data` inside the Steam login WebView.
- Added unit tests `parse_authenticated_steam_games_page_html_supports_valve_ssr_data` and `#valve-ssr-data` assertions in `steam_init_script_decodes_jwt_sub_and_avoids_url_bloat`.
- Bumped workspace version `0.62.1 -> 0.62.2` (`patch`).
- Validation:
  - `cargo test -p coldshelf-core --lib accounts::steam -j 4` (12 passed [321 filtered]), `cargo test -p coldshelf-app --lib auth_webview::steam -j 4` (4 passed [88 filtered]), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.62.2`.

## 2026-12-11 — v0.62.3 Store-Grouped Single-Game Archive Paths & Collision Fallback

- Added `suggest_archive_output_dir` (and `short_store_app_id` / `is_archive_dir_available`) in `crates/coldshelf-core/src/archive/mod.rs` (re-exported from `coldshelf-core` and exposed via Tauri command `suggest_archive_output_dir_cmd` in `src-tauri/src/commands/archive.rs` & `src-tauri/src/lib.rs`) to organize single-game archive destinations by store subfolder (`<mount>/ColdShelf/<store>/<slug>` or `<savedFolder>/<store>/<slug>`), automatically appending `-<short_id>` (short store app ID or 8-hex-char BLAKE3 digest for long IDs) and `-2`, `-3`, ... counters when the primary target directory already exists and is non-empty on disk.
- Updated `pack_archive_with_saves` (`output_matches_slug` in `crates/coldshelf-core/src/archive/mod.rs`) so collision-suffixed target directories (`<slug>-*`) stage directly without double-nesting `<slug>`, and raised bounded manifest discovery caps in `crates/coldshelf-core/src/storage/mod.rs` (`MAX_DIRS_SCANNED = 512`, inner children cap = `128`/`64`) while preserving depth-3 scanning for both legacy store-less archives (`ColdShelf/<slug>`) and new store-grouped layouts (`ColdShelf/<store>/<slug>`).
- Updated `joinArchiveSubdir` (`src/components/archive-wizard/types.ts`), `suggestArchiveOutputDir` (`src/types/ipc.ts`), `DriveAndIsoSelector.tsx`, and `ArchiveWizard.tsx` (with generation-guarded async target resolution `targetSuggestionGenRef` that respects manual path edits/browse picks and refreshes targets across store copy switches and saved archive folder clicks).
- Added isolated Rust and frontend tests covering multi-store separation, legacy store-less archive coexistence/reconciliation/selective deletion, anti-double-nesting on collision suffixes, and copy switching across `crates/coldshelf-core/src/archive/mod.rs`, `crates/coldshelf-core/src/catalog/shelf_sync.rs`, `src/__tests__/archiveWizard.test.tsx`, and `src/__tests__/backgroundJobs.test.tsx`.
- Bumped workspace version `0.62.2 -> 0.62.3` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 307 tests), and `npm run build` passed.
  - `cargo test -p coldshelf-core -j 4` (332 unit passed, 4 ignored pre-existing host-OS tests; 11 `restore_recovery`; 9 `roundtrip`; 7 `save_backups`), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.62.3`.

## 2026-12-11 — v0.62.4 Live Archive Deletion Progress Bar

- Added symlink/junction-safe bottom-up directory scanning and file-by-file deletion progress reporting (`collect_dir_entries_bottom_up`, `remove_collected_entries`, `delete_shelf_archive_with_progress`, `delete_archive_from_storage_with_progress`) in `crates/coldshelf-core/src/catalog/shelf_sync.rs` (re-exported via `crates/coldshelf-core/src/catalog/mod.rs` and `crates/coldshelf-core/src/lib.rs`) emitting `scanning_files`, `deleting_files`, and `updating_catalog` stages.
- Wired `TauriTaskProgressReporter::new(app, "delete_archive")` (including `checking_storage` when removing files on disk) into `delete_shelf_archive_cmd` and `delete_archive_from_storage_cmd` in `src-tauri/src/commands/storage.rs`.
- Added `"rose"` tone styling to `src/components/MiniProgressBar.tsx`, added an inline `MiniProgressBar` (`useTaskProgress("delete_archive", deleting)`), loading spinner (`Loader2`), disabled controls, and Escape/cancel protection during deletion inside the "Remove from Shelf" confirmation panel in `src/components/ShelfView.tsx`, and wired `activeOp === "delete"` to `"delete_archive"` with an inline progress bar in `src/components/MediaView.tsx`.
- Added localized deletion stage and action strings (`views.shelf.deletingButton`, `progress.stages.{checking_storage,deleting_files,updating_catalog}`, `progress.actions.removingFromShelf`) across all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Added unit and UI progress tests (`delete_shelf_archive_with_progress_emits_deleting_files_and_updating_catalog_stages` in `crates/coldshelf-core/src/catalog/shelf_sync.rs` and live `coldshelf://task-progress` bar assertions in `src/__tests__/studio.and.restore.test.tsx`).
- Bumped workspace version `0.62.3 -> 0.62.4` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 308 tests, including `i18n.parity.test.ts` and `studio.and.restore.test.tsx`), and `npm run build` passed.
  - `cargo test -p coldshelf-core --lib catalog::shelf_sync -j 4` (11 passed [326 filtered]), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.62.4`.

## 2026-12-11 — v0.63.0 Multi-Archive Media Discovery, Combined Cover Collage & Session Verification Persistence

- Added in-memory current-session BLAKE3 verification tracking (`recordSessionVerification`, `getSessionVerification`, `clearSessionVerification`, `resetSessionVerifications`) in `src/utils/recoverability.ts` and wired it into `src/components/MediaView.tsx` and `src/components/GameRecoverabilityOverview.tsx` so verified archives retain their green `Verified this session` status across re-inspects, tab switches, and shelf/library details during the same session, and refined `recoverability.badges.historicalOnly` across all 10 locales (e.g. `Previously verified` / `Önceki oturumda doğrulandı`).
- Extended `ClassifiedStorageVolume` (`crates/coldshelf-core/src/storage/{mod,windows,linux}.rs`, `src/types/generated/ipc-types.ts`, and `src-tauri/src/watcher.rs`) with `manifests: Vec<ArchiveManifestSummary>` populated via `probe_all_coldshelf_manifest_summaries`, returning every standalone archive on removable volumes sorted deterministically while keeping `manifest` set to the first entry for compatibility.
- Updated `src/components/MediaView.tsx` device cards to list every standalone archive individually with per-archive Inspect, Verify, Restore, and Delete controls, and added `ritual.collectionArchiveCount` across all 10 locales so non-Vault multi-archive drives display archive counts rather than Vault labels.
- Updated `src/App.tsx` and `src/components/MediaRitualOverlay.tsx` so multi-archive drives (and mixed standalone + Vault drives) render a combined unique-game cover collage grid (`ritual-vault-collage`, deduplicating identical covers across store copies while highlighting the active tile for either copy) alongside a selectable list of every archive.
- Added isolated Rust and frontend tests in `crates/coldshelf-core/src/storage/mod.rs` (`probe_all_coldshelf_manifest_summaries_returns_all_legacy_and_store_grouped_archives`), `src/__tests__/mediaRitualArtwork.test.tsx`, `src/__tests__/recoverability.test.tsx`, and `src/__tests__/studio.and.restore.test.tsx`.
- Bumped workspace version `0.62.4 -> 0.63.0` (`minor`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 311 tests), and `npm run build` passed.
  - `cargo test -p coldshelf-core --lib storage -j 4` (6 passed [332 filtered]), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.63.0`.

## 2026-12-11 — v0.63.1 Live Byte-Level Parity Check Progress Bar

- Added `stream_hash_file_with_progress` in `crates/coldshelf-core/src/parity/mod.rs` and upgraded `scan_shelf_health_with_progress` so all three scan phases (`verifying_payload`, `scanning_shards`, `verifying_parity`) emit smooth clamped byte-level progress (`current` / `total`) as payload chunks, data stripes, and `.rs` parity shards are streamed.
- Wired `useTaskProgress("scan_health", parityBusy !== null)` and inline `MiniProgressBar` indicators (`data-testid="dashboard-parity-progress"` with byte formatting and `data-testid="dashboard-scan-progress"` during location scanning) plus loading spinners (`Loader2`) into `src/components/ArchiveHealthDashboard.tsx`.
- Enabled byte formatting for `scan_health` and `repair` in `src/components/MediaView.tsx` and added an inline `data-testid="media-inspect-progress"` bar inside the inspected archive card during parity health scanning and repair alongside a button spinner.
- Added unit and UI progress tests (`scan_shelf_health_with_progress_emits_byte_progress_for_all_stages` in `crates/coldshelf-core/src/parity/mod.rs` and live `coldshelf://task-progress` byte-progress assertions in `src/__tests__/archiveHealthDashboard.test.tsx`).
- Bumped workspace version `0.63.0 -> 0.63.1` (`patch`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 46 Vitest files / 312 tests, including `archiveHealthDashboard.test.tsx`), and `npm run build` passed.
  - `cargo test -p coldshelf-core --lib parity -j 4` (12 passed [327 filtered]), `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed), and `cargo clippy --workspace --all-targets -j 4 -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.63.1`.

## 2026-12-11 — v0.64.0 Phase 2.20 Store Integration Reliability

- Added `AccountSyncStatus` (`Complete`, `Partial`, `Failed`, `Expired`, `Unknown`) and backward-compatible `#[serde(default)]` `sync_status` + `last_sync_attempt_at` fields on `LinkedAccountInfo` (`crates/coldshelf-core/src/accounts/mod.rs`, re-exported from `coldshelf-core`, synchronized into `src/types/generated/ipc-types.ts` via `ts-rs`).
- Added `sanitize_account_error` (stripping URL query/fragment parameters and redacting `steamLoginSecure`, `sessionid`, `npsso`, `access_token`, `refresh_token`, `key`, `Bearer`, `Basic`, `Ubi_v1 t=`, `XBL3.0 x=`, `Cookie:`, and `Authorization:` patterns), `classify_account_error`, and `build_failed_sync_account`, and updated HTTP error mappings across `amazon.rs`, `ea.rs`, `epic.rs`, `steam.rs`, `ubisoft.rs`, and `xbox.rs` to use `reqwest::Error::without_url()`.
- Unified all 8 account-capable stores (`Steam`, `Gog`, `Epic`, `Amazon`, `Ea`, `Ubisoft`, `Xbox`, `Playstation`) under `StoreOperations` generation locks in `src-tauri/src/auth_webview/mod.rs` (replacing the separate `GOG_OPERATION_LOCK`/`gog_generation`), added per-window callback nonces to Steam and Amazon init scripts (`steam.rs`, `oauth_stores.rs`), enforced generation checks inside Steam/GOG/EA/PSN pollers (`window.rs`), serialized `get_steam_game_activity_cmd` and `link_steam_account`, and persisted classified `Failed`/`Expired` outcomes in `sync_one_account` (`src-tauri/src/commands/accounts.rs`) without overwriting previous `last_synced_at` or cached game libraries.
- Added `src/utils/accountSyncStatus.ts` (`classifyLinkedAccountState`, `getProviderLimitationKey`) and `getLinkedAccounts` in `src/types/ipc.ts`, updated `src/components/settings/AccountsSettings.tsx` with distinct status badges (`Complete`, `Stale (>7d)`, `Partial`, `Failed`, `Session Expired`, `Unverified`), **Last complete sync** vs **Last attempt**, cached-library-retained notices, reconnect CTAs, mid-sync **Sign Out** that never resurrects disconnected accounts, and collapsible provider limitation notes across all 10 locale files (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Updated `MANUAL_TESTING.md`, `README.md`, `ARCHITECTURE.md`, and `ROADMAP.md` (keeping Phase 2.20 real-account Windows & Linux Desktop validation unchecked `[ ]` and separate from automated CI).
- Added isolated Rust and frontend regression tests in `crates/coldshelf-core/src/accounts/mod.rs`, `src-tauri/src/auth_webview/{mod,steam,oauth_stores,window}.rs`, `src-tauri/src/commands/accounts.rs`, `src-tauri/tests/ipc_contract.rs`, and `src/__tests__/accountSyncReliability.test.tsx`.
- Bumped workspace version `0.63.1 -> 0.64.0` (`minor`).
- Validation:
  - `npm run typecheck`, `npm test` (11 script checks + 47 Vitest files / 316 tests, including `accountSyncReliability.test.tsx` and `i18n.parity.test.ts`), and `npm run build` passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) and `cargo test --workspace -j 1` passed (`coldshelf-app` lib: 91 passed, 2 ignored; `ipc_contract`: 4 passed; `coldshelf-cli` `export_stl_cli`: 1 passed; `coldshelf-core` unit: 340 passed, 4 ignored; `restore_recovery`: 11 passed; `roundtrip`: 9 passed; `save_backups`: 7 passed).
  - Linux Docker Rust CI was not run because the Docker daemon was not running on the host (`docker info` failed); real-account Windows & Linux Desktop verification remains `NOT RUN` per `MANUAL_TESTING.md` section `2.20`.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.64.0`.

## 2026-12-11 — v0.64.1 Linux Cross-Platform Build & Clippy Fix + Linux Docker CI Verification

- Removed the restrictive `#[cfg(any(target_os = "windows", test))]` guard on `xbox_product_uri` in `src-tauri/src/commands/launcher.rs` so `validate_restore_launch_uri` and `open_game_in_store_cmd` compile cleanly on Linux.
- Guarded Windows-only `std::io` imports (`crates/coldshelf-core/src/stores/{ea,gog,ubisoft}.rs`) with `#[cfg(target_os = "windows")]` and `build_gog_registry_values` / `format_ubisoft_install_dir` helpers with `#[cfg(any(target_os = "windows", test))]` to resolve all Linux-only unused-import and dead-code Clippy warnings.
- Bumped workspace version `0.64.0 -> 0.64.1` (`patch`).
- Validation:
  - Linux Docker Rust CI (`docker compose run --rm dev sh -c "cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings"`): `coldshelf-app` lib (89 passed), `ipc_contract` (4 passed), `coldshelf-cli` `export_stl_cli` (1 passed), `coldshelf-core` unit (342 passed, 2 ignored), `restore_recovery` (11 passed), `roundtrip` (10 passed), `save_backups` (7 passed), and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) all passed.
  - Windows Rust CI (`cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings`): `coldshelf-app` lib (91 passed, 2 ignored), `ipc_contract` (4 passed), `coldshelf-cli` `export_stl_cli` (1 passed), `coldshelf-core` unit (340 passed, 4 ignored), `restore_recovery` (11 passed), `roundtrip` (9 passed), `save_backups` (7 passed), and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) all passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.64.1`.

## 2026-12-11 — v0.64.2 Epic Games & Console Screenshot Streaming/Timeout Fixes

- Enabled `gzip` and `deflate` features on the workspace `reqwest` dependency in `Cargo.toml` so multi-megabyte Epic API JSON responses and compressed endpoints transfer cleanly.
- Hardened Epic Games HTTP requests (`crates/coldshelf-core/src/accounts/epic.rs`) and `link_epic_account` (`src-tauri/src/commands/accounts.rs`): replaced blocking `resp.text()`/`resp.json()` total-transfer timeout wrappers (`Waited::TimedOut -> reqwest::error::decode`) with bounded chunked streaming (`read_response_text_bounded`), `connect_timeout`, transient GET retries with backoff (`send_epic_get_text`), stage-annotated `reqwest::Error` formatting (`without_url` / redacted JSON parse errors), and URL/token sanitization.
- Fixed remote artwork and console screenshot downloads (`crates/coldshelf-core/src/metadata/artwork_io.rs`, re-exported via `crates/coldshelf-core/src/metadata/mod.rs` and `crates/coldshelf-core/src/lib.rs`, and consumed in `src-tauri/src/commands/media.rs`): added shared `build_artwork_http_client`, chunked `read_image_bytes_bounded` streaming with a 120s total deadline and single transient retry, accurate `ColdShelfError::Http` error reporting (removing misleading `InvalidPath("Failed to download valid image from ...")`), per-game client reuse, consecutive-failure capping (`MAX_CONSECUTIVE_SCREENSHOT_FAILURES = 3`), and sanitized `diagnostics::append_log` reporting instead of stderr spam.
- Added isolated local `TcpListener` and unit regression tests in `crates/coldshelf-core/src/accounts/epic.rs`, `crates/coldshelf-core/src/metadata/tests.rs`, and `src-tauri/src/commands/media.rs` (`screenshot_index_tests`).
- Bumped workspace version `0.64.1 -> 0.64.2` (`patch`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (11 script checks + 47 Vitest files / 316 tests), and `npm run build` passed. (An earlier concurrent `npm test` run hit a transient `recoverability.test.tsx:600` timing flake while `rustc` was saturating CPU; the clean run passed 316/316.)
  - Windows Rust CI: `cargo test --workspace -j 1` (`coldshelf-app` lib: 92 passed, 2 ignored; `ipc_contract`: 4 passed; `coldshelf-cli` `export_stl_cli`: 1 passed; `coldshelf-core` unit: 346 passed, 4 ignored; `restore_recovery`: 11 passed; `roundtrip`: 9 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: 90 passed; `ipc_contract`: 4 passed; `coldshelf-cli` `export_stl_cli`: 1 passed; `coldshelf-core` unit: 348 passed, 2 ignored; `restore_recovery`: 11 passed; `roundtrip`: 10 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.64.2`.

## 2026-12-12 — v0.65.0 Phase 2.21 Application Backup Lifecycle

- Added `CatalogRehearsalSummary` and `ColdShelfCatalog::rehearse_snapshot` in `crates/coldshelf-core/src/catalog/snapshot.rs` (re-exported via `catalog/mod.rs` and `lib.rs`) for read-only `PRAGMA integrity_check` and table row-count verification of catalog snapshots.
- Added `ScheduledBackupRetentionPolicy` (`enabled: false` by default, `maxCount >= 1` / `maxAgeDays >= 1` validation, cleared automatically when `scheduledBackupDir` is `None` or after application restore) in `src-tauri/src/state.rs`.
- Extended `src-tauri/src/application_backup.rs` and `src-tauri/src/application_restore.rs` with `BackupEncryptionState::Unencrypted`, `BackupPreview` metadata (`formatVersion`, `encryptionState`, `personalArtworkCount`), `BackupRecoveryRehearsal`, `estimate_application_data_bytes` / `required_backup_space_bytes` (`16 MiB` headroom), pre-write insufficient-space aborts in backup creation and pre-launch restore, isolated sandbox + optional empty non-overlapping disposable-folder recovery rehearsal (`rehearse_application_backup_cmd`), and `safety_backup` preservation on post-safety restore errors.
- Extended `src-tauri/src/scheduled_backup.rs` and `src-tauri/src/lib.rs` with strict `ColdShelf-<YYYYMMDDTHHMMSSZ>-<uuid>.coldshelf-backup` discovery (`list_scheduled_backups`), separated `scheduled-backup.json` (`lastPath`/`lastAt`) from `scheduled-backup-state.json` (`lastAttemptAt`, `lastError`, pruning metrics), pre-backup insufficient-space guards, opt-in `evaluate_retention` / `apply_retention` (preserving at least one verified recoverable backup and rescuing older verified backups when newer ones fail inspection), `preview_scheduled_backup_retention_cmd`, and expanded `ScheduledBackupStatus`.
- Synchronized `src-tauri/tests/ipc_contract.rs`, regenerated `src/types/generated/ipc-types.ts`, updated `src/types/ipc.ts`, `src/test/ipcMocks.ts`, and `src/App.tsx`, added `BackupScopeCard.tsx` and `BackupRehearsalPanel.tsx`, updated `ApplicationBackupSettings.tsx` and `ScheduledBackupSettings.tsx`, and added full translations across all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Documented `.coldshelf-backup` v1 layout, scope exclusions, retention safety invariants, and the **Optional Encryption & Safe Key Handling Evaluation** in `SPEC.md` (Section 11), `ARCHITECTURE.md` (Section 3.7 + IPC table), `README.md`, `MANUAL_TESTING.md` (Section 2.21), and `ROADMAP.md` (Phase 2.21 marked complete; real disposable-volume/host-tray checks tracked separately in `MANUAL_TESTING.md`).
- Bumped workspace version `0.64.2 -> 0.65.0` (`minor`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (11 script checks + 47 Vitest files / 319 tests, including `applicationBackup.test.tsx`, `scheduledBackup.test.tsx`, and `i18n.parity.test.ts`), and `npm run build` passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: 99 passed; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core`: 349 passed, 2 ignored; `restore_recovery`: 11 passed; `roundtrip`: 10 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed after all code and test edits.
  - Windows Rust: full `cargo test --workspace -j 1` (`coldshelf-app` lib: 101 passed, 2 ignored; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core`: 347 passed, 4 ignored; `restore_recovery`: 11 passed; `roundtrip`: 9 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed; after replacing a Windows-only test path in `snapshot.rs` and `application_backup_tests.rs` for Linux compatibility, targeted Windows tests (`catalog::snapshot`: 5 passed; `application_backup`: 6 passed; `scheduled_backup`: 7 passed; `application_restore`: 5 passed) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.65.0`.

## 2026-12-12 — v0.66.0 Phase 2.23 Independent Copies, Network Storage & Devices

- Added `STALE_VERIFICATION_DAYS` (`90`), `CopyStorageKind`, `CopyVerificationStatus`, `ArchiveLocationMetadata` (`remoteVerified: false`), `ArchiveCopiesSummary` (`remoteCopyVerified: false`), `find_archive_locations_on_volumes`, `classify_verification_status`, `is_network_or_virtual_path`, `detect_local_sync_provider` (Nextcloud/ownCloud, OneDrive env/path, Dropbox, Google Drive, iCloud Drive, Syncthing, Proton Drive, local marker files, and Windows NTFS cloud-filter attributes without hydration), `classify_archive_location`, `summarize_archive_copies`, explicit UNC write-target rejection in `assert_archive_target_with_volumes`, and isolated unit tests in `crates/coldshelf-core/src/storage/mod.rs` (re-exported via `crates/coldshelf-core/src/lib.rs`).
- Enriched `ArchiveCopyLocation`, `ArchiveCopySearchResult`, `RememberedArchiveLocation`, `remembered_locations`, and `scan_archive_copy_locations` (`find_archive_copies_cmd`, `list_remembered_archive_locations_cmd`) in `src-tauri/src/commands/restore.rs` to discover copies across both registered folders and connected eligible removable volumes, report per-copy verification freshness and local storage/sync class, and verify disconnected/stale/changed/sync/removable-copy behaviors in Rust unit tests.
- Registered new IPC types in `src-tauri/tests/ipc_contract.rs`, regenerated `src/types/generated/ipc-types.ts`, updated `findArchiveCopies` dev mock fallback in `src/types/ipc.ts`, updated `RecoverabilityOverview.tsx`, `RememberedArchiveLocations.tsx`, and `ArchiveFoldersSettings.tsx`, added translations across all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`), and expanded Vitest suites in `src/__tests__/rememberedLocations.test.tsx` and `src/__tests__/recoverability.test.tsx` (also replacing timing-sensitive `getByText` assertions with `findByText` in `recoverability.test.tsx`).
- Documented local-vs-remote verification boundaries and the dedicated **NAS / Network Storage & Cross-Device Workflow Evaluation** (filesystem semantics, interrupted transfer hazards, multi-device SQLite conflict prevention, trust boundaries, and v2 decision gates) in `SPEC.md` (Section 12), `ARCHITECTURE.md` (Section 3.5 + IPC table), `README.md`, `MANUAL_TESTING.md` (Section 2.23), and `ROADMAP.md` (Phase 2.23 marked complete; real removable-media and live NAS checks tracked separately in `MANUAL_TESTING.md`).
- Bumped workspace version `0.65.0 -> 0.66.0` (`minor`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (11 script checks + 47 Vitest files / 321 tests, including `rememberedLocations.test.tsx`, `recoverability.test.tsx`, and `i18n.parity.test.ts`), and `npm run build` passed.
  - Windows Rust (targeted `-j 4`): `coldshelf-core --lib storage` (7 passed), `coldshelf-app --lib commands::restore` (7 passed), and `ipc_contract` (4 passed) passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: 100 passed; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core`: 350 passed, 2 ignored; `restore_recovery`: 11 passed; `roundtrip`: 10 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed after all code and test edits.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.66.0`.


## 2026-12-12 — v0.67.0 Phase 2.22 Archive Health Dashboard

- Added `ColdShelfCatalog::last_archive_verification_fallback` in `crates/coldshelf-core/src/catalog/games.rs` (with normalized verbatim `\\?\` path matching for disconnected drives) and a unit test in `crates/coldshelf-core/src/catalog/tests.rs`.
- Added opt-in `PeriodicVerificationPolicy` (`enabled: false`, `intervalDays: 30` [`1..=365`], `maxArchivesPerRun: 3` [`1..=50`], `includeParityScan: false`), `periodic_verification_running`, and `periodic_verification_error` to `src-tauri/src/state.rs` (plus legacy deserialization and validation tests and updates across `commands/restore.rs` and `commands/saves.rs`), and cleared `periodic_verification.enabled = false` in `application_backup.rs` and `application_restore.rs` (verified in `application_restore_tests.rs`).
- Added `src-tauri/src/periodic_verification.rs` (`ArchivePeriodicOutcome`, `PeriodicVerificationEntry`, `PeriodicVerificationStatus`, durable `periodic-verification-state.json`, `periodic-verification.lock`, bounded `run_periodic_verification_pass` prioritizing never-verified/oldest archives with active-job deferral, background worker `spawn`, and `get_periodic_verification_status_cmd` / `run_periodic_verification_now_cmd` wired into `src-tauri/src/lib.rs`) and `src-tauri/src/periodic_verification_tests.rs` (disconnected media, incomplete multi-volume sets, payload verification failures, repairable damage -> `repair_shelf_volume` -> healthy, unrepairable damage, byte-for-byte unrelated-archive immutability, opt-in default, `max_archives_per_run` rotation, and active-job deferral).
- Registered new IPC types in `src-tauri/tests/ipc_contract.rs`, regenerated `src/types/generated/ipc-types.ts`, added `IPC_EVENTS.PERIODIC_VERIFICATION_STATUS`, `getPeriodicVerificationStatus`, and `runPeriodicVerificationNow` in `src/types/ipc.ts`, updated `App.tsx`, `src/test/ipcMocks.ts`, and test fixtures.
- Enhanced `src/components/ArchiveHealthDashboard.tsx` (summary counts, filter pills, explicit health badges never treating unverified archives as healthy, on-demand `verifyArchive` payload verification, confirmed per-volume `repairShelfVolume` in-place repair + post-repair `scanShelfHealth` re-scan, and optional periodic verification status strip), added `src/components/settings/PeriodicVerificationSettings.tsx` inside `SettingsView.tsx` (resource/media expectations, explicit opt-in confirmation, live event updates, manual batch run), updated all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`), and added tests in `src/__tests__/archiveHealthDashboard.test.tsx` and `src/__tests__/periodicVerification.test.tsx`.
- Documented health states and periodic verification constraints in `SPEC.md` (Section 13), `ARCHITECTURE.md` (Section 3.8 + IPC/event tables), `README.md`, `MANUAL_TESTING.md` (Section 2.22), and `ROADMAP.md`.
- Bumped workspace version `0.66.0 -> 0.67.0` (`minor`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (11 script checks + 48 Vitest files / 329 tests, including `archiveHealthDashboard.test.tsx`, `periodicVerification.test.tsx`, and `i18n.parity.test.ts`), and `npm run build` passed.
  - Windows Rust (targeted `-j 4`): `coldshelf-core --lib catalog::tests` (14 passed), `coldshelf-app --lib periodic_verification` (5 passed), `state::tests` (4 passed), `application_restore` (5 passed), and `ipc_contract` (4 passed) passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: 105 passed; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core`: 351 passed, 2 ignored; `restore_recovery`: 11 passed; `roundtrip`: 10 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed after all code and test edits.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.67.0`.

## 2026-12-12 — v0.67.1 Epic Restore Test Listener Race Fix

- Fixed a flaky `coldshelf://job-finished` listener race condition in `src/__tests__/studio.and.restore.test.tsx` (`"renders Epic launch button and elevation recovery action for post-restore registration"`): removed the test-local shadowed `eventHandlers` map and no-op `mockListen` override, guarded the file-level `mockListen` unlistener so stale cleanups only delete their own callback, assigned distinct sequential restore job IDs (`restore-epic-1`, `restore-epic-2`), and waited for the second `start_restore_job` invocation plus fresh `coldshelf://job-finished` registration before dispatching the second completion event.
- Bumped workspace version `0.67.0 -> 0.67.1` (`patch`).
- Validation:
  - `npx vitest run src/__tests__/studio.and.restore.test.tsx`: 23 passed.
  - `node scripts/ci-local.mjs --changed-only`: all 7 stages passed (`Frontend typecheck`, `Frontend test` [11 script tests + 48 Vitest files / 329 tests], `Frontend build`, Windows `cargo test --workspace -j 1` & `cargo clippy --workspace --all-targets -- -D warnings` [0 warnings], and Linux Docker `cargo test --workspace -j 1` & `cargo clippy --workspace --all-targets -- -D warnings` [0 warnings]).
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.67.1`.


## 2026-12-12 — v0.68.0 Phase 2.24 Emulator Profiles & Game Discovery

- Added `crates/coldshelf-core/src/emulators/` (`presets.rs`, `mod.rs`, `scanner.rs`, `launch.rs`, `tests.rs`) implementing 10 built-in emulator presets (`Dolphin`, `PCSX2`, `DuckStation`, `PPSSPP`, `RPCS3`, `Cemu`, Windows-only `Xenia`, `xemu`, `RetroArch`, `Custom`) with explicit OS support boundaries, user-firmware flags, `EmulatorProfile` & `EmulatorGameLaunchOverride` validation, separate ROM/game folder discovery (`follow_links(false)`, bounded depth `<= 4`, skipped `bios`/`firmware`/`saves`/`shader_cache`/bundled-emulator subdirectories, `.m3u` & `.cue` multi-disc/track deduplication, unpacked `RPCS3`/`Cemu`/`Xenia` folder games, ROM title cleaning, and read-only `preview_emulator_profile_scan`), and shell-free argument-vector launch resolution (`resolve_emulator_launch`, `build_emulator_command`, `spawn_emulator_launch`).
- Integrated `ScanConfig::emulator_profiles` into `crates/coldshelf-core/src/stores/mod.rs` while preserving existing `stores::discovery::classifier` emulator-bundled game discovery; guarded single-file ROMs against whole-folder archival via `GameEntry::is_archivable()` and `archival_blocked_reason = "single_file_rom"` on `UnifiedGameEntry::emulator_game`.
- Added SQLite `emulator_game_configs` persistence in `crates/coldshelf-core/src/catalog/{mod.rs,emulators_repo.rs,games.rs}` and registered `"emulator_game_configs"` in `crates/coldshelf-core/src/catalog/snapshot.rs` so application backups/rehearsals validate cleanly.
- Wired `AppSettings::emulator_profiles` + `validate_emulator_profiles` in `src-tauri/src/state.rs`, added `src-tauri/src/commands/emulators.rs` (`list_emulator_presets_cmd`, `preview_emulator_profile_scan_cmd`, `pick_emulator_executable_cmd`, `pick_emulator_core_cmd`, `pick_emulator_rom_file_cmd`, `get_emulator_game_config_cmd`, `save_emulator_game_config_cmd`, `clear_emulator_game_config_cmd`, `preview_emulator_launch_cmd`), attached `EmulatorGameInfo` in `src-tauri/src/commands/library.rs`, routed `StoreHandoff::EmulatorLaunch` safely in `src-tauri/src/commands/launcher.rs` without altering bundled/manual game launch behavior, registered types in `src-tauri/tests/ipc_contract.rs`, and regenerated `src/types/generated/ipc-types.ts`.
- Built `src/components/settings/EmulatorProfilesSettings.tsx` (in `SettingsView.tsx`) with explicit legal-use & non-distribution notices, OS-compatibility warnings, firmware notes, ROM folder management, and scan previews, plus `src/components/EmulatorLaunchConfigPanel.tsx` and `GameDetailModal.tsx` / `LibraryHeroBanner.tsx` / `consoleStoreAction.ts` integration (revealing single-file ROMs in folder instead of executing them, `single_file_rom` archival guard, and per-game launch command preview/override) across all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- Added UI tests in `src/__tests__/emulatorProfiles.test.tsx`, fixed an async assertion race in `src/__tests__/scheduledBackup.test.tsx` (`findByText` for async status output), and updated `SPEC.md` (Section 14), `ARCHITECTURE.md` (v1.9), `README.md`, `MANUAL_TESTING.md` (Section 2.24), and `ROADMAP.md` (Phase 2.24 `[x]`).
- Bumped workspace version `0.67.1 -> 0.68.0` (`minor`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (11 script tests + 49 Vitest files / 331 tests, including `emulatorProfiles.test.tsx` and `i18n.parity.test.ts`), `npm run build` (`vite build`), and zero-mock check in `dist/assets/*.js` passed.
  - Windows Rust: `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) and `cargo test --workspace -j 1` (`coldshelf-app` lib: 109 passed, 2 ignored; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core` lib: 359 passed, 4 ignored; `restore_recovery`: 11 passed; `roundtrip`: 9 passed; `save_backups`: 7 passed) passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: 107 passed; `ipc_contract`: 4 passed; `export_stl_cli`: 1 passed; `coldshelf-core` lib: 362 passed, 2 ignored — including `unix_spawn_delivers_exact_literal_argv_without_shell_expansion`; `restore_recovery`: 11 passed; `roundtrip`: 10 passed; `save_backups`: 7 passed) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (4 passed) verified on `0.68.0`.


## 2026-12-12 — v0.69.0 Phase 2.25 Advanced Game Actions & Activity

- Added `crates/coldshelf-core/src/game_actions/` (`mod.rs`, `tests.rs`, re-exported via `crates/coldshelf-core/src/lib.rs`) implementing `GameLaunchAction`, `ResolvedGameLaunchAction`, `GameActionLaunchResult`, `validate_game_launch_action`, `resolve_game_launch_action`, `build_game_action_command`, and `spawn_game_launch_action` (`MAX_GAME_LAUNCH_ACTIONS = 16`, `MAX_ACTION_ARGS = 32`, `MAX_ACTION_ARG_LEN = 1024`, NUL/newline rejection, `..` traversal rejection, `{install_dir}` expansion without shell splitting, Windows `.exe`/`.com`-only enforcement, Unix execute-bit validation, and direct `std::process::Command` execution with explicit failure reporting).
- Added SQLite `game_launch_actions` CRUD in `crates/coldshelf-core/src/catalog/game_actions_repo.rs` and `ProcessTrackingMode` (`Automatic`, `DirectOnly`, `LauncherToChild`), `LocalActivityTrackingConfig`, `LocalActivityTrackingStatus`, validation, legacy `local_activity_executables` fallback & bidirectional sync, and `local_activity_configs` CRUD in `crates/coldshelf-core/src/catalog/activity.rs`; created both tables in `catalog/mod.rs` and allowlisted them in `catalog/snapshot.rs` (`snapshot_personal_artwork_references` + snapshot rehearsal test).
- Upgraded `src-tauri/src/activity_tracking.rs` with `TrackingRegistry`, `associate_processes_with_registry`, `promoted_children` orphan continuation keyed by `(Pid, start_time, executable)`, uncounted bootstrap `LauncherToChild` propagation (including multi-hop launcher chains while excluding the launcher's own idle runtime), `DirectOnly` child suppression, multi-executable `1x` elapsed deduplication, per-game `ignored_executables`, and safe `allow_external_children` filtering OS shells (`cmd`, `powershell`, `pwsh`, `sh`, `bash`, etc.) and store clients; added `get_activity_tracking_config_cmd`, `save_activity_tracking_config_cmd`, `clear_activity_tracking_config_cmd`, and `pick_activity_relative_executable_cmd`.
- Added `src-tauri/src/commands/game_actions.rs` (7 IPC commands: `list_game_launch_actions_cmd`, `save_game_launch_action_cmd`, `delete_game_launch_action_cmd`, `preview_game_launch_action_cmd`, `run_game_launch_action_cmd`, `pick_game_action_executable_cmd`, `pick_game_action_working_dir_cmd`), registered all 11 Phase 2.25 commands in `src-tauri/src/lib.rs`, synced `src-tauri/tests/ipc_contract.rs`, regenerated `src/types/generated/ipc-types.ts`, and added IPC wrappers/dev mocks in `src/types/ipc.ts` and `src/test/ipcMocks.ts`.
- Built `src/components/GameLaunchActionsPanel.tsx` (collapsible panel in `GameDetailModal.tsx` alongside existing store/manual/emulator handoffs, plus compact quick-launch bar in `ConsoleGameSheet.tsx`), expanded `src/components/LocalActivity.tsx` (clear store-separation & non-inferred gap disclosures plus collapsible Advanced process tracking controls), added translations across all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`), and added UI tests in `src/__tests__/gameActionsAndActivity.test.tsx`.
- Updated `SPEC.md` (Section 15), `ARCHITECTURE.md` (v2.0), `README.md`, `MANUAL_TESTING.md` (Section 2.25), and `ROADMAP.md` (Phase 2.25 `[x]`).
- Bumped workspace version `0.68.0 -> 0.69.0` (`minor`).
- Validation:
  - Frontend: `npm run typecheck`, `npm test` (`11` script tests + `50` Vitest files / `333` tests, including `gameActionsAndActivity.test.tsx`, `gameLauncher.test.tsx`, `localActivity.test.tsx`, `activitySetup.test.tsx`, and `i18n.parity.test.ts` across all 10 locales), `npm run build` (`vite build`), and zero mock leakage check in `dist/assets/*.js` passed.
  - Windows Rust: `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) and `cargo test --workspace -j 1` (`coldshelf-app` lib: `111 passed, 2 ignored`; `ipc_contract`: `4 passed`; `coldshelf-cli` `export_stl_cli`: `1 passed`; `coldshelf-core` lib: `366 passed, 4 ignored`; `restore_recovery`: `11 passed`; `roundtrip`: `9 passed`; `save_backups`: `7 passed`) passed.
  - Linux Docker CI (`docker compose run --rm dev`): `cargo test --workspace -j 1` (`coldshelf-app` lib: `109 passed`; `ipc_contract`: `4 passed`; `coldshelf-cli` `export_stl_cli`: `1 passed`; `coldshelf-core` lib: `369 passed, 2 ignored` — including `unix_executes_real_binary_with_metacharacter_args_and_rejects_non_executable`; `restore_recovery`: `11 passed`; `roundtrip`: `10 passed`; `save_backups`: `7 passed`) and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings) passed.
  - Post-bump `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` verified on `0.69.0`.

---

## 2026-12-12 — v0.70.0 Phase 2.26 Metadata & Library Management

- Completed the interrupted Phase 2.26 implementation while preserving the pre-existing Phase 2.24/2.25 worktree changes.
- Added optional personal platform label, edition and 1–5 rating to per-copy data, validation, history, desktop/console editing and bulk previews. Empty labels and a bulk rating of `0` explicitly clear selected values without changing other fields.
- Added platform/edition/rating/missing-information filters and quoted `#platform:`, `#edition:`, `#rating:` and `#missing:` search tokens. Combined personal constraints match the same copy; conflicting values are not silently merged. Missing-information checks include merged metadata and unambiguous personal cover/description/rating.
- Completed saved field-level source preferences for description, developer/publisher, year, genres and artwork, with automatic/native/provider/disabled selection and preservation enabled by default. Fixed native and artwork-only enrichment paths bypassing text policy, preserved existing metadata in forced-refresh targets, and propagated single-game catalog errors. Explicit unavailable sources do not substitute another provider; enrichment and cache clearing retain personal values and Fix Match identities.
- Added the new interface strings across all 10 supported locales. Updated `README.md`, `SPEC.md` (Section 16), `ARCHITECTURE.md` and the completed Phase 2.26 checklist in `ROADMAP.md`. Updated the existing local, git-ignored `MANUAL_TESTING.md` with live-provider and desktop/console checks.
- Applied one minor version bump: `npm run version:minor` succeeded (`0.69.0 -> 0.70.0`).
- Validation:
  - `npm run typecheck`: passed before and after the bump.
  - `npm test`: passed (11 script tests; 50 Vitest files / 336 tests), including source-settings save errors, personal-field save/bulk clear, conflicting-copy filters, missing information and 10-locale parity.
  - `npm run build`: passed; Vite reported its large-chunk advisory. jsdom test warnings about unimplemented scroll/canvas methods did not fail tests.
  - `cargo test --workspace -j 4`: passed on Windows (`coldshelf-app`: 111 passed, 2 ignored; `ipc_contract`: 4 passed; CLI STL integration: 1 passed; `coldshelf-core`: 371 passed, 4 ignored; restore recovery: 11 passed; roundtrip: 9 passed; save backups: 7 passed).
  - After adding the forced-refresh regression, `cargo test -p coldshelf-app commands::library::tests -j 4`: passed (5 tests). `cargo clippy --workspace --all-targets -j 4 -- -D warnings`: passed.
  - Post-bump `cargo test -p coldshelf-app --test ipc_contract -j 4`: passed (4 tests); shared JSON/Rust manifest and lockfile versions verified as `0.70.0`.
  - `git -c core.whitespace=-blank-at-eol diff --check`: passed (Markdown hard-break spaces excluded); no workflow changes.
- Not run for this update: Linux Docker/desktop, real metadata-provider compatibility and physical controller checks. Automated fixture evidence does not certify live provider availability.

## 2026-12-12 — v0.70.0 Phase 2.27 Playnite Interoperability & Ecosystem Assessment

- Completed the Phase 2.27 assessment for Playnite library interoperability without implementing import, theme, plugin or external-launcher bridge behavior.
- Documented candidate portable fields (title/store identity, platform, emulator/ROM relationships, launch metadata, user-owned tags/notes/status and local artwork), re-resolved machine-local paths, unsupported/internal fields (`.dll` plugins, scripts, themes, database IDs, dynamic expressions, account tokens and plugin schemas), and per-copy conflict rules.
- Recorded the security decision to reject Playnite plugin/theme/script execution and arbitrary extension permissions, keep ecosystem compatibility demand under review, preserve existing metadata/personal/`Fix Match` invariants, and leave the Phase 3 Playnite / Decky Loader bridge unauthorized.
- Updated `ROADMAP.md`, `SPEC.md` (Section 17), `ARCHITECTURE.md`, `README.md`, and `MANUAL_TESTING.md` (Section 2.27). No application code or archive format changed.

## 2026-12-12 — v0.70.2 Windows Periodic Verification Path Fix

- Investigated GitHub Actions run 48965082340: the Windows workspace test failed in the disconnected-media and periodic-rotation tests; the Linux and frontend jobs passed.
- Fixed verification-history lookup to resolve Windows local path aliases through the nearest existing ancestor, retain UNC path identity, and select the newest matching verification across equivalent path representations. This preserves archive-ID and location isolation and allows missing archive paths to retain their prior verification timestamp.
- Added Windows junction regression coverage for available and disconnected archives, multiple history timestamps, and unrelated paths/IDs; added UNC path matching and isolation coverage.
- Validation: `cargo test --workspace -j 1`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo build --workspace` passed on Windows. The five `periodic_verification::tests` also passed with a junction-aliased temporary directory. `docker compose run --rm --no-deps dev cargo test -p coldshelf-core --lib verification_history_fallback -j 1` passed on Linux (2 tests).
- Applied `npm run version:patch`: `0.70.1 -> 0.70.2`. The GitHub Actions workflow was not rerun; these are local validation results.

## 2026-12-13 — v0.70.3 Manual Game Persistence Fix (Phase 2.24–2.28 Manual QA)

- During the Phase 2.24–2.28 manual pass, a manual folder game added through `add_manual_game` disappeared after later Settings saves (emulator profiles, metadata policy): the frontend's stale settings snapshot overwrote the backend-owned `manualGames` list with an empty list.
- `save_settings` now persists through `AppState::persist_frontend_settings`, which keeps the backend's current `manual_games` under the same settings lock (mirroring the existing linked-account preservation). Internal callers such as `add_manual_game` and restore keep using `persist_settings`.
- Added regression test `frontend_settings_save_keeps_backend_added_manual_games`.
- Validation: `cargo test --lib state::tests` (src-tauri) passed (6 tests); `cargo clippy -p coldshelf-app --all-targets -- -D warnings` passed. Manually verified with `npm run tauri dev`: re-added manual game survived a metadata-settings save.
- Applied `npm run version:patch`: `0.70.2 -> 0.70.3`.

## 2026-12-12 — v0.71.0 Phase 2.28 Performance, Accessibility & Device Validation Adaptation

- Added isolated `coldshelf benchmark` CLI command (`crates/coldshelf-cli/src/commands/benchmark.rs`, wired in `commands/mod.rs` and `main.rs`, with `sysinfo`, `chrono`, `serde`, and `tempfile` in `crates/coldshelf-cli/Cargo.toml`) and integration test `crates/coldshelf-cli/tests/benchmark_cli.rs` to seed synthetic 9-store libraries inside `tempfile::tempdir()` and report cold/warm catalog load, exact/fuzzy deduplication latency, and process RSS without touching user data.
- Hardened Linux and SteamOS/Steam Deck removable-storage classification in `crates/coldshelf-core/src/storage/{mod.rs,linux.rs}`: added `unescape_linux_proc_mount`, `is_linux_system_mount`, `classify_linux_fs_drive_type`, and `apply_linux_mount_safety` (blocking `/`, `/home`, `/var`, `/run/steamos/*`, `/boot`, `/efi`, `/esp`, network mounts like `cifs`/`smb3`/`nfs4`/`sshfs`, and RAM/optical mounts while preserving Steam Deck microSD `/run/media/mmcblk0p1` and `/run/media/deck/SDCARD` as `EligibleRemovable`), verified by `linux_and_steamos_mount_safety_protects_system_mounts_and_allows_microsd`.
- Improved frontend large-library performance: added `useDeferredValue(search)` in `LibraryView.tsx` and `ConsoleGamesView.tsx`, fixed `group` forwarding in `ConsoleGamesView` `matchesLibraryGameFilters`, added `60 + 48` progressive windowing (`IntersectionObserver` + Load More button) in `ConsoleGamesView.tsx`, and memoized `preparedGroups` + `80 + 80` windowing in `BulkPersonalEditor.tsx`.
- Implemented reusable `src/hooks/useFocusTrap.ts` (`Tab`/`Shift+Tab` trapping + focus restoration on close) across `App.tsx`, `GameDetailModal.tsx`, `FixMetadataModal.tsx`, `BulkPersonalEditor.tsx`, `MediaRitualOverlay.tsx`, `ConsoleShell.tsx`, `ConsoleGameSheet.tsx`, `ConsoleQuickDrawer.tsx`, and `ConsoleKeyboardModal.tsx`. Added skip-to-main links and polite `aria-live="polite"` section announcements in `App.tsx` and `ConsoleShell.tsx`, accessible names and `aria-pressed` states in `TopConsoleBar.tsx` and `LibraryFilterBar.tsx`, generic `textPlaceholder` in `ConsoleKeyboardModal.tsx`, expanded `prefers-reduced-motion` and `overflow-x: clip` in `src/index.css`, high-DPI/narrow-viewport layout adjustments, Steam Deck/Nintendo recognition plus `hasNonStandardMapping`/`controllerLabel` diagnostics in `src/utils/gamepadEngine.ts` and `ConsoleSettingsView.tsx`, and 100% key/placeholder parity across all 10 locales.
- Added `src/__tests__/accessibilityAndDeviceValidation.test.tsx` (6 tests) and expanded `src/__tests__/libraryPerformance.test.ts` (4 tests).
- Updated `README.md`, `ROADMAP.md` (keeping Phase 2.28 physical-device checkboxes open), and `MANUAL_TESTING.md`.
- Validation:
  - `npm run typecheck`: passed.
  - `npm test`: passed (`11` script checks + `51` Vitest files / `344` tests, including `accessibilityAndDeviceValidation.test.tsx`, `libraryPerformance.test.ts`, and `i18n.parity.test.ts`).
  - `npm run build`: passed (`tsc --noEmit && vite build`).
  - `cargo test --workspace -j 1`: passed on Windows (`coldshelf-app` lib: `113 passed, 2 ignored`; `ipc_contract`: `4 passed`; `coldshelf-cli` `benchmark_cli`: `1 passed`; `export_stl_cli`: `1 passed`; `coldshelf-core` lib: `374 passed, 4 ignored`; `restore_recovery`: `11 passed`; `roundtrip`: `9 passed`; `save_backups`: `7 passed`).
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed (0 warnings).
  - Isolated `--release` benchmark (`cargo run --release -p coldshelf-cli -- benchmark --sizes 100,500,2500 --json` on Windows 11, AMD Ryzen 5 5600X, 12 logical cores, ~31.9 GiB RAM):
    - `100` games (`95` groups): seed `16.44 ms`, cold `2.32 ms`, warm `0.39 ms`, dedup exact `0.84 ms`, dedup fuzzy `0.71 ms`, RSS `20,688,896 B`.
    - `500` games (`475` groups): seed `27.44 ms`, cold `3.76 ms`, warm `1.60 ms`, dedup exact `3.68 ms`, dedup fuzzy `3.51 ms`, RSS `27,525,120 B`.
    - `2,500` games (`2,375` groups): seed `93.10 ms`, cold `10.04 ms`, warm `7.70 ms`, dedup exact `16.75 ms`, dedup fuzzy `18.72 ms`, RSS `70,057,984 B`.
- Applied `npm run version:minor`: `0.70.3 -> 0.71.0`.
- Post-bump verification on `0.71.0`: `npm run typecheck` and `cargo test -p coldshelf-app --test ipc_contract -j 4` (`4 passed`) passed.
- Not run: Linux Docker (`docker-unavailable` on host), low-end physical hardware benchmarks, live screen-reader audio verification, physical gamepad button/hot-plug checks, physical removable-media roundtrip, and real Steam Deck hardware workflows.

## 2026-12-12 — v0.72.0 Phase 2.29 Theme & UI System

- Researched Playnite's theme architecture and 12 open-source themes (repository, license, Theme API, asset/extension dependencies, maintenance status) for inspiration only; documented in the new `THEMING.md` together with the concept-vs-asset separation, theme contract v1, `coldshelf-theme` file format, threat model and deferred items. No Playnite code or asset was imported.
- Added `crates/coldshelf-core/src/themes.rs` (data-only contract: 8 color tokens, density/radius/UI scale/text scale/motion/accent selections, WCAG contrast + surface luminance validation, 64 KiB strict `deny_unknown_fields` parsing, SHA-256 canonical integrity, custom id assignment, max 16 custom themes) and `src-tauri/src/commands/themes.rs` (`pick_theme_import_cmd` preview, `export_theme_cmd`). `AppSettings.appearance` (desktop + console selections, `consoleFollowsDesktop`, custom themes) uses a lenient deserializer so a damaged block cannot reset other settings, and `save_settings` validates it. Regenerated `src/types/generated/ipc-types.ts`.
- Added frontend theme engine `src/theme/` (`colors.ts`, `presets.ts` with Obsidian/Midnight/Emerald/Crimson/High Contrast, `applyTheme.ts`, `appearanceState.ts`). Themes drive Tailwind v4 `--color-amber-*`/`--color-zinc-*` scales and new `--surface-*`, `--text-*`, `--focus-ring`, `--console-*` variables plus `data-density`/`data-radius`/`data-ui-scale`/`data-motion` rules in `src/index.css`; Obsidian sets no inline variables and stays visually unchanged. Tokenized the base surface/text hex classes across components to CSS variables.
- Added `AppearanceSettings` (Settings → General: presets, accents, density, radius, interface size, text size, motion, separate console theme, import preview with contrast ratios, export, reset, delete) and controller-friendly `ConsoleThemeSection` (theme, interface size and text size) in Console Settings; `App.tsx` applies the active desktop/console selection. Added the `appearance` i18n block to all 10 locales.
- Added a text-only size setting (`ThemeTextScale` / `textScale`: small ×0.9, default, large ×1.125, extra large ×1.25) separate from interface size, using system fonts only. `applyTheme.ts` sets `data-text-scale`, `src/index.css` maps it to `--cs-text-scale`, and the build-time PostCSS plugin `src/theme/textScalePostcss.ts` (registered in `vite.config.ts`) rewrites absolute `font-size` declarations (Tailwind `text-*` and arbitrary `text-[Npx]` utilities) to `calc(<size> * var(--cs-text-scale, 1))`, leaving relative sizes untouched so scaling never compounds and the default rendering stays identical.
- Added tests: Rust theme contract/command/settings tests (including lenient `textScale` parsing), `src/__tests__/themeEngine.test.ts` (8), `src/__tests__/appearanceSettings.test.tsx` (3) and `src/__tests__/textScalePostcss.test.ts` (2). Updated `README.md`, `ARCHITECTURE.md`, `SPEC.md` (§18), `ROADMAP.md` (Phase 2.29 checked) and local `MANUAL_TESTING.md`.
- Validation:
  - `npm run typecheck`: passed.
  - `npm test`: passed (script checks + `54` Vitest files / `357` tests, including i18n parity).
  - `npm run build`: passed; compiled CSS uses `var(--color-amber-500)`, `calc(var(--spacing)*…)`, `--radius-*` and `color-mix` for tokenized opacity classes, and all 16 absolute `font-size` declarations are wrapped in `var(--cs-text-scale, 1)` (no unscaled `px`/`rem` font sizes remain).
  - `cargo test --workspace`: passed (`coldshelf-app` lib `118 passed, 2 ignored`; `ipc_contract` `4 passed`; `coldshelf-core` lib `386 passed, 4 ignored`; CLI and integration suites passed).
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- Applied `npm run version:minor`: `0.71.0 -> 0.72.0`.
- Post-bump verification: regenerated IPC bindings with trailing whitespace removed, then confirmed `cargo test -p coldshelf-app --test ipc_contract` (4 passed) and `git diff --check` passed.
- Not run: visual inspection of non-default themes and text sizes in the desktop app, screen-reader and physical gamepad checks of the new controls, and real file-picker import/export in Tauri.


## 2026-12-12 — v0.72.1 Settings About Card Layout Adjustment

- Moved `<AboutSettings appInfo={appInfo} />` in `src/components/settings/SettingsView.tsx` from the bottom of the left General Settings column to the bottom of the right General Settings column (below `<GeneralSettings />`).
- Validation: `npm run typecheck` passed; `npx vitest run src/__tests__/generalSettings.test.tsx src/__tests__/metadataCache.test.tsx` passed (2 test files, 8 tests).
- Applied `npm run version:patch`: `0.72.0 -> 0.72.1`.

## 2026-12-27 — v0.73.0 Settings Menu Complete Redesign (Desktop & Console)

- Replaced the uncategorized 2-column desktop Settings layout (`SettingsView`) with a sticky left sidebar, instant localized search across all 10 languages, and 8 clearly separated categories grouped into 3 sections (**Application**: General, Appearance & Input; **Games & Stores**: Library & Metadata, Store Accounts, Emulators; **Data & System**: Folders & Paths, Backups & Integrity, About & Diagnostics). Added dynamic badges for connected store accounts, emulator profiles, and active backup/verification status.
- Added shared theme-tokenized, RTL-safe components (`src/components/settings/SettingsPrimitives.tsx`), category/search registry (`settingsCategories.ts`), dedicated instant-save `ExperienceSettings.tsx` (ambient lighting, audio, haptics, controller glyphs), and `LibrarySettings.tsx` (view mode, spotlight rotation, duplicate hider, store priority, Xbox Game Pass toggle, metadata cache actions).
- Streamlined `GeneralSettings.tsx` (language, interface/startup with embedded `AutostartSettings`, activity tracking), moved `MetadataSettings` from `AccountsSettings` into **Library & Metadata**, and focused `StorePathsSettings.tsx` exclusively on application directories (with folder browse buttons for all 3 directories) and a 2-column custom store roots grid with dirty-state indicator and Discard/Save footer.
- Reorganized `ConsoleSettingsView.tsx` into 4 controller-friendly categories (**Display & Input** default with Desktop Mode return banner and controller status, **Theme & Scale**, **System & Language**, **Storage & Backups**), replaced remaining hardcoded dark hex backgrounds with CSS theme tokens, and harmonized card headings (`h1 -> h2 -> h3`).
- Updated `src/App.tsx` (`settingsTab: SettingsCategoryId`), `src/components/settings/index.ts`, `ARCHITECTURE.md`, and all 10 locale files (`en`, `tr`, `es`, `fr`, `de`, `pt`, `zh`, `ru`, `ja`, `ar`) with 100% key/placeholder parity (2,085 leaf keys).
- Added `src/__tests__/settingsRedesign.test.tsx` (5 tests) and updated `generalSettings.test.tsx`, `app.userflow.test.tsx`, `stability.and.fixmatch.test.tsx`, `metadataCache.test.tsx`, and `shelf.and.background.test.tsx`.
- Validation:
  - `npm.cmd ci`: passed (`165` packages).
  - `npm.cmd run typecheck`: passed.
  - `npm.cmd run build`: passed (`tsc --noEmit && vite build`).
  - `npm.cmd test`: 11/11 Node script checks passed; initial Vitest run had 53/55 files passing (359/362 tests). Targeted re-run of `i18n.parity.test.ts`, `generalSettings.test.tsx`, `appearanceSettings.test.tsx`, `metadataCache.test.tsx`, `shelf.and.background.test.tsx`, and fixed `settingsRedesign.test.tsx` passed (all updated/new settings tests green). Remaining failure is the pre-existing clock-dependent assertion in `src/__tests__/accountSyncReliability.test.tsx:362` (hardcoded `2026-12-11T12:00:00Z` evaluates as `stale` against current date `2026-12-27`, >7 days old).
- Applied `npm.cmd run version:minor`: `0.72.1 -> 0.73.0`.
- Not run: visual inspection in the live Tauri desktop window, screen-reader/physical gamepad checks, and Rust backend tests (no Rust files changed).

## 2026-12-27 — v0.73.1 About Settings Redesign & Container-Query Responsiveness

- Redesigned `src/components/settings/AboutSettings.tsx` into a spacious 3-part layout: Identity & Build Specs card (`Disc3` emblem, attribution, version badge, and 4 container-responsive build spec tiles for App Version, Core Engine, Archive Spec, and Platform), Software Updates card (with package type badge and update check button), and a 2-column Diagnostics & Logs / Project & Attribution grid.
- Replaced viewport breakpoints (`sm:`, `md:`, `lg:`) across the Settings content pane and sub-components with Tailwind CSS v4 container queries (`@container`, `@md:`, `@lg:`, `@xl:`, `@2xl:`, `@3xl:`, `@4xl:`): `SettingsView.tsx` (also removed the `max-w-4xl` clamp and fixed null-safe `.trim()` on default directory paths), `SettingsPrimitives.tsx`, `AccountsSettings.tsx`, `AppearanceSettings.tsx`, `MetadataSettings.tsx`, `StorePathsSettings.tsx`, `EmulatorProfilesSettings.tsx`, `PeriodicVerificationSettings.tsx`, `ScheduledBackupSettings.tsx`, `BackupScopeCard.tsx`, `BackupRehearsalPanel.tsx`, and `ConsoleSettingsView.tsx` (also widened to `max-w-5xl`).
- Added the `views.settings.about` translation block across all 10 locales (`en`, `tr`, `es`, `fr`, `de`, `pt`, `zh`, `ru`, `ja`, `ar`) with 100% key and placeholder parity.
- Expanded `src/__tests__/settingsRedesign.test.tsx` to cover the new About tiles/cards and `@container` content pane without `max-w-4xl`.
- Validation:
  - `npm.cmd run typecheck`: passed.
  - `npm.cmd run build`: passed (`tsc --noEmit && vite build`); verified `dist/assets/index-CgA0666E.css` emits `container-type:inline-size` and `@container (min-width:28rem|32rem|36rem|42rem|48rem|56rem)`.
  - Targeted Vitest suites (`i18n.parity.test.ts`, `generalSettings.test.tsx`, `appearanceSettings.test.tsx`, `metadataCache.test.tsx`, `settingsRedesign.test.tsx`, `shelf.and.background.test.tsx`, `app.userflow.test.tsx`, `stability.and.fixmatch.test.tsx`, `accessibilityAndDeviceValidation.test.tsx`): 9/9 files passed (`53/53` tests), plus re-run of `accessibilityAndDeviceValidation.test.tsx` and `settingsRedesign.test.tsx` after the null-safe `.trim()` fix (`11/11` passed with no `TypeError`).
  - Prior Rust workspace run on `0.73.0` (`rustc 1.101.0`, MSVC x64): `cargo test --workspace --offline` passed (`537 passed, 0 failed, 6 ignored`); `cargo clippy --workspace --all-targets --offline -- -D warnings` reported 9 pre-existing `clippy::needless_borrows_for_generic_args` warnings in `crates/coldshelf-core/src/accounts/ubisoft.rs` and `crates/coldshelf-core/src/archive/mod.rs` (untouched in this request).
- Applied `npm.cmd run version:patch`: `0.73.0 -> 0.73.1`.
- Not run: visual inspection in the live Tauri desktop window, screen-reader/gamepad checks, and full `npm.cmd test` (pre-existing clock-dependent failure in `accountSyncReliability.test.tsx`).

## 2026-12-28 — v0.74.0 Store Activity Failure Diagnostics, Stale Cache & Expiry Flagging
- Store activity (achievements/playtime/last played) failures are now classified (`ActivityErrorKind`: `session_expired`, `network`, `data_unreadable`, `unknown`) in the new `crates/coldshelf-core/src/accounts/activity_cache.rs`; `StoreGameActivity` gained `errorKind` and `staleSince`, and a whole-request failure is returned as an activity carrying the error instead of a bare rejection.
- The last successful activity result per store/game is cached under `<cache_dir>/store_activity/` and shown (marked with its save date) when a live fetch fails; the cache is cleared for a store on sign-out.
- When an activity fetch shows an expired/rejected session (401/403/expired/missing), the linked account is marked `expired` so the Accounts screen shows its existing re-sign-in warning.
- `GameActivity.tsx` shows a cause-specific message (reconnect / unreachable / unreadable page) plus a stale-data notice; added `errorKind.*`/`staleNotice` strings and refreshed the `hint` across all 10 locales.
- Diagnostics: new `store_activity` log line (`cause`, `stale_since`, `account_marked_expired`) per failing store/game for per-store failure statistics.
- Silent token renewal was not added: Steam/GOG/EA/Ubisoft/PSN depend on webview session cookies that cannot be renewed without an interactive/hidden webview; Xbox and Epic already refresh automatically.
- Regenerated `src/types/generated/ipc-types.ts` (`UPDATE_TS_BINDINGS=1`).
- Validation: `cargo test -p coldshelf-core --lib activity_cache` (3 passed), `cargo test -p coldshelf-core --lib accounts` (108 passed), `cargo test -p coldshelf-app --lib store_activity` and `--test ipc_contract` (passed), `npm run typecheck` passed, `i18n.parity.test.ts` + `gameLauncher.test.tsx` passed (36). Not run: full test suite, live-store verification.
- Applied `npm run version:minor`: `0.73.1 -> 0.74.0`.

---

## 2026-12-28 — Visual review (roadmap only)

- Reviewed every main tab and Console Mode visually (Edge headless, 1440 and 800 px widths, sample data) and logged the defects as the planned Phase 2.31 in [ROADMAP.md](./ROADMAP.md). No code changed.

---

## 2026-12-29 — v0.75.0 Phase 2.30: Code-Based User Theming (`.cstheme` v2) & Component SDK (v1)

### Summary
- **Core Theme Engine (`crates/coldshelf-core/src/themes/`):**
  - Added workspace dependency `ring = "0.17"` (matched offline-cached `ring 0.17.14` in `Cargo.lock`; zero network downloads).
  - Decomposed `themes.rs` into `mod.rs`, `types.rs`, `signing.rs`, `assets.rs`, `css.rs`, `sdk.rs`, `package.rs`, and `tests.rs` while preserving 100% of v1 JSON theme compatibility.
  - Implemented `.cstheme` v2 container (`CSTH\x02` + Zstd-compressed deterministic GNU tar, ≤24 MiB compressed / ≤32 MiB decompressed, ≤64 regular-file entries, exact manifest-to-entry matching), SHA-256 manifest digest, optional Ed25519 publisher signatures (`signed_trusted`, `signed_untrusted_key`, `unsigned_integrity_only`), and trusted key pinning (`AppSettings.appearance.{codeThemesEnabled,themeSafeMode,trustedThemeKeys}`).
  - Implemented pure-Rust CSS sanitizer/scoper (`≤128 KiB`, `≤500` rules, depth `≤4`, scoped to `:root[data-theme="<id>"][data-code-theme="active"]`, prefixed `@keyframes`, `z-index` clamped to `-10..=25`, global `!important` layout stripping, protected safety selector rejection, `theme-asset://`-only URLs).
  - Implemented asset validation (magic bytes, size/dimension bounds, and static SVG sanitizer permitting standard W3C SVG/XLink namespace URIs while blocking scripts, event handlers, entities, animation, and external URLs).
  - Implemented Component SDK v1: pure declarative JSON AST (`stack`, `row`, `text`, `badge`, `stat`, `progress`, `divider`, `spacer`, `image`, `dataScopes`-gated `{{token}}` interpolation) and CSP-isolated sandboxed HTML widgets (`window.ColdShelfSDK` frozen read-only bridge, forbidden-pattern validation).
  - Fixed `SdkComponentNode` `ts-rs` attributes (separate `#[serde(deny_unknown_fields)]` and per-variant `#[serde(rename_all = "camelCase")]` matching `ScenePrimitive`).
- **CLI SDK Tooling (`crates/coldshelf-cli/src/commands/theme.rs`):** Added `coldshelf theme init | keygen | pack | verify | sdk-schema` plus end-to-end unit test inside `tempfile::tempdir()`.
- **Tauri Backend & Protocol (`src-tauri/`):** Added `coldshelf-sdk://` custom URI scheme handler (`src-tauri/src/lib.rs`, `src-tauri/src/commands/themes.rs`) serving `sdk-bridge.js` and on-load re-verified component HTML with strict `default-src 'none'` CSP and `X-Content-Type-Options: nosniff`; added 6 async IPC commands (`pick_theme_package_import_cmd`, `install_theme_package_cmd`, `uninstall_theme_package_cmd`, `load_theme_package_runtime_cmd`, `export_theme_sdk_starter_cmd`, `remove_trusted_theme_key_cmd`); scoped `assetProtocol` to `$APPCONFIG/themes/**` and `$CONFIG/coldshelf/themes/**` and kept `capabilities/default.json` strictly `main`-only; regenerated `src/types/generated/ipc-types.ts`.
- **Frontend Runtime, SDK Host & 10-Locale UI (`src/`):** Created `src/theme/{sdkContext.ts,packageRuntime.ts,ThemeRuntimeContext.tsx,ThemeBackgroundLayer.tsx,ThemeComponentHost.tsx}` and `src/components/settings/ThemePackageSection.tsx`; wired into `App.tsx`, `AppearanceSettings.tsx`, `ConsoleThemeSection.tsx`, `LibraryView.tsx`, `ShelfView.tsx`, and `ConsoleShell.tsx`; added `data-coldshelf-protected="true"` to the quit guard and Theme Package safety panel; added `appearance.packages` keys across all 10 locales (`en`, `tr`, `es`, `fr`, `de`, `pt`, `zh`, `ru`, `ja`, `ar`).
- **Documentation:** Updated [THEMING.md](./THEMING.md), [SPEC.md](./SPEC.md) (Section 19), [ARCHITECTURE.md](./ARCHITECTURE.md), [README.md](./README.md), and [ROADMAP.md](./ROADMAP.md) (marked Phase 2.30 complete).

### Validation Results
- **IPC Contract (`--offline`):** `UPDATE_TS_BINDINGS=1` regeneration + clean `cargo test -p coldshelf-app --test ipc_contract --offline`: **4 passed, 0 failed**.
- **Windows Rust Workspace (`cargo test --workspace -j 1 --offline`):** **549 passed, 0 failed, 6 ignored** (`coldshelf-core`: 395 + 11 + 9 + 7; `coldshelf-app`: 120 + 4 + 1 + 1; `coldshelf-cli`: 1).
- **Clippy (`--offline`):** `cargo clippy -p coldshelf-app -p coldshelf-cli --all-targets --no-deps --offline -- -D warnings`: **0 warnings, 0 errors**. Full workspace Clippy reported only the 9 pre-existing `clippy::needless_borrows_for_generic_args` warnings in untouched files `crates/coldshelf-core/src/accounts/ubisoft.rs` and `crates/coldshelf-core/src/archive/mod.rs`.
- **Frontend:**
  - `npm.cmd run typecheck`: **0 errors**.
  - `npm.cmd test`: 11/11 Node checks passed; **55/56 Vitest files passed (367/368 tests)**, including `src/__tests__/themePackageSdk.test.tsx`, `appearanceSettings.test.tsx`, `themeEngine.test.ts`, `consoleMode.test.tsx`, and `i18n.parity.test.ts` across all 10 locales. The single failure is the pre-existing clock-dependent test in `src/__tests__/accountSyncReliability.test.tsx:362` (`data-sync-status="stale"` vs `"complete"` relative to `2026-12-29`).
  - `npm.cmd run build`: succeeded (`dist/assets/index-Bocqo-IW.js`); verified 0 leaked `ipcMocks`/`mockIpc`/`PREVIEW` strings in `dist/assets/*.js`.
- **Not run / mobile-data constraint:** Linux Docker CI was skipped because `docker image ls -a` showed no pre-built local Docker image on this host (no image pulled/built over mobile data). Live Tauri WebView visual verification of `.cstheme` v2 CSS, fonts, videos, and `coldshelf-sdk://` iframe rendering remains manual.
- **Version:** Applied `npm.cmd run version:minor`: `0.74.0 -> 0.75.0`.

## 2026-12-29 — v0.75.1 Cyberdeck 2099 Showcase Theme, SDK Opaque-Origin Fix & Live Verification

### Bug Fixes Found During Real-Theme & Live Verification
- **Opaque `null`-origin CSP & inline SDK bridge (`crates/coldshelf-core/src/themes/{sdk,package,types}.rs`):** Because `<iframe sandbox="allow-scripts">` without `allow-same-origin` runs in an opaque `null` origin where `'self'` blocks external `<script src>`, updated `SDK_IFRAME_CSP_HTTP` to drop `'self'` script/style/image/font sources and inlined the frozen `window.ColdShelfSDK` bridge synchronously in `load_verified_sandbox_component_html`. Added optional `sandboxHtml` to `ThemeRuntimeComponent` (regenerated `src/types/generated/ipc-types.ts`) so browser previews render the exact verified HTML+CSS+JS widget via `srcDoc`.
- **CSS custom property casing (`crates/coldshelf-core/src/themes/css.rs`):** Preserved original case for `--*` custom property names instead of lowercasing them.
- **Dynamic iframe resize ceiling (`src/theme/ThemeComponentHost.tsx`):** Raised the outer slot wrapper `maxHeight` to `MAX_H` (`180px`) so `ColdShelfSDK.reportHeight(px)` can dynamically expand/compact widgets at runtime.

### Showcase Package (`examples/themes/cyberdeck-2099.cstheme`)
- Created a full-transformation signed `.cstheme` v2 showcase theme (source under `examples/themes/cyberdeck-2099/`, 956,318 bytes, 26 CSS rules, 2 keyframes, 0 CSS warnings, 4 real assets including bundled `Cyberdeck Mono` TrueType font from `dejavu`, procedural 1280×720 `holo-grid.png` horizon backdrop, and 2 static SVGs, plus 3 SDK components: declarative `deck-header.json` and interactive HTML+CSS+JS sandboxed iframes `holo-telemetry.html` [live `<canvas>` equalizer/waveform, dynamic `EXPAND +`, `OPAQUE ORIGIN · SDK FROZEN` self-check] and `console-hud.html`).
- Added `crates/coldshelf-core/tests/cyberdeck_showcase.rs` (including an `#[ignore]` generator using a disposable signing key; no private key committed) and a strictly dev/test-only `?showcase=cyberdeck` hook in `src/test/ipcMocks.ts`.

### Live Visual & Runtime Verification
- **Headless Microsoft Edge (`1440×900` / `1440×1480`):** Visually inspected all captured PNGs across Obsidian baseline, Cyberdeck 2099 Desktop (full page including `holo-telemetry` canvas visualizer), Cyberdeck 2099 **Safe Mode** (custom CSS, background, font, and SDK widgets immediately unloaded while WCAG color tokens remained), and Cyberdeck 2099 **Console Mode** (`console-hud.html` live iframe). DOM checks confirmed `data-code-theme="active"`, `#coldshelf-custom-theme-css`, `#coldshelf-custom-theme-fonts`, `theme-background-layer`, `theme-sdk-slot-library_header`, `theme-sdk-slot-library_footer`, and `sandbox="allow-scripts"`.
- **Native Desktop (`target/debug/coldshelf-app.exe`):** Launched cleanly (`TITLE='ColdShelf'`, `RESPONDING=True`, startup log recorded `version=0.75.0` with zero errors/panics) and stopped cleanly. Interactive import/visual review of `.cstheme` directly inside the live Tauri WebView2 window remains user-side.
- **CLI Verify:** `target\debug\coldshelf.exe theme verify examples\themes\cyberdeck-2099.cstheme --json` passed (`contrast.textOnSurface: 16.27`, `cssWarnings: []`, `trustState: "signed_untrusted_key"`).

### Regression Gates
- `cargo test -p coldshelf-app --test ipc_contract --offline`: **4/4 passed**.
- `cargo test --workspace -j 1 --offline`: **550 passed, 0 failed, 7 ignored** (including `cyberdeck_showcase_package_verifies_and_serves_sandbox_widgets`).
- `cargo clippy -p coldshelf-app -p coldshelf-cli --all-targets --no-deps --offline -- -D warnings`: **0 warnings, 0 errors**.
- `npm.cmd run typecheck` & targeted Vitest (`themePackageSdk`, `appearanceSettings`, `themeEngine`, `i18n.parity`): **0 errors, 19/19 passed**.
- `npm.cmd run build`: succeeded; verified **0** leaked `ipcMocks`/`mockIpc`/`cyberdeckPreviewPayload`/`CYBERDECK 2099` strings in `dist/assets/*.js`.
- **Version:** Applied `npm.cmd run version:patch`: `0.75.0 -> 0.75.1`.

## 2026-12-29 — v0.75.2 Semantic `data-cs-part` Layout Hooks & Stardeck 2401 Showcase Theme

### Semantic Layout Hooks (Zero Visual Impact on Default Obsidian)
- Added stable `data-cs-part` attributes across shell, navigation, library, and Console Mode surfaces (`src/App.tsx`, `TopConsoleBar.tsx` + `data-section`, `ConsoleHudFooter.tsx`, `LibraryView.tsx`, `LibraryHeroBanner.tsx`, `StatsHeroStrip.tsx`, `LibraryFilterBar.tsx`, `PersonalLibraryFilters.tsx`, `GamePosterCard.tsx`, `CloudConnectBanner.tsx`, `ConsoleShell.tsx`, `ConsoleTopDeck.tsx`, and `ThemeComponentHost.tsx` + `data-cs-slot`) so `.cstheme` v2 packages can reorganize spatial layout cleanly without fragile Tailwind class selectors.
- Exposed `"semanticParts"` in `coldshelf theme sdk-schema` (`crates/coldshelf-cli/src/commands/theme.rs`).

### Radical Showcase Theme (`examples/themes/stardeck-2401.cstheme`)
- Replaced `cyberdeck-2099` showcase artifacts (`examples/themes/cyberdeck-2099/`, `.cstheme`, `cyberdeck_showcase.rs`, `cyberdeckPreviewPayload.json`) with `examples/themes/stardeck-2401/` and signed `examples/themes/stardeck-2401.cstheme` (1,653,554 bytes, 66 CSS rules, 2 keyframes, 0 CSS warnings, 5 assets including dual bundled `Orbital Display` / `Orbital Mono` TrueType fonts from `dejavu`, procedural 1280×720 `orbital-chart.png` starfield/orbital backdrop, and 2 static SVGs).
- Transforms desktop layout (under `@media (min-width: 1024px)`) into an LCARS/orbital command deck with a fixed 238 px left vertical command rail, color-coded pill navigation bars, curved-elbow section banner, 2-column asymmetric Hero + vertical 3-tier Stats tower, pill filter deck, sculpted data cartridges (`26px 6px 26px 6px`), declarative `archive-ribbon.json`, interactive HTML+CSS+JS `orbital-bridge.html` (`RADAR | SPECTRUM | ORBIT` live `<canvas>`, circular SVG vault gauge, `OPAQUE ORIGIN · SDK FROZEN` check, `reportHeight()` toggle), and `stardeck-console.html` (rotating SVG orbital radar HUD).
- Added `crates/coldshelf-core/tests/stardeck_showcase.rs` (with `#[ignore]` generator using a disposable signing key; no private key committed) and switched the strictly dev/test-only preview hook in `src/test/ipcMocks.ts` to `?showcase=stardeck`.

### Verification & Regression Gates
- **Headless Microsoft Edge (`1440×900` / `1440×1680`):** Visually inspected Obsidian baseline, Stardeck 2401 full Desktop (fixed rail, curved banner, Hero + vertical Stats tower, `orbital-bridge`, cartridges, and `archive-ribbon` footer), Safe Mode rollback (reverts cleanly to default layout while keeping WCAG tokens), and Console Mode (`stardeck-console.html`). Fixed 3 visual polish defects caught on first capture (`orbital-bridge` right-edge clipping, `0 B` stat-card wrapping, and cloud-banner button wrapping) and re-verified cleanly.
- **CLI & Native Probe:** `target\debug\coldshelf.exe theme verify examples\themes\stardeck-2401.cstheme --json` passed (`contrast.textOnSurface: 15.99`, `cssWarnings: []`, `trustState: "signed_untrusted_key"`); `sdk-schema` confirmed `semanticParts`; `target\debug\coldshelf-app.exe` launched cleanly (`APP_ALIVE=True`, `TITLE='ColdShelf'`, `RESPONDING=True`, 1 info startup log line, 0 errors/panics).
- **Automated Gates:**
  - `cargo test -p coldshelf-app --test ipc_contract --offline`: **4/4 passed**.
  - `cargo test --workspace -j 1 --offline`: **550 passed, 0 failed, 7 ignored** (including `stardeck_showcase_package_verifies_and_serves_sandbox_widgets`).
  - `cargo clippy -p coldshelf-app -p coldshelf-cli --all-targets --no-deps --offline -- -D warnings`: **0 warnings, 0 errors**.
  - `npm.cmd run typecheck`: **0 errors**.
  - Targeted Vitest (`themePackageSdk`, `appearanceSettings`, `themeEngine`, `i18n.parity`): **4/4 files, 19/19 passed**.
  - `npm.cmd run build`: succeeded; verified **0** leaked `ipcMocks`/`mockIpc`/`stardeckPreviewPayload`/`STARDECK 2401` strings in `dist/assets/*.js`.
- **Docs Updated:** `THEMING.md`, `PROGRESS.md`.
- **Version:** Applied `npm.cmd run version:patch`: `0.75.1 -> 0.75.2`.

## 2026-12-30 — v0.76.0 Phase 2.31 Visual Polish Backlog & Automated Visual QA

### Implemented Changes (All 16 Roadmap Items)
- **Shared Fallback Artwork (`src/components/GameArtworkFallback.tsx`):** Added reusable tactile hardware-vault fallback cards (`poster`, `hero`, `showcase`, `console-slider`, `console-grid`) with store-tinted accents, architectural grid/corner ticks, and `showTitle={false}` default on console tiles to eliminate duplicated titles.
- **Print Studio (`BoxArtSvgCanvas.tsx`, `SceneSvgRenderer.tsx`, `GamePickerSidebar.tsx`, `CustomizationInspector.tsx`, `PrintStudioView.tsx`, `src/test/ipcMocks.ts`):** Replaced the blank white dev-mock flat sheet with an aligned `PHYSICAL_SPECS` wrap scene + high-contrast empty-state placeholder; added initial SVG skeleton; clamped active slot pills safely inside slot bounds; fixed `PrintStudioView` auto-hydration of `games[0]`; separated the drag hint (`truncate` + tooltip) from the `canvas-framing-status` badge; synchronized side-panel max height to the center canvas column (viewport-capped) with a smooth bottom fade + `scrollMoreHint` indicator.
- **Library (`StatsHeroStrip.tsx`, `GamePosterCard.tsx`, `GameShowcaseCard.tsx`, `GameListRow.tsx`, `PersonalLibraryFilters.tsx`, `LibraryFilterBar.tsx`, `LibraryHeroBanner.tsx`, `LibraryView.tsx`):** Kept stat card primary values `whitespace-nowrap` and stacked unclipped captions; shortened shelf badges to compact single-line pills with full hover tooltip; split card footer store/size so sizes never clip; unified all personal filters and `Bulk edit` into `h-8` controls inside the filter toolbar; added a framed 2:3 Hero Showcase card and sparse-grid helper panel.
- **Top Navigation, Contrast, Shelf & Media (`TopConsoleBar.tsx`, `ConsoleHudFooter.tsx`, `ConsoleActionRail.tsx`, `ShelfView.tsx`, `MediaView.tsx`, `src/index.css`):** Kept `Q / LB | scrollable tabs | E / RB` on one row at `<= 800 px` (2 header rows max); upgraded inactive tabs, chips, brand subtitle, and HUD footer hints to WCAG AA (`>= 4.5:1`) contrast across all 5 built-in presets; scaled Physical Shelf spines and typography with a Selected Case Quick Bar and 3-step empty-shelf cabinet; widened Storage & Cold Media inspect label spacing (`gap-2`) and added the Cold Storage Guide & Overview panel.
- **Console Mode (`ConsoleShell.tsx`, `ConsoleTopDeck.tsx`, `ConsoleActionRail.tsx`, `ConsolePersonalFilters.tsx`, `ConsoleGamesView.tsx`):** Converted the shell to `h-dvh flex flex-col overflow-hidden` with a docked `relative shrink-0` controller rail (zero overlap, zero scrollbar at `1440×900`); kept `ConsoleTopDeck` single-row at `>= 1024 px` without collisions across EN/TR/DE; restyled personal filters + `Bulk edit` into chamfered console pills; unified slider cartridge widths (`w-48`) and bottom baselines with single titles.
- **Localization & QA Automation (`src/i18n/locales/*.json`, `scripts/visual-qa.mjs`, `package.json`, `.gitignore`, `.github/workflows/ci.yml`, `src/__tests__/visualPolish.test.tsx`, dev-only `?qa=1` hooks):** Added new UI keys across all 10 locales with 100% parity; added zero-dependency headless Chromium/Chrome/Edge Visual QA runner (`npm run qa:visual`) covering `1440`, `1024`, `800`, and `390` px across Desktop/Console and `en`/`tr`/`de` with CI screenshot artifact uploads.

### Verification & Regression Gates
- **Headless Visual QA (`npm.cmd run qa:visual`, Chrome):** **57/57 passed** (exit 0) covering overflow, top-nav row alignment & `ConsoleTopDeck` collision, WCAG AA contrast, Library stat/badge/subline/filter alignment, Print Studio flat-sheet alignment & hint bar, Physical Shelf scaling & empty state, Media label gap & guide panel, and Console Mode viewport fit/HUD clearance/baseline/single-title checks. Visually inspected PNG captures including `en-1440x900-print`, `en-1440x900-library`, `en-800x900-library`, `en-390x844-library`, `en-1440x900-shelf`, `en-1440x900-shelf-empty`, `en-1440x900-media`, `en-1440x900-console-slider`, `en-1440x900-console-grid`, `tr-1024x768-console-slider`, `tr-800x900-library`, and `de-800x900-library`.
- **Real Tauri Desktop App (`target\debug\coldshelf-app.exe` via live Vite):** Captured and visually inspected 7 native `PrintWindow` screenshots (`test-results/tauri-live/*.png`) with `1,989` real games across Library (`1440×900` & `1024×768`), Physical Shelf (`Warframe` spine + Quick Bar), Storage & Cold Media (`C:\` / `D:\` + guide panel), Print Studio (`10 Second Ninja X` via real Rust `build_box_art_scene`), Settings, and Console Mode (zero scrollbar, zero HUD overlap, uniform cartridges, single titles). Restored app to Desktop Mode and exited cleanly.
- **Automated Tests & Build:**
  - `npm.cmd run typecheck` & `npm.cmd run build`: exit 0; **0** leaked `Sample Title A (Preview)` / `ipcMocks` / `Drop cover artwork here` strings in `dist/assets/*.js`.
  - Full `npm.cmd test`: **56/57 test files passed (378/379 tests)**. Only the pre-existing date-based test in `src/__tests__/accountSyncReliability.test.tsx:362` failed (hardcoded `2026-12-10` / `2026-12-11` > 7 days old relative to `2026-12-30`).
  - Targeted Vitest (`visualPolish`, `i18n.parity`, `consoleMode`, `shelf.and.background`, `printStudio3d`): **5/5 files, 52/52 passed**.
  - Zero Rust files modified (`git diff --name-only -- crates/ src-tauri/ Cargo.toml Cargo.lock` empty). Local `docker compose run --rm dev ...` could not build because Docker BuildKit returned `invalid file request Dockerfile` (no local Docker image cached), and `link.exe` was unavailable on PATH inside the Windows sandbox.
- **Docs Updated:** `ROADMAP.md`, `PROGRESS.md`, `README.md`.
- **Version:** Applied `npm.cmd run version:minor`: `0.75.2 -> 0.76.0`.

## 2026-12-30 — v0.77.0 Opt-In Beta Update Channel (GitHub Prereleases)

### Implemented Changes
- **Persisted Setting & Rust Beta Updater (`src-tauri/src/state.rs`, `src-tauri/src/updater.rs`, `src-tauri/src/lib.rs`):** Added `include_beta_updates: bool` (default `false`, `#[serde(default)]`, `#[cfg_attr(feature = "ts-bindings", ts(as = "Option<bool>", optional))]`) to `AppSettings`. Added `updater` module implementing `BetaUpdateCandidate`, SemVer 2.0.0 parsing/ordering (handling prerelease precedence and ignoring build metadata), strict HTTPS GitHub repository/manifest/asset URL validation, `select_best_github_release` (ignoring drafts, picking highest SemVer, matching `.exe`/`.AppImage`/`.deb` assets, restricting `latest.json` manifests to `windows`/`appimage`), `check_beta_update_cmd` (GitHub Releases API via `reqwest` with 15 s timeout, respecting Tauri CSP), and `install_signed_beta_update_cmd` (reusing `app.updater_builder().endpoints(...)` with embedded minisign `pubkey` verification — never bypassing signing).
- **IPC Contract & Bindings (`src-tauri/tests/ipc_contract.rs`, `src/types/generated/ipc-types.ts`):** Added `BetaUpdateCandidate` declaration and camelCase JSON contract assertions for `BetaUpdateCandidate` and `AppSettings.includeBetaUpdates`; regenerated `src/types/generated/ipc-types.ts` via `ts-rs`.
- **Optional Signed Beta Artifacts in CI (`.github/workflows/ci.yml`):** Updated `build-beta` and `publish-beta-release` to optionally build signed updater artifacts (`createUpdaterArtifacts: true`, `.sig`) and publish a beta `latest.json` (`${VERSION}-beta.${GITHUB_RUN_NUMBER}`) when `TAURI_SIGNING_PRIVATE_KEY` is configured, keeping unsigned beta releases working when absent.
- **Frontend UI, Banner & Localization (`src/utils/updates.ts`, `src/components/settings/AboutSettings.tsx`, `src/components/settings/SettingsView.tsx`, `src/components/settings/settingsCategories.ts`, `src/components/UpdateNotice.tsx`, `src/App.tsx`, `src/test/ipcMocks.ts`, `src/i18n/locales/*.json`):** Added SemVer helpers; added the opt-in **Include beta releases** toggle and `BETA` badge inside **Settings → About → Software Updates** (hidden on `unsupported` installs, indexed in settings search); updated `UpdateNotice` to preserve stable-only behavior when disabled and to compare stable + GitHub beta releases independently when enabled (installing signed betas in-app or opening GitHub Releases for unsigned/Debian betas); added new keys across all 10 locales (`ar`, `de`, `en`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`, `zh`).
- **Tests (`src-tauri/src/updater.rs`, `src/__tests__/updateNotice.test.tsx`, `src/__tests__/generalSettings.test.tsx`):** Added Rust unit tests for SemVer ordering, URL validation, draft filtering, platform asset matching, and stable-vs-beta preference; added frontend tests for signed beta install, unsigned GitHub fallback, version precedence, toggling off beta dismissal, and `AboutSettings` toggle behavior.

### Verification & Regression Gates
- `cargo test -p coldshelf-app --lib updater`: **4/4 passed**.
- `cargo test -p coldshelf-app --test ipc_contract` (without `UPDATE_TS_BINDINGS`): **4/4 passed**.
- `cargo clippy -p coldshelf-app --all-targets --no-deps -- -D warnings`: **0 warnings, 0 errors**. *(Note: full `cargo clippy --workspace --all-targets -- -D warnings` failed with 9 pre-existing `clippy::needless-borrows-for-generic-args` errors in untouched `crates/coldshelf-core/src/accounts/ubisoft.rs:207` and `crates/coldshelf-core/src/archive/mod.rs:1152-1468` under `rust-1.101.0`; left untouched.)*
- `npx.cmd vitest run src/__tests__/updateNotice.test.tsx src/__tests__/generalSettings.test.tsx src/__tests__/i18n.parity.test.ts`: **3/3 files, 16/16 passed**.
- `npm.cmd run typecheck` & `npm.cmd run build`: exit 0; verified **0** leaked `mockSettings`/`ipcMocks` strings in `dist/assets/*.js`.
- **Headless Chrome Live Check (`verify-beta-toggle.mjs`):** Navigated to **Settings & Accounts → About & Diagnostics**, confirmed **Include beta releases** switch starts unchecked, toggled it on, verified checked state and **BETA** badge, visually inspected `test-results/beta-toggle-qa/settings-about-beta.png`, and confirmed `CONSOLE_ERRORS: []`.
- **Docs Updated:** `README.md`, `PROGRESS.md`.
- **Version:** Applied `npm.cmd run version:minor`: `0.76.0 -> 0.77.0`.

## 2026-12-31 - CI Reliability Fixes

### Implemented Changes
- Replaced fixed account sync timestamps in `accountSyncReliability.test.tsx` with timestamps relative to the test run, keeping the successful sync inside the seven-day freshness window.
- Removed nine unnecessary closure borrows reported by Clippy in the Ubisoft account and archive code.
- Applied the required patch version bump: `0.77.0 -> 0.77.1`.

### Verification
- `npm.cmd run test`: **57/57 files, 384/384 tests passed** (including 11 version/release script checks).
- `npm.cmd run typecheck`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- Targeted account sync test: **4/4 passed**.
