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
