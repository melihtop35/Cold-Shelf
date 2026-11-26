# ColdShelf Archive & Multi-Volume Format Specification (`SPEC.md`)

**Specification Version:** `1.2` (backward-compatible extension over `1.0`/`1.1`)  
**Status:** Active for Phase 0–2.6 Implementation  

---

## 1. Design Goals & Digital Legacy Guarantees

ColdShelf archives are designed around **long-term Digital Legacy recoverability**:

1. **Zero Proprietary Containers:** Every archive uses standard POSIX `tar` (USTAR/PAX), standard `zstd` framing, standard `BLAKE3` hex digests, and human-readable UTF-8 `TOML` (`coldshelf.toml`). Even without ColdShelf installed decades from now, a user can verify files with `b3sum` and extract the game with `zstd -d` + `tar -xf`.
2. **Media-Agnostic & Multi-Volume:** The exact same archive layout works on a 128 GB USB flash drive, a MicroSD card, an external HDD/SSD, or split optical ISO images (`Disk1.iso`, `Disk2.iso`, ...).
3. **FAT32 & ISO 9660 4 GiB Safety:** Individual payload chunk files are capped at **2 GiB (`2_147_483_648` bytes)** by default so every volume remains compatible with FAT32 flash drives and ISO 9660 Level 1/2 filesystems without hitting the 4 GiB single-file ceiling.
4. **Immutable Read-Only Base:** Phase 1 archives are read-only snapshots (`read_only = true`). Official stores handle post-restore license verification and delta patches.

---

## 2. Self-Contained Archive Directory Layout

### 2.1 Single-Volume Archive Layout
```text
<archive_root>/
├── coldshelf.toml                   # Mandatory manifest (always at volume root)
├── .coldshelf/
│   ├── checksums.b3                 # Per-file BLAKE3 manifest for all game files
│   ├── volumes.b3                   # Per-chunk BLAKE3 manifest across all volumes
│   └── store_snapshot/              # Optional preserved store files (e.g. appmanifest_440.acf)
└── payload/
    └── data.tar.zst                 # Single chunk (if <= 2 GiB), OR .001, .002, ...
```

### 2.2 Multi-Volume Archive Layout (USB/SD Splits or `Disk1.iso` .. `DiskN.iso`)

Every volume MUST contain a `coldshelf.toml` at its root so ColdShelf can identify which game, archive UUID, and volume index (`index` of `total`) a newly inserted drive or disc belongs to.

**Volume 1 (`index = 1`):**
```text
<volume_1_root>/
├── coldshelf.toml                   # Volume 1 manifest (index = 1, total = N)
├── .coldshelf/
│   ├── checksums.b3                 # Full game file checksums (always on Volume 1)
│   ├── volumes.b3                   # Full multi-volume chunk checksums (always on Volume 1)
│   ├── store_snapshot/              # Preserved store manifest files (always on Volume 1)
│   ├── artwork/                     # Optional cached cover/hero/logo art (Phase 2.3)
│   ├── parity/                      # Optional Reed-Solomon GF(2^8) parity shards (Phase 2.4)
│   └── extras/                      # Optional user-included manuals, maps, screenshots, save zips (v1.1 / Phase 2.5)
└── payload/
    ├── data.tar.zst.001
    └── data.tar.zst.002             # One or more <= 2 GiB chunks fitting this volume
```

**Volume `k` (`2 <= k <= N`):**
```text
<volume_k_root>/
├── coldshelf.toml                   # Volume k manifest (same archive_id, index = k, total = N)
└── payload/
    ├── data.tar.zst.003
    └── data.tar.zst.004             # Sequential chunk continuation
```

> **Stream Concatenation Rule:** Concatenating `data.tar.zst.001 || data.tar.zst.002 || ... || data.tar.zst.M` in strict numeric order produces the exact original single `tar.zst` byte stream. Its whole-stream BLAKE3 digest equals `archive.stream_blake3`.

### 2.3 Multi-Game Vault Layout (`coldshelf-vault.toml`, v1.2 Extension)

A writable physical drive (USB, MicroSD, external HDD/SSD) may also serve as a **Multi-Game Vault ("Raf Kasası")** holding multiple independent ColdShelf game archives side-by-side without overwriting existing titles:

