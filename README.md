<div align="center">
  <img src="./assets/brand/coldshelf-logo.svg" alt="ColdShelf Logo" width="96" height="96" />
  <h1>ColdShelf</h1>
  <p><strong>Digital-to-Physical Game Preservation &amp; Cold Storage Studio</strong></p>
  <p>Created and maintained by <a href="https://meganss.com.tr"><strong>meganss</strong></a> (<code>meganss.com.tr</code>)</p>
  <p>Archive your installed PC games onto physical media you own &mdash; USB flash drives, MicroSD/SD cards, external HDDs/SSDs, or split burn-ready optical ISOs &mdash; with multi-threaded Zstd compression, BLAKE3 integrity, Reed-Solomon bit-rot recovery, unified 300 DPI box art printing, and 1:1 3D-printable STL hardware cases.</p>
</div>

---

## Why ColdShelf Instead of Copying Game Folders to an HDD?

| Capability | Raw Folder Copy to HDD | **ColdShelf Cold Storage** |
| :--- | :--- | :--- |
| **Storage Efficiency** | Uncompressed raw bytes (`1.0x`) | Streaming `tar` + **Zstd (`zstdmt`)** compression (`1`&ndash;`19`) with pre-flight size &amp; entropy estimation |
| **Integrity &amp; Bit-Rot Protection** | Silent corruption goes undetected until a file fails | Whole-stream, per-chunk, and per-file **BLAKE3** checksums + parallel **Reed-Solomon `GF(2^8)`** parity shards (`747+ MiB/s`, `&lt;200 MiB RAM`) for self-healing recovery |
| **Store Re-Registration** | Manual library hunting &amp; broken launcher detection | Preserves `.coldshelf/store_snapshot/` and regenerates native manifests (`appmanifest_<appid>.acf`, `steam://validate`, GOG/Epic/Amazon/EA/Ubisoft/Xbox/Manual) |
| **Multi-Game Media Packing** | Manual trial-and-error folder math | **Multi-Game Vault ("Raf Kasas&#305;", `coldshelf-vault.toml`)** &amp; zero-hardcoding **Smart Bundle Planner** (0/1 Knapsack Space Maximizer, Series/Studio affinity, Max Game Count) |
| **FAT32 &amp; Optical Media Ready** | Fails on `&gt; 4 GiB` files on FAT32 or optical discs | Automatic `&lt;= 2 GiB` FAT32/ISO-safe chunk splitting + pure-Rust **ISO 9660 / Joliet** (`Disk1.iso`, `Disk2.iso`, &hellip;) |
| **Physical Shelf Experience** | Anonymous folders on a drive | **Keyless multi-source metadata &amp; Playnite-style Fix Match**, **Unified Single-Source Box Art &amp; 3D Print Studio**, **1:1 Slicer-Ready Binary STL Export**, 3D Virtual Shelf, Media Inserted Ritual, and In-Box Extras |
| **Decades-Long Recoverability** | Depends on proprietary software | **Digital Legacy** format: open `TOML`, `tar`, `zstd`, and `b3sum`-compatible manifests recoverable decades from now with `coldshelf-cli` or standard UNIX tools |

---

## Supported Stores &amp; Physical Media

### 8-Store Adapter Matrix (100% Clean-Room, Cross-Platform)

| Store | Local Discovery &amp; Cloud Sync | Restore &amp; Re-Registration |
| :--- | :--- | :--- |
| **Steam** | `libraryfolders.vdf` + `appmanifest_*.acf` (Windows Registry &amp; Linux/Steam Deck paths) + isolated WebView owned library sync | Restores into `&lt;library&gt;/steamapps/common/`, regenerates `.acf`, triggers `steam://validate/&lt;appid&gt;` |
| **GOG** | `goggame-*.info` + Windows Registry / standard GOG roots + isolated OAuth WebView sync | Self-contained DRM-free standalone restore |
| **Epic Games** | `LauncherInstalled.dat`, `.item`, `.egstore` manifests + paginated OAuth WebView sync | Restores files with `.egstore` snapshot preservation &amp; import guidance |
| **Amazon Games** | Read-only local SQLite (`GameInstallInfo.sqlite` / `ProductDetails.sqlite`) + PKCE WebView sync; on failure, cached and local games remain available without marking the account linked | Standalone folder restore with preserved launch metadata |
| **Xbox / PC Game Pass** | `.GamingRoot` / `XboxGames` + Registry GDK packages + Xbox Live XSTS title history + public US PC Game Pass catalog | Imports installed games, play history, and separately marked catalog entries. Catalog availability does not verify a subscription or ownership, and may differ by region. Readable GDK packages restore cleanly; protected `WindowsApps` packages are flagged safely. |
| **EA App / Origin** | Registry &amp; `__Installer/installerdata.xml` discovery + isolated EA WebView session sync | Restores game folder with EA "Locate game" guidance |
| **Ubisoft Connect** | Registry &amp; `uplay_install.state` / `.manifest` discovery + Ubisoft WebView game-library sync | Restores folder with `uplay://launch/&lt;id&gt;/0` &amp; "Locate installed game" guidance |
| **PlayStation (PSN)** | Isolated PlayStation WebView catalog sync (`catalog_only_store`; archiving intentionally disabled) | Catalog &amp; Print Studio box-art collector support |
| **Manual / DRM-Free** | Arbitrary local folder with custom title, executable path, and version tag | Direct folder restore with launch executable summary |

