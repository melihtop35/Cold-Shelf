<div align="center">
  <img src="./assets/brand/coldshelf-logo.svg" alt="ColdShelf Logo" width="96" height="96" />
  <h1>ColdShelf</h1>
  <p><strong>Digital-to-Physical Game Preservation &amp; Cold Storage Studio</strong></p>
  <p>Archive your installed PC games onto physical media you own &mdash; USB flash drives, MicroSD cards, external HDDs/SSDs, or split burn-ready optical ISOs &mdash; with Zstd compression, BLAKE3 integrity, Reed-Solomon bit-rot recovery, and 300 DPI printable box art.</p>
</div>

---

## Why ColdShelf Instead of Copying Game Folders to an HDD?

| Capability | Raw Folder Copy to HDD | **ColdShelf Cold Storage** |
| :--- | :--- | :--- |
| **Storage Efficiency** | Uncompressed raw bytes (`1.0x`) | Streaming `tar` + **Zstd** compression (`1`–`19`) with pre-flight size &amp; entropy estimation |
| **Integrity &amp; Bit-Rot Protection** | Silent corruption goes undetected until a file fails | Whole-stream, per-chunk, and per-file **BLAKE3** checksums + optional **Reed-Solomon `GF(2^8)`** parity shards (`--parity`) for self-healing recovery |
| **Store Re-Registration** | Manual library hunting &amp; broken launcher detection | Preserves `.coldshelf/store_snapshot/` and regenerates native manifests (`appmanifest_<appid>.acf`, `steam://validate`, GOG/Epic/Manual) |
| **Multi-Game Media Packing** | Manual trial-and-error folder math | **Multi-Game Vault (`coldshelf-vault.toml`)** &amp; **Smart Bundle Planner** (0/1 Knapsack Space Maximizer, Series/Studio affinity, Max Game Count) |
| **FAT32 &amp; Optical Media Ready** | Fails on `> 4 GiB` files on FAT32 or optical discs | Automatic `<= 2 GiB` FAT32/ISO-safe chunk splitting + pure-Rust **ISO 9660 / Joliet** (`Disk1.iso`, `Disk2.iso`, &hellip;) |
| **Physical Shelf Experience** | Anonymous folders on a drive | **Keyless 3-tier metadata &amp; artwork**, **300 DPI A4 Box Art PDF Studio**, 3D Virtual Shelf, Media Inserted Ritual, and In-Box Extras |
| **Decades-Long Recoverability** | Depends on proprietary software | **Digital Legacy** format: open `TOML`, `tar`, `zstd`, and `b3sum`-compatible manifests recoverable with `coldshelf-cli` or standard UNIX tools |

---

## Supported Stores &amp; Physical Media

### Store Adapters (100% Clean-Room, Cross-Platform)

| Store | Discovery &amp; Metadata | Restore &amp; Re-Registration |
| :--- | :--- | :--- |
| **Steam** | `libraryfolders.vdf` + `appmanifest_*.acf` (Windows Registry &amp; Linux/Steam Deck paths) | Restores into `<library>/steamapps/common/`, regenerates `.acf`, triggers `steam://validate/<appid>` |
| **GOG** | `goggame-*.info` + Windows Registry / standard GOG roots | Self-contained DRM-free standalone restore |
| **Epic Games** | `LauncherInstalled.dat`, `.item`, and `.egstore` manifests | Restores files with `.egstore` snapshot preservation &amp; import guidance |
| **Amazon Games** | Read-only local SQLite (`GameInstallInfo.sqlite` / `ProductDetails.sqlite`) | Standalone folder restore with preserved launch metadata |
| **Manual / DRM-Free** | Arbitrary local folder with custom title, executable path, and version tag | Direct folder restore with launch executable summary |

> **Out of Scope:** Xbox / Microsoft Store / UWP encrypted packages are intentionally excluded.

### Supported Storage Media &amp; Formats

- **USB Flash Drives &amp; MicroSD Cards** (including strict OS-level bus/partition policy blocking accidental writes to internal NVMe/SATA drives, EFI System Partitions, and Recovery partitions)
- **External USB/Thunderbolt HDDs &amp; SSDs** (Single-Game Archives or Multi-Game Vaults)
- **Burn-Ready Split Optical ISOs** (`CD-700`, `DVD-5`, `DVD-9`, `BD-25`, `BD-50`, or `Custom` MiB budgets emitting `Disk1.iso`, `Disk2.iso`, &hellip; without requiring a physical burner at pack time)

---

## Key Features

