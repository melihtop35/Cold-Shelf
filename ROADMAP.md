# ColdShelf Master Roadmap (`ROADMAP.md`)

> **Mandatory Verification Rule:** Never mark a task `[x]` until its code compiles cleanly and passes its verification gates (`cargo test`, `cargo clippy`, `npm run typecheck`, `npm run build`). Every milestone update must also be logged in [PROGRESS.md](./PROGRESS.md).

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

## Phase 2 — Print Studio, Sync-Back & Bit-Rot Protection *(DO NOT IMPLEMENT YET)*

- [ ] SteamGridDB API integration to fetch covers, logos, and banners.
- [ ] Printable A4 Box Art PDF Studio (PS4/PS5 Blu-ray case, standard DVD case, CD Jewel case templates with crop marks and spine generator).
- [ ] Sync-Back delta update flow for writable media (USB/SD/HDD) after store patches.
- [ ] PAR2 parity recovery block generation & scheduled bit-rot health scanner.

---

## Phase 3 — Hardware Ecosystem & Direct Optical Burning *(DO NOT IMPLEMENT YET)*

- [ ] Modular Serial/HID trigger interface for Arduino/ESP32 RFID & NFC physical shelf docks.
- [ ] Native direct optical disc burning (Windows IMAPI2 / Linux `xorriso`/`growisofs`).
- [ ] Optional bridge plugins for external launchers (Playnite / Steam Deck Decky Loader).
