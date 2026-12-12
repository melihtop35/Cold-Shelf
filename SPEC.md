# ColdShelf Archive, Vault & Physical Media Format Specification (`SPEC.md`)

**Specification Revision:** `1.3` (2026-11-27)  
**Manifest Schema Versions:** Archive `coldshelf.toml` `1.0` / `1.1` · Multi-Game Vault `coldshelf-vault.toml` `1.2`  
**Status:** Synchronized with Ground-Truth `coldshelf-core` Implementation (Phases 0–2.13)

| Revision | Date | Scope |
| :--- | :--- | :--- |
| `1.0` | Phase 0–1 | Core `coldshelf.toml` (`spec_version = "1.0"`), 2 GiB chunked `.tar.zst` payload, `checksums.b3`, `volumes.b3`, `store_snapshot/`, Split ISO 9660/Joliet/Rock Ridge |
| `1.1` | Phase 2.5 | `[extensions].extras` metadata & `.coldshelf/extras/` offline manuals, maps, screenshots, and saves |
| `1.2` | Phase 2.6 | Multi-Game Vault (`coldshelf-vault.toml`, `games/<slug>/`), `.coldshelf/artwork/`, `.coldshelf/parity/` Reed-Solomon `GF(2^8)` shards |
| `1.3` | Phase 2.13 | Synced to Phases 2.7–2.12 ground truth: all 9 `StoreKind` & `StoreManifestFormat` variants (including readable Xbox GDK vs protected UWP rules), Print Studio A4 exact-mm specs, Smart Media Advisor multi-offset sampling (`128 KiB` / `16 MiB` / `+12%`), Writable Sync-Back, and Restore Target Resolver |

---

## 1. Design Goals & Digital Legacy Guarantees

ColdShelf archives are engineered around **long-term Digital Legacy recoverability**:

1. **Zero Proprietary Containers:** Every archive uses standard POSIX `tar` (USTAR/PAX), standard `zstd` framing (automatic level selection; multithreaded workers clamped `1..=8`), standard `BLAKE3` hex digests, and human-readable UTF-8 `TOML`. Even decades from now without ColdShelf installed, users can verify integrity with `b3sum` and extract games with `zstd -d` + `tar -xf`.
2. **Media-Agnostic & Multi-Volume:** The identical layout spans USB flash drives, MicroSD cards, external HDDs/SSDs, Multi-Game Vaults, and split optical ISO images (`Disk1.iso`, `Disk2.iso`, ...).
3. **FAT32 & ISO 9660 4 GiB Safety:** Individual payload chunks default to a **2 GiB (`2_147_483_648` bytes, `MAX_CHUNK_BYTES`)** ceiling so every volume fits safely on FAT32 drives and ISO 9660 Level 1/2 filesystems.
4. **Immutable Base & Optional Writable Sync-Back:** Freshly packed archives default to `read_only = true`. Single-volume writable drives (`USB/HDD/SD`, non-ISO) can later be updated in place via Sync-Back (`read_only = false`).

---

## 2. Archive, Vault & `.coldshelf/` Directory Layouts

### 2.1 Single-Volume Archive Layout
```text
<archive_root>/
├── coldshelf.toml                   # Mandatory manifest (always at volume root)
├── .coldshelf/
│   ├── checksums.b3                 # Per-file BLAKE3 manifest for all game payload files
│   ├── volumes.b3                   # Per-chunk BLAKE3 manifest across all volumes
│   ├── store_snapshot/              # Preserved native store manifest files (when applicable)
│   ├── artwork/                     # Optional embedded artwork (cover/hero/logo/icon assets)
│   ├── extras/                      # Optional sanitized extras (manuals, maps, screenshots, saves)
│   └── parity/                      # Optional Reed-Solomon GF(2^8) bit-rot protection
│       ├── parity_meta.json         # Parity layout, shard geometry & payload BLAKE3 hashes
│       ├── shard_p000.rs            # Systematic RS parity shard 0
│       └── ...                      # Additional shards up to shard_p{m-1:03}.rs
└── payload/
    └── data.tar.zst                 # Renamed from .001 when single-volume has 1 chunk
```

### 2.2 Multi-Volume Archive Layout (`USB/SD` Splits or `Disk1.iso` .. `DiskN.iso`)

Every volume MUST contain a `coldshelf.toml` at its root so ColdShelf can identify which game, archive UUID, and volume index (`index` of `total`) a newly inserted drive or mounted disc belongs to.

- **Volume 1 (`index = 1`):** Holds `coldshelf.toml`, `.coldshelf/{checksums.b3, volumes.b3, store_snapshot/, [artwork/], [extras/], [parity/]}`, and `payload/data.tar.zst.001` ... chunk subset.
- **Volume `k` (`2 <= k <= N`):** Holds `coldshelf.toml` (same `archive_id`, `index = k`, `total = N`), optional volume-local `.coldshelf/parity/`, and sequential continuation chunks in `payload/`.

> **Stream Concatenation Rule:** Concatenating `data.tar.zst.001 || data.tar.zst.002 || ... || data.tar.zst.M` in strict numeric order yields the exact original `.tar.zst` byte stream whose BLAKE3 digest equals `archive.stream_blake3`.

### 2.3 Multi-Game Vault Layout (`coldshelf-vault.toml`, `VAULT_SPEC_VERSION = "1.2"`)

A writable external medium may hold multiple independent game archives side-by-side under `games/<slug>/` alongside a root `coldshelf-vault.toml` index:

```text
<vault_root>/
├── coldshelf-vault.toml             # Root vault index (`spec_version = "1.2"`)
└── games/
    ├── <game-slug-1>/               # Self-contained standard ColdShelf Volume 1 directory
    │   ├── coldshelf.toml
    │   ├── .coldshelf/
    │   └── payload/
    └── <game-slug-2>/
        ├── coldshelf.toml
        ├── .coldshelf/
        └── payload/
```

**`coldshelf-vault.toml` Schema (`snake_case` TOML):**
- Root keys: `spec_version` (`"1.2"`), `vault_id` (UUID), `vault_label` (`string`), `created_at` (RFC 3339 UTC), `updated_at` (RFC 3339 UTC), `created_by` (`string`, e.g. `"coldshelf-core/0.28.0"`).
- `[[games]]` (`VaultGameRecord`): `archive_id`, `title`, `store` (`StoreKind`), `store_app_id`, `build_version`, `rel_dir` (e.g. `"games/<slug>"`), `original_size_bytes` (`u64`), `compressed_size_bytes` (`u64`), `archived_at` (RFC 3339 UTC).
- **Append / Update / Removal Semantics:**
  - Appending games packs each title directly into `games/<slug>/` (resolving slug collisions with numeric suffixes or reusing an existing `(store, store_app_id)` directory cleanly via `resolve_game_rel_dir`), then atomically updates `coldshelf-vault.toml`.
  - Removing a game (`remove_game_from_vault`) deletes `[[games]]` entry by `archive_id` and removes its `rel_dir` folder while keeping sibling games untouched.

