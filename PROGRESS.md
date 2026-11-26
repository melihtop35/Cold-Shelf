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