### Supported Storage Media &amp; Formats

- **Strict Dynamic OS-Level Removable Media Policy:** Dynamically inspects OS bus/partition metadata (`GetDriveTypeW` + `IOCTL_STORAGE_QUERY_PROPERTY` on Windows; `/sys/block/*` on Linux) to allow only eligible external USB/SD/MMC drives (`>= 256 MiB`) while blocking internal OS/NVMe/SATA drives, EFI System Partitions, and Recovery partitions.
- **Best-Fit Advisor &amp; Smart Bundle Planner:** Evaluates connected removable drives with live Zstd compression estimates and packs Multi-Game Vaults automatically.
- **Burn-Ready Split Optical ISOs:** `CD-700`, `DVD-5`, `DVD-9`, `BD-25`, `BD-50`, or `Custom` MiB budgets emitting `Disk1.iso`, `Disk2.iso`, &hellip; without requiring a physical burner at pack time.

---

## Key Features

- **Cold Storage + Zstd + BLAKE3 &amp; Sync-Back:** Streaming `tar -> zstdmt -> blake3` archiver with `&lt;= 2 GiB` chunking, cooperative cancellation, full `checksums.b3` / `volumes.b3` verification, and differential **Sync-Back** updates (`coldshelf sync-back`) for writable removable drives.
- **High-Speed Reed-Solomon `GF(2^8)` Bit-Rot Protection:** Parallelized bounded-memory Cauchy Reed-Solomon parity (`747+ MiB/s`, `&lt;200 MiB RAM`, `shard_pXXX.rs`) + `coldshelf health --repair` bit-rot recovery.
- **Built-In Duplicate Hider:** Non-destructive 3-tier cross-store grouping with Sequel &amp; Variant Guard, top-right multi-store badges, copy switcher in `GameDetailModal`, configurable store priority order, and per-game **Split Duplicate** overrides.
- **Direct In-App Isolated Store Login &amp; Keyless Metadata:** Secondary isolated `WebviewWindow` logins (`coldshelf-auth-*` with zero internal IPC privileges) storing tokens in the OS Keyring, paired with keyless multi-source metadata/artwork enrichment + Playnite-style **Fix Match**.
- **Single-Source Unified Box Art &amp; 3D Print Studio:**
  - **One Authoritative Vector Scene IR (`coldshelf-core::print_studio::scene`)** driving the 2D interactive SVG preview, folded 3D WebGL textures, and 300 DPI UTF-8/Turkish Vector PDFs (`krilla` + embedded DejaVu fonts) 1:1.
  - **6 Physical Templates:** PS4/PS5 Blu-ray, Standard DVD, CD Jewel (Booklet + Tray), a one-piece folded Game Card, a two-panel locking cardstock sleeve, and a 6-Up Sticker Sheet.
  - **Cardstock assembly:** Set sheet thickness in millimeters, print at 100%, cut solid lines and score dashed lines. Fold and glue the game card; for the sleeve fold the end flaps and cover, then tuck the tab into the slit. Small media use a separate printed retaining band. Use a soft protective sleeve for discs and test the fit with your printer and material; the 3D folding view is a geometric illustration, not a physical simulation.
  - **Contextual Media Gallery:** Defaults to the active artwork slot's category and ranks candidates by their fit to the selected template. Harvesting requests more SteamGridDB results for the selected category when an API key is configured; choose **All** to browse every category.
  - **Interactive 3D Case Viewer (`Three.js`):** Real-time previews use the same supplied CD/DVD/Blu-ray STL meshes as export, with `0°–120°` lid inspection, `Studio / Warm Shelf / Cold Vault` lighting presets, high-res **PNG Snapshots**, and a shared snap-fit receiver for interchangeable **Optical Disc, MicroSD, Full SD, and parametric USB-A/USB-C holders**.
  - **1:1 3D Print Export:** Adapter mode exports one millimeter STL. Full cases export three separate STL files: modified source body with the modular receiver, source lid, and selected media holder. CD/DVD/Blu-ray cases retain the supplied `142 × 125 × 10 mm`, `135 × 190 × 14 mm`, and `135 × 170 × 12 mm` nominal dimensions. Open-bottom USB holders support up to `30 × 75 mm` bodies, with maximum body thicknesses of `6.8 mm` (CD), `8.8 mm` (Blu-ray), and `10.8 mm` (DVD); connector dimensions can require additional clearance. The USB frame sits beside the receiver so the drive can rest on the case floor. Place each part flat on the build plate and slice separately; 3MF output is disabled. Follow the supplied hinge-pin support guidance and test snap fit and media retention with a sample print. Physical printing and durability have not been validated; artwork is printed separately.