---

## 3. Formal `coldshelf.toml` Schema

- **Supported `spec_version` Values:** Emitter writes `"1.0"`. Readers accept `"1.0"` and `"1.1"`.
- **Casing Note:** Root sections `[game]`, `[archive]`, `[volume]`, `[[volume.chunks]]`, and `[store_manifest]` use `snake_case`. Elements inside `[extensions]` (`ExtraFileEntry`) serialize using `camelCase` via `#[serde(rename_all = "camelCase")]`.

### 3.1 Field Specification

| Section / Key | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `spec_version` | `string` | Yes | `"1.0"` on emit; readers accept `"1.0"` or `"1.1"`. |
| `archive_id` | `string` | Yes | UUID v4 shared by all volumes of the same archive run. |
| `created_at` | `string` | Yes | UTC RFC 3339 timestamp. |
| `created_by` | `string` | Yes | Producer identifier (e.g. `"coldshelf-core/0.28.0"`). |
| **`[game]`** | | | |
| `game.title` | `string` | Yes | Human-readable game title. |
| `game.store` | `string` | Yes | Exact `StoreKind` slug: `"steam"`, `"gog"`, `"epic"`, `"amazon"`, `"ea"`, `"ubisoft"`, `"xbox"`, `"playstation"`, or `"manual"`. *(Note: `"playstation"` is cloud catalog-only and blocked from archival; `"xbox"` is blocked for protected UWP/`WindowsApps` packages.)* |
| `game.store_app_id` | `string` | Yes | Store ID or manual slug. |
| `game.build_version` | `string` | Yes | Store build/version identifier or `"unknown"`. |
| `game.executable_rel_path` | `string \| omitted` | No | Optional POSIX relative path to primary game executable. |
| `game.original_install_dir` | `string` | Yes | Original folder name (e.g. `"Portal 2"`). |
| `game.platform` | `string` | Yes | `"windows"` or `"linux"`. |
| **`[archive]`** | | | |
| `archive.original_size_bytes` | `u64` | Yes | Uncompressed payload size in bytes. |
| `archive.compressed_size_bytes` | `u64` | Yes | Compressed payload size in bytes across all volumes. |
| `archive.file_count` | `u64` | Yes | Count of regular files inside the tar stream. |
| `archive.compression_algo` | `string` | Yes | `"zstd"`. |
| `archive.compression_level` | `i32` | Yes | Actual Zstd level used. New archives automatically select from `1`, `3`, `6`, and `9`; older archives may contain levels `1..=19`. |
| `archive.checksum_algo` | `string` | Yes | `"blake3"`. |
| `archive.stream_blake3` | `string` | Yes | 64-char lowercase hex BLAKE3 digest of the full concatenated `.tar.zst` stream. |
| `archive.read_only` | `bool` | Yes | `true` on initial archive; set to `false` when updated via writable Sync-Back. |
| **`[volume]`** | | | |
| `volume.index` | `u32` | Yes | 1-based volume index (`1 <= index <= total`). |
| `volume.total` | `u32` | Yes | Total volume count (`>= 1`). |
| `volume.media_preset` | `string` | Yes | `"single_drive"`, `"cd_700"`, `"dvd5"`, `"dvd9"`, `"bd25"`, `"bd50"`, or `"custom"`. |
| **`[[volume.chunks]]`** | | | Ordered payload chunks located on this volume. |
| `path` | `string` | Yes | Volume-relative POSIX path (`"payload/data.tar.zst"` or `"payload/data.tar.zst.001"`, ...). |
| `size_bytes` | `u64` | Yes | Byte size of the chunk file. |
| `blake3` | `string` | Yes | 64-char lowercase hex BLAKE3 digest of the chunk file. |
| **`[store_manifest]`** | | | |
| `store_manifest.format` | `string` | Yes | Exact `StoreManifestFormat`: `"steam_acf"`, `"gog_info"`, `"epic_item"`, `"amazon_sqlite"`, `"ea_installer"`, `"ubisoft_connect"`, `"xbox_catalog"`, `"playstation_catalog"`, or `"manual_none"`. |
| `store_manifest.snapshot_files` | `string[]` | Yes | Filenames stored inside `.coldshelf/store_snapshot/`. |
| `[store_manifest.metadata]` | `table<string,string>` | Yes | Key-value snapshot for store restoration. |
| **`[extensions]`** | `table` | No | Optional namespace (`#[serde(default)]`). Contains `extras` and optional structured `save_sets`. |
| `extensions.extras[].relativePath` | `string` | No | Path inside volume root (e.g. `".coldshelf/extras/manual.pdf"`). |
| `extensions.extras[].fileName` | `string` | No | Sanitized filename stored in `.coldshelf/extras/`. |
| `extensions.extras[].sizeBytes` | `u64` | No | Byte size of the extra file. |
| `extensions.extras[].mimeType` | `string` | No | Detected MIME type (e.g. `"application/pdf"`, `"image/png"`, `"text/plain; charset=utf-8"`). |
| `extensions.extras[].blake3` | `string` | No | 64-char lowercase hex BLAKE3 digest of the extra file. |
| `extensions.extras[].note` | `string` | No | User-supplied note stored with an extra; absent in older archives. A folder note is attached to each flattened file. |
| `extensions.save_sets[].source` | `string` | No | User-selected source path, for display only; never used automatically as a restore destination. |
| `extensions.save_sets[].is_directory` | `bool` | No | Whether the selected source was a directory. |
| `extensions.save_sets[].files[].relative_path` | `string` | No | POSIX-style path relative to the selected directory, or the selected file's name. |
| `extensions.save_sets[].files[].extra_path` | `string` | No | Volume 1 `.coldshelf/extras/save-<uuid>.bin` entry, indexed by `extensions.extras` with byte size and BLAKE3. |

---

## 4. Checksums & `.coldshelf/` Internal Metadata

### 4.1 `.coldshelf/checksums.b3` & `.coldshelf/volumes.b3`
Both use UTF-8 with `\n` line endings, sorted lexicographically by relative path in standard `b3sum` format (`<64-hex-digest><two spaces><posix-relative-path>`):
- Paths MUST use forward slashes (`/`) with no leading `./`, `/`, or `..` segments.
- `checksums.b3` hashes every regular file inside the game payload relative to the install root.
- `volumes.b3` hashes every payload chunk relative to the volume root.