```text
<vault_root>/
├── coldshelf-vault.toml             # Root vault index manifest (`spec_version = "1.2"`)
└── games/
    ├── half-life/                   # Self-contained standard ColdShelf Volume 1 layout
    │   ├── coldshelf.toml
    │   ├── .coldshelf/
    │   └── payload/
    └── the-coma-recut/
        ├── coldshelf.toml
        ├── .coldshelf/
        └── payload/
```

- **Atomic Appending:** Adding new games writes each sub-archive inside `games/<slug>/` using the identical v1.0/v1.1 `coldshelf.toml` format (so single-game `verify`, `restore`, `health`, and `sync-back` work unchanged per folder), then atomically replaces `coldshelf-vault.toml`.
- **Single-Game Compatibility:** Root single-game archives (`coldshelf.toml` at `<drive_root>/`) remain 100% supported and unchanged.

---

## 3. Formal `coldshelf.toml` Schema (`spec_version = "1.0"`)

All keys use `snake_case`. Timestamps use UTC RFC 3339. Byte counts are unsigned 64-bit integers. Forward-compatibility rule: v1.0 readers MUST ignore unknown keys under `[extensions]` without failing.

### 3.1 Field Specification

| Section / Key | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `spec_version` | `string` | Yes | Must be `"1.0"` for this specification. |
| `archive_id` | `string` | Yes | UUID v4 linking all volumes of the same archive run. |
| `created_at` | `string` | Yes | UTC RFC 3339 timestamp (e.g. `"2026-11-26T12:00:00Z"`). |
| `created_by` | `string` | Yes | Tool identifier & version (e.g. `"coldshelf-core/0.1.0"`). |
| **`[game]`** | | | |
| `game.title` | `string` | Yes | Human-readable game title. |
| `game.store` | `string` | Yes | One of `"steam"`, `"gog"`, `"epic"`, `"amazon"`, `"manual"`. |
| `game.store_app_id` | `string` | Yes | Store ID (e.g. Steam AppID `"620"`), or `"manual"`/slug for manual folders. |
| `game.build_version` | `string` | Yes | Store build ID, version tag, or `"unknown"`. |
| `game.executable_rel_path` | `string \| omitted` | No | Optional POSIX relative path to primary executable inside install dir. |
| `game.original_install_dir` | `string` | Yes | Original folder name (e.g. `"Portal 2"`), never an absolute user path with PII unless manual fallback. |
| `game.platform` | `string` | Yes | Source OS target: `"windows"` or `"linux"`. |
| **`[archive]`** | | | |
| `archive.original_size_bytes` | `u64` | Yes | Total uncompressed size of archived game files in bytes. |
| `archive.compressed_size_bytes` | `u64` | Yes | Total compressed payload bytes across all volumes. |
| `archive.file_count` | `u64` | Yes | Total regular files archived inside the tar stream. |
| `archive.compression_algo` | `string` | Yes | Must be `"zstd"` in v1.0. |
| `archive.compression_level` | `i32` | Yes | Zstd compression level used (typically `1`..`19`, default `6`). |
| `archive.checksum_algo` | `string` | Yes | Must be `"blake3"` in v1.0. |
| `archive.stream_blake3` | `string` | Yes | 64-char lowercase hex BLAKE3 digest of the full concatenated `.tar.zst` stream. |
| `archive.read_only` | `bool` | Yes | `true` for immutable base archives (v1.0 default). |
| **`[volume]`** | | | |
| `volume.index` | `u32` | Yes | 1-based index of this volume (`1 <= index <= total`). |
| `volume.total` | `u32` | Yes | Total number of volumes in this archive (`>= 1`). |
| `volume.media_preset` | `string` | Yes | One of `"single_drive"`, `"cd_700"`, `"dvd5"`, `"dvd9"`, `"bd25"`, `"bd50"`, `"custom"`. |
| **`[[volume.chunks]]`** | | | Ordered list of payload chunks stored on **this** volume. |
| `path` | `string` | Yes | Relative POSIX path from volume root (e.g. `"payload/data.tar.zst.001"`). |
| `size_bytes` | `u64` | Yes | Exact byte length of this chunk file. |
| `blake3` | `string` | Yes | 64-char lowercase hex BLAKE3 digest of this chunk file. |
| **`[store_manifest]`** | | | |
| `store_manifest.format` | `string` | Yes | One of `"steam_acf"`, `"gog_info"`, `"epic_item"`, `"amazon_sqlite"`, `"manual_none"`. |
| `store_manifest.snapshot_files` | `string[]` | Yes | Relative paths inside `.coldshelf/store_snapshot/` (empty array if none). |
| `[store_manifest.metadata]` | `table<string,string>` | Yes | Key-value snapshot for store restoration (e.g. Steam `appid`, `installdir`, `buildid`). |
| **`[extensions]`** | `table` | No | Optional v1.1+ extension namespace (e.g. `[[extensions.extras]]` for `.coldshelf/extras/` entries: `relative_path`, `file_name`, `size_bytes`, `mime_type`, `blake3`). |