- **Cold Storage + Zstd + BLAKE3:** Streaming `tar -> zstd -> blake3` archiver with `<= 2 GiB` chunking, cooperative cancellation, and full `checksums.b3` / `volumes.b3` verification.
- **Multi-Game Vault &amp; Smart Bundle Planner:** Pack multiple games onto one physical drive under `coldshelf-vault.toml` using quantized 0/1 Knapsack optimization, developer/publisher/series affinity clustering, and atomic vault updates.
- **Keyless Universal Metadata Engine:** 3-tier resolution (`Local Steam/Store Caches -> Keyless Steam Store Search & Public CDN -> Keyless GOG Public Catalog`, with optional SteamGridDB keyring override) cached in local SQLite.
- **Reed-Solomon `GF(2^8)` Bit-Rot Protection:** Parallelized, bounded-memory Cauchy Reed-Solomon parity generation (`shard_pXXX.rs`) + `coldshelf health --repair` bit-rot recovery.
- **300 DPI A4 Print Studio:** Pure-Rust PDF 1.4 generator outputting PS4/PS5 Blu-ray, Standard DVD, CD Jewel, and 6-up USB/MicroSD/Disc sticker sheets with crop marks, spine fold lines, and embedded cover art.
- **Tactile Hardware Vault Console UI:** React 19 + TypeScript + Tailwind CSS v4 studio with adaptive `mouse | keyboard | gamepad` HUD footer, `Q/E` (`LB/RB`) tab navigation, 3D Virtual Shelf inspector, Media Inserted Ritual overlay, and full **EN / TR** localization.

---

## Standalone `coldshelf-cli` Quickstart

All preservation, verification, and restore workflows run headlessly via `coldshelf-cli` (`coldshelf`) with zero GUI dependency:

```bash
# 1. Scan installed games (human table or machine-readable JSON)
coldshelf scan
coldshelf scan --json

# 2. Classify connected storage drives (read-only) & get Best-Fit advice
coldshelf storage
coldshelf advise "/path/to/game"
coldshelf recommend "/path/to/game"

# 3. Pack a game to removable media with 10% Reed-Solomon parity & extras
coldshelf pack "/path/to/game" -o "/mnt/usb/ColdShelf/my-game" --parity 10 --extra manual.pdf

# 4. Or emit burn-ready split optical ISOs (e.g., DVD-9)
coldshelf pack "/path/to/game" -o "./iso-out" --preset dvd9 --iso

# 5. Plan & pack a Multi-Game Vault on a removable drive
coldshelf plan-vault --drive E:\
coldshelf pack-vault -o "E:\ColdShelfVaults\collection" --label "Vault #01" --source "/path/game1" --source "/path/game2"

# 6. Verify integrity, check bit-rot health, repair, or restore back to SSD
coldshelf verify "/mnt/usb/ColdShelf/my-game"
coldshelf health "/mnt/usb/ColdShelf/my-game" --repair
coldshelf restore "/mnt/usb/ColdShelf/my-game" --target "/ssd/Games/my-game"

# 7. Generate a 300 DPI A4 printable case wrap PDF
coldshelf print-case --template bluray --title "My Game" --store steam --app-id 620 --fetch-art -o case.pdf
```

---

## Developer Build Instructions

### Prerequisites
- **Node.js** 20+ and `npm`
- **Rust** stable toolchain via [`rustup`](https://rustup.rs/)
- **Windows:** Visual Studio 2022 Build Tools (*"Desktop development with C++"*) and Microsoft Edge WebView2
- **Linux / Steam Deck:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`, `libssl-dev`, `pkg-config`, `libsecret-1-dev`

### Local Commands

```bash
# Install frontend dependencies
npm ci

# Frontend type-check, tests (user flows + i18n parity), and production bundle
npm run typecheck
npm test
npm run build

# Rust workspace tests (unit, integration, parity, IPC contract), Clippy, and build
cargo test --workspace -j 1
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace

# Run Tauri v2 desktop application in dev mode or build production binary
npm run tauri dev
npm run tauri build
```

### Docker Verification (Linux Container)

```bash
docker compose build
docker compose run --rm dev sh -c "npm run typecheck && npm test && npm run build && cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings"
```

---

## Documentation

- [SPEC.md](./SPEC.md) &mdash; Archive format specification (`coldshelf.toml` v1.0/v1.1, `coldshelf-vault.toml` v1.2, `checksums.b3`, 2 GiB chunking, split ISO layout)
- [ARCHITECTURE.md](./ARCHITECTURE.md) &mdash; Crate &amp; module boundaries, Tauri IPC contracts, clean-room store adapters, and Zero-Hardcoding Law
- [ROADMAP.md](./ROADMAP.md) &mdash; Phased project roadmap (Phases 0&ndash;3)
- [PROGRESS.md](./PROGRESS.md) &mdash; Chronological engineering log, benchmarks, and verification history

---

## Licensing &amp; Contributing

ColdShelf is currently **Source-Available (All Rights Reserved &mdash; Contribution Only)** under [LICENSE](./LICENSE). You may view, fork, and compile the repository locally to develop and submit Pull Requests to the official upstream repository; redistribution of source or binaries without permission is prohibited until the planned v1.0 open-source transition.

All contributions are governed by [CONTRIBUTING.md](./CONTRIBUTING.md), including the **Contributor License Grant**, the **Clean-Room Implementation Policy**, and the **Zero-Hardcoding Engineering Law**.