- **Tactile Hardware Vault Console UI:** React 19 + TypeScript + Tailwind CSS v4 studio with adaptive `mouse | keyboard | gamepad` HUD footer, `Q/E` (`LB/RB`) tab navigation, 3D Virtual Shelf inspector, Media Inserted Ritual overlay, In-Box Extras viewer, and 100% **EN / TR** localization.

---

## Standalone `coldshelf-cli` Quickstart

All archival, verification, restore, vault planning, PDF, and 3D STL workflows run headlessly via `coldshelf-cli` (`coldshelf`) with zero GUI dependency:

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

# 6. Sync live updates, check bit-rot health, repair, verify, or restore back to SSD
coldshelf sync-back "/path/to/game" "/mnt/usb/ColdShelf/my-game" --parity 10
coldshelf health "/mnt/usb/ColdShelf/my-game" --repair
coldshelf verify "/mnt/usb/ColdShelf/my-game"
coldshelf restore "/mnt/usb/ColdShelf/my-game" --target "/ssd/Games/my-game"

# 7. Generate a 300 DPI A4 printable case wrap PDF
coldshelf print-case --template bluray --title "My Game" --store steam --app-id 620 --fetch-art -o case.pdf

# 8. Export a 1:1 millimeter slicer-ready binary STL case or modular USB adapter
coldshelf export-stl --template bluray --holder modular_usb --mode full_case --usb-connector usb_c --usb-dims 22x9x50 --json
```

---

## Developer Build Instructions

### Prerequisites
- **Node.js** 22.22.2+, 24.15.0+, or 26+ and `npm` (matching the supported major versions of the test dependencies)
- **Rust** stable toolchain (1.89 or newer) via [`rustup`](https://rustup.rs/)
- **CMake and a C++ compiler** for the native case-geometry library (on Windows, run from a Visual Studio developer shell with CMake on `PATH`).
- **Windows:** Visual Studio 2022 Build Tools (*"Desktop development with C++"*) and Microsoft Edge WebView2
- **Linux / Steam Deck:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`, `libssl-dev`, `pkg-config`, `libsecret-1-dev`

### Local Commands

```bash
# Install frontend dependencies
npm ci

# Regenerate & verify Rust <-> TypeScript IPC & Physical Specs contract
cargo test -p coldshelf-app --test ipc_contract

# Frontend type-check, Vitest suites (Print Studio 3D + user flows + i18n parity), and production bundle
npm run typecheck
npm test
npm run build

# Rust workspace tests (unit, scene IR, STL, parity, CLI, IPC contract), Clippy, and build
cargo test --workspace -j 1
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace

# Run Tauri v2 desktop application in dev mode or build production binary
npm run tauri dev
npm run tauri build
```

### Docker Verification (Linux Container)

The development image includes CMake, libsecret, and patchelf for the Rust workspace and Tauri builds. It uses Debian, so it does not replace testing the Ubuntu GitHub Actions runners.

```bash
docker compose build
docker compose run --rm dev sh -c "npm run typecheck && npm test && npm run build && cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings"
```

---

## Documentation

- [SPEC.md](./SPEC.md) &mdash; Archive format specification (`coldshelf.toml` v1.0/v1.1, `coldshelf-vault.toml` v1.2, `checksums.b3`, 2 GiB chunking, split ISO layout, `BoxArtScene` IR, `PhysicalSpecsCatalog`, STL tolerances)
- [ARCHITECTURE.md](./ARCHITECTURE.md) &mdash; Crate &amp; module boundaries, Tauri v2 IPC &amp; capability isolation, Single-Source Scene Engine, clean-room store adapters, and Zero-Hardcoding Law
- [ROADMAP.md](./ROADMAP.md) &mdash; Phased project roadmap (Phases 0&ndash;3)
- [PROGRESS.md](./PROGRESS.md) &mdash; Chronological engineering log, benchmarks, and verification history

---

## Ownership, Licensing &amp; Contributing

ColdShelf is created and owned by **meganss** ([meganss.com.tr](https://meganss.com.tr)).

ColdShelf is currently **Source-Available (All Rights Reserved &mdash; Contribution Only)** under [LICENSE](./LICENSE). You may view, fork, and compile the repository locally to develop and submit Pull Requests to the official upstream repository; redistribution of source or binaries without prior written permission from **meganss** is prohibited until the planned v1.0 open-source transition.

All contributions are governed by [CONTRIBUTING.md](./CONTRIBUTING.md), including the **Contributor License Grant**, the **Clean-Room Implementation Policy**, and the **Zero-Hardcoding Engineering Law**.