### 3.2 Concrete Example (`coldshelf.toml`)

```toml
spec_version = "1.0"
archive_id = "f47ac10b-58cc-4372-a567-0e02b2c3d479"
created_at = "2026-11-26T12:00:00Z"
created_by = "coldshelf-core/0.1.0"

[game]
title = "Portal 2"
store = "steam"
store_app_id = "620"
build_version = "14289103"
executable_rel_path = "portal2.exe"
original_install_dir = "Portal 2"
platform = "windows"

[archive]
original_size_bytes = 12345678901
compressed_size_bytes = 7516192768
file_count = 1482
compression_algo = "zstd"
compression_level = 6
checksum_algo = "blake3"
stream_blake3 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
read_only = true

[volume]
index = 1
total = 2
media_preset = "dvd5"

[[volume.chunks]]
path = "payload/data.tar.zst.001"
size_bytes = 2147483648
blake3 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[volume.chunks]]
path = "payload/data.tar.zst.002"
size_bytes = 2147483648
blake3 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

[store_manifest]
format = "steam_acf"
snapshot_files = ["appmanifest_620.acf"]

[store_manifest.metadata]
appid = "620"
installdir = "Portal 2"
buildid = "14289103"
```

---

## 4. Checksum Manifest Format (`.coldshelf/checksums.b3` & `volumes.b3`)

Both files use UTF-8 with LF (`\n`) line endings, sorted lexicographically by relative path, matching standard `b3sum` CLI output (`<64-hex-digest><two spaces><posix-relative-path>`):

```text
9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08  bin/client.dll
4e07408562bedb8b60ce05c1decfe3ad16b72230967de01f640b7e4729b49fce  portal2.exe
```

- Paths MUST use forward slashes (`/`) with no leading `./` or `/`, and MUST NOT contain `..` path traversal segments.
- On `checksums.b3`, paths are relative to the restored game root directory.
- On `volumes.b3`, paths are relative to the volume root (`payload/data.tar.zst.001`, etc.).

---

## 5. Media Presets & Split ISO Specification

### 5.1 Standard Media Capacities & Usable Payload Budgets

Optical discs and flash media require filesystem metadata overhead (ISO 9660 + Joliet/Rock Ridge tables, `coldshelf.toml`, `.coldshelf/`). ColdShelf reserves safety headroom per preset:

| Preset ID | Display Label | Nominal Capacity | Usable Payload Budget per Volume | Max Single Chunk |
| :--- | :--- | :--- | :--- | :--- |
| `cd_700` | CD-R (700 MB) | 700 MB | `665 MiB` (`697_303_040` B) | `665 MiB` |
| `dvd5` | DVD-R / DVD+R (4.7 GB) | 4.7 GB (4,700,000,000 B) | `4,400 MiB` (`4_613_734_400` B) | `2 GiB` |
| `dvd9` | DVD-R DL (8.5 GB) | 8.5 GB (8,500,000,000 B) | `8,050 MiB` (`8_441_036_800` B) | `2 GiB` |
| `bd25` | BD-R (25 GB) | 25 GB (25,000,000,000 B) | `23,700 MiB` (`24_851_251_200` B) | `2 GiB` |
| `bd50` | BD-R DL (50 GB) | 50 GB (50,000,000,000 B) | `47,500 MiB` (`49_807_360_000` B) | `2 GiB` |
| `custom` | Custom Volume Size | User-defined | `custom_bytes - 32 MiB` (min `64 MiB`) | `min(budget, 2 GiB)` |
| `single_drive` | Single Drive (USB/SD/HDD) | Unlimited / Target Free Space | Full archive in 1 volume | `2 GiB` (FAT32 safe) |

