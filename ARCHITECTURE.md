# ColdShelf System Architecture (`ARCHITECTURE.md`)

**Architecture Version:** `1.0`  
**Status:** Phase 0 Baseline  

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

## 2. `coldshelf-core` Module Layout

```text
crates/coldshelf-core/src/
├── lib.rs            # Public exports & CORE_VERSION
├── error.rs          # Typed ColdShelfError enum (thiserror)
├── model.rs          # StoreKind, Platform, MediaPreset, GameEntry, ArchivePlan, etc.
├── manifest.rs       # coldshelf.toml v1.0 parser, serializer, validator
├── stores/
│   ├── mod.rs        # StoreAdapter trait & unified GameScanner aggregator
│   ├── steam.rs      # Clean-room VDF/ACF parser & .acf restore writer (Phase 1)
│   ├── gog.rs        # Clean-room goggame-*.info scanner & restorer (Phase 1)
│   ├── epic.rs       # Clean-room LauncherInstalled.dat / .egstore scanner (Phase 1)
│   └── manual.rs     # Arbitrary DRM-free folder adapter (Phase 1)
├── advisor/
│   └── mod.rs        # Smart Media Advisor (entropy + zstd sample estimator)
├── archive/
│   └── mod.rs        # Streaming tar -> zstd -> blake3 -> chunked volume writer
├── iso/
│   └── mod.rs        # Pure-Rust ISO 9660 (+ Joliet / Rock Ridge) DiskN.iso builder
└── restore/
    └── mod.rs        # Multi-volume verifier, swap state machine, safe tar extractor
```

---

## 3. Clean-Room Store Adapter Contracts

> **Legal Guardrail:** Every adapter is 100% original Rust written strictly from publicly observable local filesystem manifest schemas. **No GPL or C# launcher code may ever be referenced or copied.**  
> **Out of Scope:** Xbox / Microsoft Store / UWP encrypted packages are explicitly excluded.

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
| **Steam** | Win: Registry `HKCU\Software\Valve\Steam` / `Program Files (x86)\Steam`<br/>Linux/Deck: `~/.local/share/Steam`, `~/.steam/steam`, Flatpak Steam | `steamapps/libraryfolders.vdf` + `steamapps/appmanifest_<appid>.acf` | Extract game files into `<library>/steamapps/common/<installdir>`, write clean `appmanifest_<appid>.acf` preserving `appid`, `installdir`, `buildid` (`StateFlags = "4"` or `"1026"` for verification), and offer `steam://validate/<appid>` trigger or Steam restart prompt. |
| **GOG** | Win: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\*`, `C:\GOG Games`<br/>Linux: `~/GOG Games`, user-configured paths | `goggame-*.info` (JSON) inside game folder | Extract directly as self-contained playable folder. No DRM login required. |
| **Epic Games** | Win: `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` & `LauncherInstalled.dat`<br/>Linux: user-configured / standard `.egstore` metadata where present | `.item` JSON / `LauncherInstalled.dat` / `.egstore` | Extract files to target directory; preserve `.egstore` if present and provide clean Epic verification/import instructions (or write `.item` entry when Epic manifest dir is writable). |
| **Manual / DRM-Free** | User-selected local folder | User-supplied title, relative executable, and version tag | Extract directly to target folder and surface launch executable path. |

---

## 4. Tauri v2 IPC Contract (`src-tauri` <-> `src/`)

### 4.1 Commands (`invoke`)

| Phase | Command Name | Request Args | Return Type | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| **0** | `get_app_info` | *(none)* | `AppInfo` | Returns app/core/spec versions and OS platform. |
| **1** | `scan_installed_games` | `ScanOptions` | `GameEntry[]` | Scans Steam, GOG, Epic, and configured manual folders. |
| **1** | `advise_media` | `{ gamePath: string, compressionLevel: number }` | `MediaAdvisorReport` | Estimates compressed size and ranks media options. |
| **1** | `start_archive_job` | `ArchiveJobRequest` | `{ jobId: string }` | Starts background archive/split/ISO job. |
| **1** | `start_restore_job` | `RestoreJobRequest` | `{ jobId: string }` | Starts background verify & restore job. |
| **1** | `confirm_volume_swap` | `{ jobId: string, volumePath: string }` | `void` | Resumes paused multi-volume restore with next mounted volume path. |
| **1** | `cancel_job` | `{ jobId: string }` | `void` | Signals cooperative cancellation to active job. |
| **1** | `list_storage_devices` | *(none)* | `StorageDevice[]` | Lists mounted drives/volumes and detected ColdShelf archives. |
| **1** | `inspect_coldshelf_media` | `{ path: string }` | `ArchiveManifestDto` | Parses `coldshelf.toml` at a given root path. |
| **1** | `get_settings` / `save_settings` | `AppSettings` | `AppSettings` | Persists language, store overrides, temp dir, compression level. |

### 4.2 Event Streams (`listen`)

| Event Name | Payload Shape | Trigger |
| :--- | :--- | :--- |
| `coldshelf://archive-progress` | `{ jobId, phase, currentFile, bytesProcessed, totalBytes, bytesPerSec, etaSeconds, currentVolume, totalVolumes }` | Periodic (~100ms) during archive/ISO generation. |
| `coldshelf://restore-progress` | `{ jobId, phase, currentFile, bytesProcessed, totalBytes, bytesPerSec, etaSeconds, verifiedFiles }` | Periodic (~100ms) during verification & extraction. |
| `coldshelf://volume-swap-required` | `{ jobId, archiveId, gameTitle, expectedVolumeIndex, totalVolumes }` | When multi-volume restore needs next disc/drive. |
| `coldshelf://media-mounted` | `{ mountPath, label, freeBytes, totalBytes, manifest?: ArchiveManifestSummary }` | Removable drive or ISO mounted (watcher). |
| `coldshelf://media-removed` | `{ mountPath }` | Removable drive or ISO unmounted/ejected. |

---

## 5. Frontend Architecture (`src/`)

- **Stack:** React 19 + TypeScript (strict mode) + Tailwind CSS v4 + `lucide-react` + `react-i18next`.
- **Localization (`i18n`):**
  - Default language: `en` (`src/i18n/locales/en.json`).
  - First-class secondary language: `tr` (`src/i18n/locales/tr.json`).
  - **Zero hardcoded UI strings** in React components; enforced across all views.
- **Console-Inspired Navigation & Gamepad Readiness:**
  - Keyboard-first focus rings (`focus-visible`) and logical navigation rail (`Library`, `Cold Storage`, `Archive`, `Restore`, `Settings`).
  - Foundational `useGamepad` hook polling `navigator.getGamepads()` when controllers are attached, emitting connection status and D-pad/face-button navigation readiness for Steam Deck / Big Picture ergonomics.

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