### 4.2 `.coldshelf/artwork/` & `.coldshelf/extras/`
- `.coldshelf/artwork/` stores embedded cover/hero/logo artwork assets associated with the archived game (automatically preserved across writable Sync-Back runs).
- `.coldshelf/extras/` holds optional user-attached manuals, maps, screenshots, or save archives whose filenames are sanitized against path traversal (`sanitize_extra_filename`), deduplicated on collision, and indexed in `[extensions].extras`.
- Notes are entered before archiving and stored in Volume 1's manifest, including in ISO archives. A noted empty folder is represented by a text extra containing its note. Existing archives are readable but cannot be edited in place.
- Structured save sets preserve file-to-extra mappings without flattening the restore paths. Save restoration verifies every selected extra, requires an explicit destination and confirmation, and copies existing conflicts into a safety directory; displaced originals remain there as well. Installation requires a target filesystem supporting hard links and refuses to replace a newly created destination. A failed or interrupted restore can be partial. Save sets are limited to 10,000 files and 10 GiB per selected source; links, empty sources and nonportable names are rejected. Empty subdirectories are not retained. Legacy extras lack this mapping and are not treated as restorable save sets. Sync-Back rejects archives with structured save sets rather than discarding them.

### 4.3 `.coldshelf/parity/` — Systematic Reed-Solomon Bit-Rot Protection

When parity protection is enabled (`redundancy_pct` clamped to `5..=100`):
- **Finite Field & Coding Parameters:** Systematic Cauchy Reed-Solomon matrix over **`GF(2^8)`** with AES/ISO-18004 primitive polynomial **`0x11D`** (`x^8 + x^4 + x^3 + x^2 + 1`).
- **Shard & Stripe Geometry:**
  - Data shard count: `k = (total_data_bytes as usize).clamp(1, DEFAULT_DATA_SHARDS)` where `DEFAULT_DATA_SHARDS = 16`.
  - Parity shard count: `m = ((k * pct).div_ceil(100)).clamp(2, 64)` (`k + m <= 255`).
  - Logical stripe / processing parameters: `DEFAULT_STRIPE_BYTES = 4 MiB` (`k + m <= 32`) or `SMALL_STRIPE_BYTES = 2 MiB`, processed across `SUBBLOCK_BYTES = 64 KiB` slices.
  - Parity shard files are named `shard_p{idx:03}.rs` (`shard_p000.rs`, `shard_p001.rs`, ...).
- **`parity_meta.json` Schema (`camelCase` JSON):**
  - `version` (`u32`)
  - `redundancyPct` (`u8`)
  - `dataShards` (`usize`, `k`)
  - `parityShards` (`usize`, `m`)
  - `shardSizeBytes` (`usize`)
  - `totalDataBytes` (`u64`)
  - `payloadFiles` (`[{ relativePath, sizeBytes, blake3 }]`)
  - `dataBlockHashes` (`string[]`, BLAKE3 per block/shard)
  - `parityBlockHashes` (`string[]`, BLAKE3 per parity shard)
- **Verification & Autonomous Repair:** `scan_shelf_health` classifies volumes as `healthy`, `damaged_repairable` (number of corrupted data + parity shards <= `m`), `damaged_unrepairable` (> `m` damaged shards), or `no_parity_data`. `repair_shelf_volume` solves erased shards via Gaussian inversion over `GF(2^8)` and rewrites repaired payload chunks/parity files.

---

## 5. Media Presets, Budgets & Split ISO Format

### 5.1 Usable Payload Budgets (`MediaPreset::usable_payload_bytes`)

Optical presets reserve headroom for ISO 9660/Joliet/Rock Ridge metadata, `coldshelf.toml`, and `.coldshelf/`:

| Preset ID | Display Label | Usable Payload Budget per Volume | Max Single Chunk |
| :--- | :--- | :--- | :--- |
| `cd_700` | CD-R (700 MB) | `665 MiB` (`697_303_040` B) | `665 MiB` |
| `dvd5` | DVD-R / DVD+R (4.7 GB) | `4,400 MiB` (`4_613_734_400` B) | `2 GiB` |
| `dvd9` | DVD-R DL (8.5 GB) | `8,050 MiB` (`8_441_036_800` B) | `2 GiB` |
| `bd25` | BD-R (25 GB) | `23,700 MiB` (`24_851_251_200` B) | `2 GiB` |
| `bd50` | BD-R DL (50 GB) | `47,500 MiB` (`49_807_360_000` B) | `2 GiB` |
| `custom` | User-Defined | Custom volume budget | `min(budget, 2 GiB)` |
| `single_drive` | USB / SD / External HDD/SSD | Full free budget in 1 volume | `2 GiB` (FAT32 safe) |

### 5.2 Split ISO Naming & Filesystem Rules
1. **Filenames:** `<output_dir>/<slug>/Disk1.iso`, `Disk2.iso`, ..., `DiskN.iso` (strictly read-only optical images).
2. **ISO Format:** Pure-Rust ISO 9660 with **Joliet** (Windows UTF-16 names) and **Rock Ridge** (POSIX/Linux dot-directories `.coldshelf` and deep paths).
3. **Volume ID:** `COLDSHELF_D01`, `COLDSHELF_D02`, ..., `COLDSHELF_D99` (uppercase ASCII `<= 32` chars).

---

## 6. Smart Media Advisor Algorithm

Before archiving or planning a Multi-Game Vault bundle, `coldshelf-core::advisor` estimates compressed footprint accurately using bounded multi-offset sampling:

1. **Bounded Sample Set:** Walk the game directory, then sample:
   - Top **`32`** largest files (`TOP_LARGEST_SAMPLED = 32`) plus **`16`** uniformly stratified remaining files (`STRATIFIED_SAMPLED = 16`).
   - Up to **`128 KiB`** (`SLICE_BYTES`) per offset across file boundaries, capped at **`16 MiB`** total bytes read (`MAX_TOTAL_SAMPLE_READ_BYTES = 16 MiB`).
2. **Safety Margin & Incompressibility Guard:**
   - Compress sampled buffers with Zstd; if `base_ratio < 0.96`, apply a `+12%` upper-bound safety margin (`SAFETY_MARGIN_FACTOR = 1.12`) plus `MIN_OVERHEAD_MARGIN_BYTES` (`16 MiB`), clamped to the uncompressed ceiling.
   - If `base_ratio >= 0.96`, mark `is_mostly_incompressible = true` and skip redundant overhead inflation beyond metadata margin.
3. **Device & Optical Fit Evaluation:** Emits `originalBytes`, `fileCount`, `estimatedCompressedBytes`, `estimatedRatio`, `isMostlyIncompressible`, ranked `recommendations` (`single_drive` + optical disc tiers), and connected removable drive Best-Fit candidates (`recommend_best_fit`).

---

## 7. Writable Media Sync-Back Rules

In-place incremental/delta synchronization (`coldshelf-core::syncback`) updates an existing archive without destroying its identity:
- **Eligibility Constraints:**
  - Rejects `.iso` targets (ISO images are immutable).
  - Rejects multi-volume archives (`volume.total > 1`).
  - Rejects non-archivable titles (PlayStation, protected UWP Xbox packages) and validates the writable removable volume or local fixed-disk archive subfolder (`assert_eligible_archive_target`) on live GUI runs.
- **Atomic Staging & Preservation:**
  - Packs the live install into `<parent_dir>/.coldshelf_sync_stage_<archive_id>`.
  - Preserves existing `.coldshelf/artwork/` assets before swapping `.coldshelf/`, `payload/`, and `coldshelf.toml`.
  - Preserves the original `archive_id` and sets `archive.read_only = false`.
  - Regenerates `.coldshelf/parity/` shards automatically if `parity_redundancy_pct` is supplied or an existing `parity_meta.json` was present.