### 5.2 Split ISO Naming & Filesystem Rules

1. **Output Folder & Filenames:** Given `<output_dir>` and sanitized game slug `<slug>`, Split ISO mode emits:
   - `<output_dir>/<slug>/Disk1.iso`
   - `<output_dir>/<slug>/Disk2.iso`
   - ...
   - `<output_dir>/<slug>/DiskN.iso`
2. **ISO Filesystem Format:** Pure-Rust ISO 9660 image with **Joliet** (UTF-16 filenames up to 64+ chars for Windows) and **Rock Ridge** (POSIX names, deep directories, dot-directories `.coldshelf` for Linux/Steam Deck).
3. **Volume Identifier:** `COLDSHELF_D01`, `COLDSHELF_D02`, ..., `COLDSHELF_D99` (uppercase ASCII <= 32 chars).
4. **No Physical Optical Drive Required:** Split ISOs are written directly as standard `.iso` files ready for any OS burner or virtual mount.

---

## 6. Smart Media Advisor Algorithm

Before packing, `coldshelf-core` evaluates total directory size and estimates Zstd compressibility:

1. **Walk & Classify:** Traverse the game directory, summing uncompressed bytes and categorizing extensions into rough compressibility tiers (e.g., high-entropy `.pak`/`.bik`/`.mp4`/`.ogg`/`.zip` vs compressible `.exe`/`.dll`/`.json`/`.xml`/`.txt`/`.bmp`/`.wav`).
2. **Stratified Sampling:** Sample up to `32 MiB` (e.g. up to 64 files x 512 KiB slices across directories) compressed in-memory with `zstd` at level `1` (plus adjustment curve for selected target level).
3. **Output:** Emit `original_bytes`, `estimated_compressed_bytes` (plus conservative upper bound `+8%` margin), `estimated_ratio`, and ranked media recommendations:
   - Optical tiers: `cd_700`, `dvd5`, `dvd9`, `bd25`, `bd50` with exact disc counts (`N x DVD-5`).
   - Flash/HDD tiers: `8 GB`, `16 GB`, `32 GB`, `64 GB`, `128 GB`, `256 GB`, `512 GB`, `1 TB+`.

---

## 7. Verification & Multi-Volume Restore Protocol

1. **Discovery:** Any directory, removable drive root, or mounted ISO containing `coldshelf.toml` at its root is recognized as a ColdShelf volume.
2. **Pre-Restore Validation:**
   - Parse `coldshelf.toml`, confirm `spec_version` is supported (`"1.0"` or `"1.1"`).
   - Require Volume 1 first (to read `.coldshelf/checksums.b3`, `.coldshelf/volumes.b3`, and `store_snapshot/`), or prompt the user to insert `Disk 1` / `Volume 1` if another disc was inserted first.
3. **Streaming Verification & Extraction:**
   - Verify each chunk's `size_bytes` and `blake3` before feeding it into the streaming `zstd -> tar` decoder.
   - When the end of Volume `k` is reached (`k < total`), pause cleanly, emit a volume-swap request (`archive_id`, `next_volume_index = k + 1`), wait for user confirmation or auto-detected mount matching `archive_id` and `volume.index == k + 1`, and resume the byte stream seamlessly.
   - Verify the complete stream digest against `archive.stream_blake3`.
   - Verify extracted game files against `.coldshelf/checksums.b3`.
   - Reject any archive tar entry containing absolute paths, `..` traversal, or unsafe symlink targets outside the destination directory.
4. **Store Injection:** Apply store-specific registration per [ARCHITECTURE.md](./ARCHITECTURE.md) (Steam `.acf` + `steam://validate/<appid>`, GOG self-contained folder, Epic manifest registration/guidance, Manual shortcut metadata).