---

## 8. Verification, Restore Protocol & Target Resolver

1. **Verification & Streaming Extraction (`restore/`):**
   - Validates `coldshelf.toml` (`spec_version` in `{"1.0", "1.1"}`) starting at Volume 1 (loading `.coldshelf/checksums.b3`, `volumes.b3`, and `store_snapshot/`).
   - Verifies each chunk's length and BLAKE3 digest while streaming chunks continuously into `zstd -> tar`.
   - Emits a volume-swap request (`archiveId`, `nextVolumeIndex`) when crossing `volume.index < volume.total` and resumes seamlessly upon confirmation.
   - Verifies full `archive.stream_blake3` and every extracted file against `checksums.b3`, rejecting absolute paths, `..` traversal, or out-of-root symlinks.
2. **Restore Target Resolver (`restore::target_resolver`):**
   - Sanitizes `original_install_dir` (`sanitize_install_dir_name`) and rejects metadata-only directories (e.g. Steam `depotcache` or Xbox system folders).
   - Ranks candidate store library roots from live store configs & fixed-drive scans:
     - **Steam:** `libraryfolders.vdf` / Windows registry (`steam_vdf` -> `<root>/steamapps/common/<dir>`)
     - **GOG:** GOG Galaxy DB/registry (`gog_galaxy`)
     - **Epic:** `Manifests/*.item` (`epic_manifest`)
     - **Amazon:** SQLite install DB (`amazon_sqlite`)
     - **EA / Origin:** Registry & `<root>` library scan (`ea_registry`, skipping `__Installer`)
     - **Ubisoft Connect:** Registry & `uplay_install.state` scan (`ubisoft_registry`)
     - **Xbox:** `.GamingRoot` / `XboxGames` scan (`xbox_gaming_root`) for readable GDK folders (`Manual`/`PlayStation` fall back to settings or fixed-drive `Games`).
3. **Post-Restore Store Registration (`restore::store_register`):**
   - Dispatches store-specific post-restore hooks (e.g., copying `appmanifest_<appid>.acf` into `steamapps/` with `steam://validate/<appid>` guidance, GOG/Epic/Amazon/EA/Ubisoft/Xbox/Manual adapter actions).
4. **Durable Interrupted Restore Recovery (`restore::recovery`):**
   - **Preflight (`RestoreRecoveryPreflight`):** Read-only inspection of destination existence, filesystem type, hard-link support, read-only mounts, network/virtual filesystems (`cifs`, `smb*`, `nfs*`, `sshfs`, `webdav`, `rclone`, `9p`, `virtiofs`), same-filesystem staging eligibility, and available vs required space (`InsufficientSpace` aborts before modifying the destination).
   - **Recovery Strategies (`RestoreRecoveryStrategy`):** `backup_and_rollback` (default when supported; rejects unsupported/cross-filesystem targets with `UnsupportedRecovery`) or `direct_replace_no_rollback` (explicitly allows direct replacement on unsupported filesystems while recording `recovery_supported = false`).
   - **Durable Operation State & Workspace:** Persists `<app_data>/restore-operations/<uuid>.json` (atomic `NamedTempFile` + `sync_all()` + directory sync, protected by `<uuid>.lock`) across `preparing -> staging -> staged_verified -> installing -> registering -> completed | failed | rolling_back`. Before mutating any destination file, stages verified files in `.coldshelf-op-<uuid>/stage/`, records `plan.json` (original file presence, sizes, BLAKE3 digests <= 64 MiB for games and all save files, created subdirectories, and Steam `.acf` store backups), and backs up replaced originals into `.coldshelf-op-<uuid>/backup/` (and `store_backup/`).
   - **Rollback & Resume Invariants:** `rollback_restore_operation` marks `rolling_back` idempotently, restores backed-up originals (verifying `original_blake3` when recorded), deletes only newly created files and empty created directories (preserving all unrelated files), and retains backup/journal/safety copies if rollback fails (`RecoveryFailed`). `resume_restore_operation` pre-verifies all staged/partially installed files against `expected_blake3` before continuing installation (or re-stages from source for pre-plan game operations). Physical hardware power-loss write-cache durability depends on the host OS and storage controller.

---

## 9. Print Studio Physical Sheet Geometry (A4 300 DPI Vector PDF)

`coldshelf-core::print_studio` renders identical geometry across the frontend SVG canvas and backend 300 DPI vector PDF exporter (using embedded/system TrueType DejaVu fonts + QR matrix encoding `coldshelf://archive/<archive_id>` or `coldshelf://<game_key>`):

| Template (`BoxArtTemplate`) | A4 Orientation (`pageWidth x pageHeight mm`) | Trim Area (`mm`) | Spine (`mm`) | Front / Back Panels (`mm`) | Bleed (`mm`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `bluray_case` | Landscape (`297 x 210`) | `273 x 161` | `14.0` | `129.5` / `129.5` | `3.0` |
| `dvd_case` | Landscape (`297 x 210`) | `273 x 183` | `14.0` | `129.5` / `129.5` | `3.0` |
| `cd_jewel` | Portrait (`210 x 297`) | `150 x 252` | `6.5` | `120.0` / `137.0` | `3.0` |
| `game_card` | Portrait (`210 x 297`) | `126 x 88` | `0.0` | `63.0` / `63.0` | `3.0` |
| `papercraft_insert` | Landscape (`297 x 210`) | `265.75 x 155.3` *(default disc and 0.45 mm stock; variable)* | `3.1` *(default; variable)* | Two `126 x 126` disc panels; `8 mm` tab and `12 mm` end flaps | `0.0` |
| `sticker_sheet` | Portrait (`210 x 297`) | `176 x 238` | `0.0` | `84.0` / `84.0` | `2.0` |

### 9.1 1:1 Physical Case Geometry, Modular Media Holders, Scene IR & Binary STL Export (Phase 2.14–2.15)
- **Standard-size optical media:** CD, DVD and Blu-ray use a nominal `120 mm` disc diameter, `1.2 mm` thickness and `15 mm` center hole ([disc dimensions](https://www.cdrom2go.com/cd-dvd-blu-ray-disc-dimensions)). Mini discs are outside this model's scope.
- **Packaging reference sizes:** The modeled CD jewel case and its `120 × 120 mm` booklet and `150 × 118 mm` tray card are nominal sizes; real packaging varies ([CD dimensions](https://orphiq.com/resources/what-is-the-size-of-a-cd-case)). DVD cases are commonly `135 × 190 × 14 mm`, while Blu-ray thickness varies by region and manufacturer ([case dimensions](https://getmovieshelf.app/tools/case-dimensions/)). These examples do not certify fit with every commercially manufactured case.
- **Single Source of Truth (`coldshelf-core::print_studio::physical_specs` -> `PhysicalSpecsCatalog` + `src/types/generated/physical-specs.json`):**
  - Exported deterministically via `ipc_contract` (`physical-specs.json` + `PHYSICAL_SPECS`) with automated `< 0.01 mm` drift verification so 2D SVG, 3D Three.js, A4 PDF, and 1:1 binary STL share identical millimeter dimensions.
  - **Blu-ray Case:** `135.0 × 171.0 × 14.0 mm` (`wall >= 1.8 mm`, `back = 7.0`, `front = 7.0`, `wrap = 273 × 161 mm`).
  - **Standard DVD Case:** `135.0 × 190.0 × 14.0 mm` (`wall >= 1.8 mm`, `back = 7.0`, `front = 7.0`, `wrap = 273 × 183 mm`).
  - **CD Jewel Case:** `142.0 × 125.0 × 10.4 mm` (`wall >= 1.6 mm`, `back = 6.4`, `front = 4.0`, `booklet = 120 × 120 mm`, `inlay = 150 × 118 mm`, `disc_radius = 60.0 mm`).
  - **Folded Collector Game Card:** Two attached `63.0 × 88.0 mm` rectangular panels; fold the printed faces outward and glue the unprinted faces. The 3D card shows two sheet layers, without adhesive thickness.
  - **Book-style Papercraft Sleeve:** Disc panels are `126 × 126 mm` for a `120 mm` disc; other media use `100 × 112 mm` panels. Stock thickness is adjustable from `0.1` to `1.0 mm` (default `0.45 mm`). The main spine is `media thickness + 2 × stock thickness + 1 mm`; the return and end-flap gussets are one stock thickness narrower. A tapered tab inserts through a cut slit; a separate printed band holds small media. Cut solid lines, score dashed lines, fold end flaps and cover, then tuck the tab. Use a separate soft disc sleeve, verify printer compatibility and test the fit physically. The 3D animation is geometric, not a material or contact simulation.
  - **Sticker Sheet:** `210.0 × 297.0 mm` (`trim = 176.0 × 238.0 mm`, `bleed = 2.0 mm`, 6 die-cut zones for USB Spine A/B, MicroSD A/B, and Disc/Case Seal A/B).
- **Single-Source Vector Scene IR (`coldshelf-core::print_studio::scene` -> `BoxArtScene`):**
  - `build_box_art_scene(&design, &options)` computes all panel clip regions (`ScenePanelRegion`), interactive framing hit targets (`SceneInteractiveSlot`), and ordered pure vector primitives (`ScenePrimitive`: `Rect`, `RoundedRect`, `Circle`, `Line`, `DashedLine`, `Polygon`, `ClippedImage`, `TextLine`, `QrMatrix`, `StoreBadge`, `CalibrationRuler`, `CropMark`) once in Rust.
  - `includePrintMarks: true` renders full A4 sheets with template-specific cut/fold marks, an optional 50mm calibration ruler and outer-margin credit. The papercraft sheet uses its cut outline instead of crop marks. `includePrintMarks: false` emits panel/disc textures rasterized via SVG-to-Canvas for `THREE.CanvasTexture`.
- **Adapter-mode Media Holders (`MediaHolderKind`) & Tolerances:**
  - `optical_disc`: `122.0 mm` recessed disc cavity (`120.0 mm` disc, `1.2 mm` thick) + `14.7 mm` 6-petal spring-flex rosette hub (`15.0 mm` disc hole).
  - `micro_sd`: `11.5 × 15.4 × 1.5 mm` pocket (`11.0 × 15.0 × 1.0 mm` card, `+0.5/+0.4 mm` clearance) + thumb scoop + optional secondary backup slot (`±9.5 mm` tray / `±10.0 mm` papercraft).
  - `full_sd`: `24.6 × 32.6 × 2.6 mm` pocket (`24.0 × 32.0 × 2.1 mm` card, `+0.6 mm` clearance) + `3.5 mm` corner chamfer + finger-pull cutout.
  - `modular_usb`: Selectable `usb_a` (`12.5 × 5.0 × 12.0 mm`) or `usb_c` (`8.9 × 3.1 × 7.5 mm`) connector dock + parametric cradle (`12..30 × 4..15 × 18..75 mm`, `+0.4 mm` clearance, `0.35 mm` spring-grip ribs).
- **Binary STL (`coldshelf-core::print_studio::stl` & `coldshelf export-stl`):**
  - STL uses IEEE-754 little-endian binary format (`84 + 50 × N` bytes), millimeters and Z-up bed alignment. Adapter mode exports one STL. Full case mode exports three separate STLs: the supplied hub-free case body with an added shared support-free 45° dovetail rail, the supplied lid, and a media-specific holder. 3MF output is disabled. Supplied nominal closed dimensions are CD `142 × 125 × 10 mm`, DVD `135 × 190 × 14 mm`, and Blu-ray `135 × 170 × 14 mm`.
  - The replaceable holder supports an optical disc, MicroSD, SD, or dimension-driven USB-A/USB-C cradle inside the hub-free `0°–180°` RealJewel-based shell. The case floor carries a centered `16.0 mm` support-free male 45° dovetail rail (`5.0 mm` base width at `Z = 1.4 mm` flaring to `9.0 mm` at `Z = 3.4 mm`). All four holders share a thick solid female 45° dovetail base (`X = -7.2..+7.2 mm`, `Y = -12.0..+12.0 mm`, `Z = 0.0..3.2 mm`), open from `-Y` and closed at `+Y = +8.3 mm` by a solid rear stop wall, with a `5.70 mm` bottom entry (`0.35 mm` horizontal clearance per side) flaring at 45° to `9.70 mm` across `Z = 2.0..2.30 mm` (`0.30 mm` ceiling clearance), leaving a `0.90 mm` solid roof and `>= 2.35 mm` side walls with zero overhangs or supports. The optical disc holder centers a 6-petal spring-flex rosette (`14.7 mm` nominal hub for a `15.0 mm` disc hole) with slots starting above the solid base. Sliding SD and MicroSD pockets measure `24.65 × 32.40 × 2.60 mm` and `11.35 × 15.40 × 1.30 mm`, respectively. The SD rails start `3.5 mm` behind the entry, which has a `6.5 mm` radius finger cutout, and its centered stop is `6.0 mm` wide and `0.15 mm` high; MicroSD retains full-length rails. The open-bottom USB frame (`left_inner = 7.8 mm`) places its `1.6 mm` left outer wall (`X = 6.2..7.8 mm`) so that it fuses solidly at full `Z = 0.0..3.2 mm` height into the dovetail base (`X = 6.2..7.2 mm`), without cutting into the channel or USB cavity. USB bodies are limited to `30 × 75 mm` (within the `R = 60.5 mm` disc circle) and thicknesses of `6.1 mm` (CD), `10.1 mm` (Blu-ray), or `10.1 mm` (DVD); connector dimensions can require less. A size whose holder exceeds the selected case's closed inner depth returns an error. Body and lid preserve the supplied hub-free mesh geometry with the original snap-fit hinge retained. Print each STL flat and separately without supports, verifying sliced layers, dovetail slide clearance, hinge engagement, and media retention with test prints. Physical printability, retention force, and durability have not been validated; the 3D preview is not a material stress simulation.
  - Headless CLI parity via `coldshelf export-stl --template <bluray|dvd|cd_jewel> --holder <optical_disc|micro_sd|full_sd|modular_usb> --mode <adapter|full_case> [--usb-connector <usb_a|usb_c>] [--usb-dims <WxTxL>] [--output <path>] [--json]`.

---

## 10. Independent Versioned Save Backup Format (`coldshelf-save-backup.toml` v1.0)

Independent save backups live outside game archives under `<root>/<game-slug>/<YYYYMMDDTHHMMSSZ>-<short-uuid>/` (defaulting to `<app_config_dir>/coldshelf/save_backups` and configurable via `AppSettings.saveBackupsDir`), staged via `.tmp-<uuid>` and committed atomically:

- **`files/save-<uuid>.bin`:** Unencrypted byte-for-byte copies of verified save files (`<= 10,000` files and `<= 10 GiB` per source; symlinks/reparse points, empty directories, and unsafe relative names rejected).
- **`coldshelf-save-backup.toml` (`spec_version = "1.0"`):**
  - `spec_version`, `backup_id` (UUID), `created_at` (RFC 3339 UTC), `created_by`, `game_key`, `game_title`, `store`, `store_app_id`, optional `label` (max 200 chars).
  - `[[save_sets]]`: `source` (informational only), `is_directory`, and `[[save_sets.files]]` entries (`relative_path`, `payload_path` = `"files/save-<uuid>.bin"`, `size_bytes`, `blake3` 64-char hex digest).
- Restoration uses the same preview-token, BLAKE3 verification, safety-copy, displaced-original retention, hard-link installation, and local cloud-conflict inspection (`CloudConflictReport`) rules as archive save-set restoration. Versions are immutable and retained until explicitly deleted by the user.

### 10.1 Save Discovery Store Coverage & Local Cloud-Conflict Analysis (`CloudConflictReport`)

- **Store-Specific & Heuristic Save Discovery:** In addition to the bundled offline Ludusavi manifest (normalized for `™`/`®` and Ubisoft `<root>` paths), save discovery inspects Steam (`steam_userdata_remote`), Ubisoft Connect (`ubisoft_savegames`), GOG Galaxy (`gog_galaxy_storage`), Xbox / Microsoft Store (`xbox_wgs`, `xbox_roaming_state` under `<LocalAppData>/Packages/<Identity>_*/`), EA (`documents_ea`, `documents_bioware`), Epic (`epic_launcher_saves`), in-game folders (`game_directory`), Windows (`Saved Games`, `Documents`, `My Games`, `AppData/Roaming`, `LocalAppData/Saved/SaveGames`, `LocalLow`, 1-level `LocalLow/<developer>`), and Linux XDG (`xdg_data`, `xdg_config`). All suggestions remain `"confidence": "candidate"` until confirmed by the user. Wine/Proton prefixes and Windows Registry entries remain unsupported and emit `unsupported_entries`.
- **`SaveRestorePreview.cloudReport` (`CloudConflictReport`):**
  - `riskLevel`: `"high" | "medium" | "unknown"` derived from local signals only.
  - `remoteServerChecked`: **always `false`** — ColdShelf never queries Steam, Ubisoft, Epic, Xbox, EA, GOG, or OneDrive remote servers; saves updated elsewhere that have not synced to this PC cannot be seen.
  - `cloudClientRunning`: active local launcher/sync process detected via `sysinfo` when relevant to the destination/store (`Steam Client`, `Ubisoft Connect`, `Epic Games Launcher`, `EA app`, `GOG Galaxy`, `Xbox Gaming Services`, `Microsoft OneDrive`).
  - `signals` (`CloudConflictSignal[]`): read-only local signals including `steam_remote_cache`, `steam_auto_cloud`, `steam_pending_sync` (non-`1` `syncstate` in `remotecache.vdf`), `steam_cloud_enabled` (`CloudEnabled=1` in `localconfig.vdf`), `ubisoft_cloud_sync_enabled` (`syncsavegames: true`), `ubisoft_pending_sync` (`.upload`/`.metadata` files), `xbox_wgs_container` (`SystemAppData/wgs` / `containers.index`), `onedrive_folder`, `cloud_filter_attribute` (Windows NTFS Cloud Filter / offline attributes inspected via `symlink_metadata`), `nextcloud_folder`, `dropbox_folder`, `ludusavi_cloud_known`, `steam_userdata_path_hint`, and `store_client_running`.
  - Restoration requires an explicit user choice: acknowledge the risk checkbox to confirm overwriting the destination, or select **"Restore to a separate folder instead"** (`onChooseSeparateTarget`) to preview and restore safely without modifying cloud-tracked folders.

---

## 11. Application Data Backup Format (`.coldshelf-backup` v1), Retention Invariants & Optional Encryption Evaluation

Application data backups capture ColdShelf's local catalog and preferences as a standalone, atomic, integrity-checked archive (`*.coldshelf-backup`, `formatVersion = 1`).

### 11.1 Container Layout, Scope & Exclusions

- **Archive Container:** Standard Zstd-compressed POSIX/GNU `tar` archive containing:
  - `catalog.sqlite`: Consistent `VACUUM INTO` snapshot of the SQLite catalog (including committed WAL data; checked with `PRAGMA quick_check` and an explicit allowed-schema table/trigger allowlist).
  - `settings.json`: Sanitized `AppSettings` JSON with `linkedAccounts` cleared, `scheduledBackupDir = null`, and `scheduledBackupRetention.enabled = false`.
  - `personal_artwork/<blake3>.<ext>`: Content-addressed custom cover/hero images referenced by `personal_games` and `personal_game_history` (`<= 10 MiB` each; PNG/JPEG/WebP header + BLAKE3 hash + dimension verified).
  - `manifest.json`: `BackupManifest` (`formatVersion: 1`, `files: BTreeMap<String, { size, blake3 }>`).
- **Bounded Limits & Safety:** Maximum `512 MiB` catalog, `10 MiB` per artwork asset, `4 MiB` settings, `1 MiB` manifest, `2 GiB` total uncompressed payload, and `10,000` entries; non-regular entries (symlinks/hardlinks/devices) and backslash paths are rejected. Existing destination files are never overwritten (`persist_noclobber`).
- **Explicit Scope Distinction:**
  - **Included (Application Data):** SQLite catalog (`owned_games`, `shelf_archives`, `remembered_archive_locations`, `archive_verification_history`, `offline_play_attestations`, `personal_games`, `personal_game_history`, `local_game_activity`, `verified_save_locations`, `print_designs`, `dedup_exclusions`), application settings, and personal artwork + history.
  - **Excluded:** Game installation files, physical game archives (`coldshelf.toml` / vaults / ISOs), game save files and independent save backups (`coldshelf-save-backup.toml`), store account links (`linkedAccounts`), OAuth tokens, cookies, webview sessions, and OS-keyring credentials.
- **Unencrypted Format (v1):** `.coldshelf-backup` `formatVersion = 1` files are **NOT encrypted** (`BackupEncryptionState::Unencrypted`). No UI, metadata, or documentation may imply that v1 backups are encrypted or password-protected.

### 11.2 Scheduled Backup Naming, Space Pre-Checks & Retention Safety Invariants

- **Scheduled Filename Format:** `ColdShelf-<YYYYMMDDTHHMMSSZ>-<uuid>.coldshelf-backup` (strict 16-char UTC timestamp + valid UUIDv4).
- **Last-Success vs Last-Attempt Separation:** The last verified successful backup pointer lives in `scheduled-backup.json`; attempt timestamps, pruning metrics, and errors live separately in `scheduled-backup-state.json`. A failed backup attempt never overwrites `scheduled-backup.json` or removes older backups.
- **Free-Space Pre-Checks:** Manual backup creation, scheduled backups, and pre-launch restoration check `try_free_bytes_for_path` against estimated data size plus `16 MiB` safety headroom before writing staging/output files. Unmeasurable space (`None`) is never treated as zero; scheduled settings warn below `1 GiB` (`LOW_SPACE_WARNING_BYTES`) and distinguish insufficient-space errors separately.
- **Opt-In Retention Policy (`ScheduledBackupRetentionPolicy`):**
  - Automatic deletion is **disabled by default** (`enabled: false`, `maxCount: null`, `maxAgeDays: null`) and is reset to `enabled: false` whenever scheduled backups are disabled or application data is restored.
  - Enabling retention requires explicit user configuration (`maxCount >= 1` and/or `maxAgeDays >= 1`), a dry-run preview (`RetentionPreview`), and explicit confirmation.
  - Retention only evaluates regular files strictly matching `ColdShelf-<YYYYMMDDTHHMMSSZ>-<uuid>.coldshelf-backup` inside the configured folder; manual backups, safety backups (`before-restore-*.coldshelf-backup`), symlinks, and unrelated files are never touched.
  - Age comparison uses strict inequality (`now - created_at > max_age_days * 86_400`), preserving exact-boundary and future-dated entries.
  - **Recoverable Preservation Floor:** Retention always pins at least one verified recoverable backup (`application_backup::inspect` passes). If the newest backup(s) fail verification, the newest older verified backup is rescued and a warning is recorded; if zero backups pass verification, deletion is aborted completely.

### 11.3 Optional Encryption & Safe Key Handling Evaluation (Design Gate for Future v2)

Before implementing encrypted application backups in a future format version (`formatVersion >= 2`), ColdShelf evaluated three key-management models against the constraints of unattended 24-hour scheduled backups and cold-storage disaster recovery:

| Option | Mechanism | Key Availability for Unattended Scheduled Backups | Disaster Recovery Risk (New/Reinstalled OS) | Assessment |
| :--- | :--- | :--- | :--- | :--- |
| **A. Symmetric Passphrase** (`Argon2id + AES-256-GCM / XChaCha20-Poly1305`) | User passphrase derives symmetric key per archive | Requires caching key/passphrase in OS keyring or prompting every 24 h | High if passphrase is forgotten or keyring wiped on OS loss | Good for manual exports; poor ergonomics for unattended schedules unless paired with Option B |
| **B. Asymmetric Recipient (`age` / X25519) + Offline Recovery Kit** | Encrypt unattended backups using stored **public key** only; decrypt requires private identity / recovery passphrase | **Full unattended support** without storing the decryption secret in settings or backup files | Recoverable on a fresh PC if the user prints/saves the offline recovery kit during setup | **Recommended** for scheduled + manual v2 encryption |
| **C. OS-Keyring-Only Random Key** | Random 256-bit key stored solely in Windows Credential Manager / Linux Secret Service | Unattended works while OS user profile is intact | **Unacceptable self-lockout risk** when OS disk fails or Windows/Linux is reinstalled (the exact scenario backups exist for) | **Rejected** unless exported into an offline recovery kit |

- **Current Status & Decision Gates:** Encryption is **not implemented in v1**. Any future v2 encrypted format must: (1) use an explicit authenticated header (`formatVersion >= 2`, algorithm tag, non-malleable chunk/stream authentication via `aes-gcm` or `age`); (2) never store private decryption keys inside the backup or plain `settings.json`; (3) never block unattended scheduled backups with unexpected modal prompts or silently fall back to unencrypted output; and (4) require verified export/test of the offline recovery key before enabling encrypted scheduled backups.


---

## 12. Independent Copies, External Sync Folders & NAS / Network Storage Evaluation

### 12.1 Local vs. Remote Verification Boundary

ColdShelf performs all archive discovery, manifest checks, and BLAKE3 payload verification strictly on local paths and locally mounted hardware volumes:

| Operation / Signal | What ColdShelf Actually Verifies Locally | What Remains Unverified / External-Client Dependent |
| :--- | :--- | :--- |
| **Connected Removable Device Copy** (`CopyStorageKind::RemovableDevice`) | Owning USB/SD/MMC/FireWire partition (`StorageEligibility::EligibleRemovable`), `coldshelf.toml` / `coldshelf-vault.toml` identity (`archive_id`, `volume.index == 1`), and historical payload verification timestamp (`archive_verification_history`). | Whether the device is physically stored offsite or undamaged since its last verification (`StaleHistorical` flagged after `90` days). |
| **Registered Local Folder Copy** (`CopyStorageKind::LocalFixedFolder`) | Local directory manifest/vault identity up to depth 4 and canonical path matching; flags `same_volume_copies` when multiple copies share one mounted volume. | Physical independence (two folders on the same SSD/HDD do not survive a single drive failure). |
| **Local Sync Folder Copy** (`CopyStorageKind::LocalSyncFolder`) | Local path/marker/cloud-filter signals (`Nextcloud / ownCloud`, `Microsoft OneDrive`, `Dropbox`, `Google Drive`, `iCloud Drive`, `Syncthing`, `Proton Drive`, Windows NTFS cloud attributes without file hydration) and local manifest/verification history (`remoteVerified` is **always `false`**). | Remote upload completion, remote server retention, server-side bit-rot, sync queue errors, partial placeholder hydration, or external-client sync conflicts. |
| **Remembered Archive Location** (`RememberedArchiveLocation`) | Point-in-time canonical path resolution (`Matching`), missing/disconnected media (`Unavailable`), or archive ID mismatch/symlink drift (`Changed`), plus `CopyVerificationStatus` (`NeverVerified`, `VerifiedHistorical`, `StaleHistorical > 90d`). | Disconnected drives cannot have manifests or payloads checked while offline; records remain until explicitly forgotten (which deletes only the catalog row). |
| **Network / Virtual Share Path** (`CopyStorageKind::NetworkOrVirtual`) | UNC prefixes (`\\server\share`, `\\?\UNC\...`), `OsDriveType::Remote`, `BlockedNetworkOrVirtual`, and network filesystems (`cifs`, `smb*`, `nfs*`, `sshfs`, `webdav`, `rclone`, `9p`, `virtiofs`, `afpfs`). | Remote server durability, link stability, transfer atomicity, and current payload integrity (`remoteVerified` is **always `false`**). |

### 12.2 NAS / Network Storage & Cross-Device Workflow Evaluation

ColdShelf intentionally blocks direct network/virtual mounts (`StorageEligibility::BlockedNetworkOrVirtual` and UNC paths) as archive write targets (`assert_eligible_archive_target`). Evaluating direct NAS/network storage and multi-PC workflows surfaces four distinct risk areas:

1. **Filesystem & Protocol Semantics:**
   - SMB/CIFS, NFS, SSHFS, and WebDAV vary widely in `fsync` durability, atomic rename behavior across open handles, sparse/seek semantics, filename case sensitivity, and NTFS/POSIX permission mapping.
   - `RestoreRecoveryPreflight` (`crates/coldshelf-core/src/restore/recovery.rs`) explicitly rejects network/virtual filesystems for `backup_and_rollback` because cross-host hard links and atomic rollback guarantees do not hold reliably over network mounts.
2. **Interrupted Transfers & Silent Corruption:**
   - Multi-gigabyte `tar + zstd` chunks written directly over Wi-Fi/SMB/NFS are exposed to connection drops, router/sleep interruptions, SMB opportunistic-lock timeouts, and server write-cache loss.
   - Any future direct-NAS write path would require staging into a local/remote `.tmp-<id>` directory, explicit remote read-back BLAKE3 verification after flush, and resumable chunk commits rather than assuming POSIX write success implies durable remote storage.
3. **Cross-Device Conflict Handling:**
   - Live SQLite databases (`catalog.sqlite` in `WAL` mode) and active `restore-operations/` journals **must never** reside on synced folders or shared NAS mounts accessed by multiple PCs simultaneously, as concurrent WAL/SHM locking across SMB/sync clients causes database corruption or conflicted-copy splits.
   - Cross-device sharing of game archives must treat each PC's `catalog.sqlite` as independent local state: archives copied onto a NAS or synced folder are discovered/reconciled read-only or transferred via `.coldshelf-backup` / `.coldshelf` archives with explicit manifest + BLAKE3 checks.
4. **Trust Boundaries & Credentials:**
   - Direct OS-mounted shares rely on OS-level SMB/NFS/SSHFS sessions and transport encryption (e.g., SMB 3 encryption, SSH/SFTP, TLS WebDAV); ColdShelf does not store NAS credentials or manage network mounts.
   - Users relying on Nextcloud/OneDrive/Dropbox/Syncthing to replicate a registered local folder depend entirely on that external sync client for authentication, transport security, hydration, and remote conflict resolution.

- **Current Status & Decision Gates:** Direct NAS/network write targets remain **disabled** (`BlockedNetworkOrVirtual`). Before enabling any future direct-NAS workflow, ColdShelf must: (1) implement chunk-level `.tmp` staging with mandatory post-write remote BLAKE3 read-back verification; (2) enforce `direct_replace_no_rollback` / non-atomic-mount warnings for network targets; (3) keep `catalog.sqlite` strictly local per host; and (4) validate against real SMB3 and NFSv4 test shares as documented in [MANUAL_TESTING.md](./MANUAL_TESTING.md).

---

## 13. Archive Health Dashboard & Optional Periodic Verification

### 13.1 Explicit Health States (Unverified Never Counts as Healthy)

The Archive Health Dashboard (`ArchiveHealthDashboard.tsx`) and background periodic verification engine (`src-tauri/src/periodic_verification.rs`) strictly distinguish checked health states and never promote an unchecked or offline archive to `Healthy`:

| State / Outcome | Meaning & Preconditions | Modifies Archive? |
| :--- | :--- | :--- |
| **`Healthy`** (`healthy`) | Full BLAKE3 payload verification succeeded (`verify_archive`) AND directory-volume Reed-Solomon parity scan (`scan_shelf_health`) confirmed `Healthy`. | No |
| **`VerifiedNoParity`** (`verified_no_parity`) | Full BLAKE3 payload verification succeeded (`verify_archive`), without positive parity verification (`include_parity_scan == false`, `ShelfHealthStatus::NoParityData`, or `.iso` volume). Kept explicitly distinct from `Healthy`. | No |
| **`Unverified`** (Dashboard UI state) | Archive is accessible and has all conventional siblings present, but has no recorded `archive_verification_history` entry. Never counted in `Healthy`. | No |
| **`UnavailableMedia`** (`unavailable_media`) | Archive path / `coldshelf.toml` / `.iso` is missing or disconnected at check time. Historical `last_archive_verification_fallback` timestamp is preserved without implying current health. | No |
| **`MissingVolumes`** (`missing_volumes`) | Volume 1 is accessible, `volume_count > 1`, and `discover_sibling_volumes` reports missing indices in conventional sibling locations. | No |
| **`DamagedRepairable`** (`damaged_repairable`) | Reed-Solomon parity scan detected corruption within available parity redundancy. Eligible only for explicit, confirmed single-volume in-place repair (`repair_shelf_volume_cmd`), followed by a post-repair re-scan. Unrelated archives are never touched. | Only after explicit repair confirmation |
| **`DamagedUnrepairable`** (`damaged_unrepairable`) | Damage exceeds available Reed-Solomon parity shards; repair action is intentionally withheld. | No |
| **`VerificationFailed` / `IdentityChanged`** | `verify_archive` failed or the manifest `archive_id` changed at the cataloged location. Verification timestamp is not updated. | No |

### 13.2 Optional Periodic Verification Constraints

- **Explicit Opt-In (`PeriodicVerificationPolicy`):** Disabled by default (`enabled: false`, `intervalDays: 30`, `maxArchivesPerRun: 3`, `includeParityScan: false`). Enabling in **Settings → General → Periodic archive verification** requires explicit confirmation and clearly discloses CPU/disk I/O impact and offline-media handling.
- **Bounded Batching & Fair Rotation:** Each pass sorts cataloged archives oldest-verified / never-verified first (`last_archive_verification_fallback`), flags `UnavailableMedia`, `IdentityChanged`, and `MissingVolumes` without burning payload-I/O quota, and verifies at most `maxArchivesPerRun` accessible complete archives per pass (`deferredCount` tracks remaining archives).
- **Active-Job Deferral & Restore Safety:** Automatic passes defer (`deferredReason: "active_jobs"`) whenever archive, vault, or restore jobs hold active cancellation tokens (`AppState::has_active_jobs`), hold an exclusive lock (`periodic-verification.lock`), persist state atomically (`periodic-verification-state.json`), and reset `periodicVerification.enabled = false` during application backup creation and restoration.
