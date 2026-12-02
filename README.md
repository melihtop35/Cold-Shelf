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
| **Storage Efficiency** | Uncompressed raw bytes (`1.0x`) | Streaming `tar` + **Zstd (`zstdmt`)** with automatic compression-level selection and pre-flight size estimation |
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
| **GOG** | `goggame-*.info` + Windows Registry / standard GOG roots + web-session library sync | Self-contained DRM-free standalone restore |
| **Epic Games** | `LauncherInstalled.dat`, `.item`, `.egstore` manifests + paginated OAuth WebView sync | Restores files with `.egstore` snapshot preservation &amp; import guidance |
| **Amazon Games** | Read-only local SQLite (`GameInstallInfo.sqlite` / `ProductDetails.sqlite`) + PKCE WebView sync; on failure, cached and local games remain available without marking the account linked | Standalone folder restore with preserved launch metadata |
| **Xbox / PC Game Pass** | `.GamingRoot` / `XboxGames` + Registry GDK packages + Xbox Live XSTS title history + public US PC Game Pass catalog | Imports installed games, play history, and separately marked catalog entries. Catalog availability does not verify a subscription or ownership, and may differ by region. Readable GDK packages restore cleanly; protected `WindowsApps` packages are flagged safely. |
| **EA App / Origin** | Registry &amp; `__Installer/installerdata.xml` discovery + isolated EA WebView session sync | Restores game folder with EA "Locate game" guidance |
| **Ubisoft Connect** | Registry &amp; `uplay_install.state` / `.manifest` discovery + Ubisoft WebView game-library sync | Restores folder with `uplay://launch/&lt;id&gt;/0` &amp; "Locate installed game" guidance |
| **PlayStation (PSN)** | Isolated PlayStation WebView catalog sync (`catalog_only_store`; archiving intentionally disabled) | Catalog &amp; Print Studio box-art collector support |
| **Manual / DRM-Free** | Arbitrary local folder with custom title, executable path, and version tag | Direct folder restore with launch executable summary |

### Account security and limitations

- GOG sign-in uses a private WebView session and stores the captured session cookies in the OS keyring (Windows Credential Manager or Linux Secret Service); no GOG OAuth client secret is embedded. Existing GOG OAuth links require signing in again, and the old refresh token is deleted during migration. The existing library remains available until a complete sync succeeds. Sessions expire no later than 24 hours after capture, or earlier when a captured cookie expires, and require another sign-in. The unofficial web endpoints can change; libraries reporting hidden products are not replaced because completeness cannot be established.
- Epic and PlayStation still use embedded client credentials, including a Base64-encoded PlayStation credential. Base64 is not encryption, and credentials distributed in a desktop application are extractable. These are client credentials, not user passwords; their presence alone does not establish account compromise. No supported secret-free flow with the permissions needed to read the existing libraries has been established. Epic's [authentication documentation](https://dev.epicgames.com/docs/en-US/web-api-ref/authentication) describes client-credential-based flows; [Playnite's Epic integration](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/Services/EpicAccountClient.cs) also uses embedded client credentials. Sony offers a [partner program](https://partners.playstation.net/en-us/), but its availability does not establish the permissions needed for this integration. An authorized provider-issued public client with PKCE or an authorized confidential backend would require provider support and appropriate library permissions; neither is assumed available.
- Other providers use a mixture of public client IDs, user-provided API keys, OAuth tokens, and web sessions. User credentials stored by ColdShelf use the OS keyring, but the existing non-GOG WebView profiles can also retain browser data on disk; their protection depends on the platform and user profile. Treat the local account and its browser data as sensitive. Existing auth callbacks for some providers carry temporary credentials in intercepted navigation URLs; callback origin authentication and provider-side revocation are not guaranteed.
- Signing out waits for local keyring and WebView-profile cleanup before reporting success; this does not guarantee revocation at the provider. Epic and PlayStation operations are serialized with sign-out, and their login-window callbacks require a per-window nonce. The nonce protects ColdShelf's local bridge; it is not provider-verified OAuth state or PKCE. Other providers' concurrent sign-ins have not all been verified against sign-out. Partial Steam/PlayStation results retain cached titles and can leave stale entries. Bulk synchronization continues after an individual store fails and shows a warning on the affected account.
- The new GOG flow requires verification with a real GOG account on both platforms, including sign-in, repeat and bulk sync, expiration, and sign-out. Verify Epic and PlayStation sign-in, sync, and sign-out with real accounts as well, including signing out during an in-flight operation. Never share passwords, tokens, cookies, or credential-bearing URLs when reporting results.

The current integration review distinguishes the following:

| Store | Authentication and remaining caveat |
| :--- | :--- |
| Steam | A user-supplied API key or WebView session token is used; API requests can carry a credential in the query string, so upstream infrastructure may see it. Partial community-page fallbacks retain cached titles. |
| GOG | A private WebView session is captured into the OS keyring. Its unofficial endpoint and cookie compatibility still require real-account testing. |
| Epic | An embedded client credential and keyring refresh token are used. Linking requires a refresh token and a successful library fetch before replacing the stored token; the documented EOS login flows do not establish secret-free access to the user's entire store library. |
| Amazon | Device authorization uses PKCE and a generated device identifier; the refresh token is stored in the keyring. API failures retain cached and local titles. |
| EA | WebView session tokens are stored in the keyring; the existing implicit-token flow and non-GOG browser profile remain limitations. Failed cloud fetches retain cached entries. |
| Ubisoft | A session ticket is stored in the keyring; its metadata and existing WebView profile also need protection. Missing or failed sessions retain cached titles. |
| Xbox | The Microsoft client ID is public, not a client secret; tokens are kept in the keyring. The current OAuth flow does not establish PKCE support. Failed history retrieval retains cached titles. |
| PlayStation | An NPSSO-based unofficial flow and embedded Base64 client credential remain. Linking requires a session and a successful title request; a different displayed account requires disconnecting the old one first. The displayed account label is not independently verified against a stable provider account ID. The title endpoint is limited and can be incomplete, so cached entries are retained rather than treated as a definitive library. |

### Supported Storage Media &amp; Formats

- **Strict Dynamic OS-Level Removable Media Policy:** Dynamically inspects OS bus/partition metadata (`GetDriveTypeW` + `IOCTL_STORAGE_QUERY_PROPERTY` on Windows; `/sys/block/*` on Linux) to allow only eligible external USB/SD/MMC drives (`>= 256 MiB`) while blocking internal OS/NVMe/SATA drives, EFI System Partitions, and Recovery partitions.
- **Best-Fit Advisor &amp; Smart Bundle Planner:** Evaluates connected removable drives with live Zstd compression estimates and packs Multi-Game Vaults automatically.
- **Burn-Ready Split Optical ISOs:** `CD-700`, `DVD-5`, `DVD-9`, `BD-25`, `BD-50`, or `Custom` MiB budgets emitting `Disk1.iso`, `Disk2.iso`, &hellip; without requiring a physical burner at pack time.

---

## Key Features

- **Windows store handoff:** Game details can request Steam to play an installed game or open its installer. For Epic, installed games can be requested by their local installation path. After an Epic account sync, unambiguous sandbox, catalog and launcher app identifiers can be used to request the game's installation dialog. This uses the legacy `action=install` link rather than Epic's documented `action=installer`; [Playnite notes](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/EpicGameController.cs) that the legacy dialog may not report progress correctly. ColdShelf verified the dialog with 20XX, not every game or client version, and did not verify a completed download. When identifiers are unavailable, ColdShelf requests the Epic library and asks the user to select the game there. GOG and Ubisoft entries open the detected store client; select the game there. For installed EA games, ColdShelf checks the local installation manifest and requests launch using its content IDs via `origin2`, an undocumented community-observed protocol, not a verified EA-supported integration. Uninstalled EA games open EA App for the user to select; installation is not started automatically. For an installed Xbox game, ColdShelf attempts to launch its registered Windows package after checking its manifest and installation path. Ambiguous or inaccessible packages cannot be launched this way. For an uninstalled Xbox history entry, sync the Xbox account to retain its package family; ColdShelf searches Microsoft's US catalog and requests an Xbox product page only when the exact title and package family identify one product. Game Pass catalog entries use their catalog product ID. Missing or ambiguous matches open the Xbox app instead. Catalog/network errors are reported. This uses Microsoft's `msxbox://game/?productId=...` [sample link](https://learn.microsoft.com/en-us/samples/microsoft/xbox-gdk-samples/fundamentalsdesktop/); the user selects Install, and neither ownership nor download is confirmed. Different products, such as a game and a bundle containing a launcher, can appear separately. Catalog availability does not establish a Game Pass subscription. These actions require the relevant client and account, and a successful handoff does not confirm installation or launch. Client discovery may not find every custom installation. Manual and PlayStation entries have no store-client action; Linux is not supported by this feature yet.
- **Amazon Games handoff:** On Windows, ColdShelf requests an installed game's launch or an uninstalled game's installation options by product ID using the community-observed `amazon-games` protocol. It starts the client if needed and waits for its service and UI processes; the readiness heuristic may stop working with client updates. With Amazon Games 3.0.9782.3, the play link opened 10 Second Ninja X and the install link opened Caravan SandWitch's confirmation dialog without starting a download. This does not establish behavior for other games or client versions, and the protocol is not verified as an Amazon-supported third-party interface.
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
  - **1:1 3D Print Export:** Adapter mode exports one millimeter STL. Full cases export three separate STL files: modified source body with the modular receiver, source lid, and selected media holder. CD/DVD/Blu-ray cases retain the supplied `142 × 125 × 10 mm`, `135 × 190 × 14 mm`, and `135 × 170 × 12 mm` nominal dimensions. Open-bottom USB holders support up to `30 × 75 mm` bodies, with maximum body thicknesses of `6.1 mm` (CD), `8.1 mm` (Blu-ray), and `10.1 mm` (DVD); connector dimensions can require additional clearance. The USB frame sits beside the receiver and locally cuts its bridge to clear the drive, without cutting the clip legs. The optical rosette slots start above the unmodified bridge. Place each part flat on the build plate and slice separately; 3MF output is disabled. Follow the supplied hinge-pin support guidance and test snap fit and media retention with a sample print. Physical printing and durability have not been validated; artwork is printed separately.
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

Restore stages the archive in a temporary directory beside the destination, so that filesystem needs enough free space for the extracted files. Files are installed individually after stream verification; an interruption or installation error can leave a partially restored destination.

### Automatic compression

Each non-empty archive, including each vault game and Sync-Back, samples up to 12 files at multiple offsets, considers their size, file type and entropy, and measures Zstd levels 1, 3, 6 and 9. Clearly incompressible samples stop after level 1. It also writes and synchronizes a temporary 4 MiB file on the destination filesystem, then removes it. The selected level favors a smaller archive when its estimated time is within 10% of the fastest candidate. The selected level is recorded in the archive manifest; there is no manual level control. Existing CLI `--level` options have been removed.

The measurements are estimates: samples can miss content, the CPU benchmark is single-threaded, parallel speedup is approximated, and OS/device caches and a short write can make the disk measurement differ from sustained speed. Source read speed, contention and subsequent ISO/parity work are not included. The choice is not guaranteed optimal. Empty archives skip the disk test. ISO mode measures the filesystem holding its staging files and ISO output, not the eventual optical disc. Media and vault capacity recommendations remain estimates, not guarantees of available space.

---

## Developer Build Instructions

### Prerequisites
- **Node.js** 22.22.2+, 24.15.0+, or 26+ and `npm` (matching the supported major versions of the test dependencies)
- **Rust** stable toolchain (1.92 or newer) via [`rustup`](https://rustup.rs/)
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

For an opt-in Windows Steam handoff check, choose a game you have permission to
open or install. This sends a real request to Steam; the test only verifies that
Windows accepted it, so check the resulting Steam or game window separately.
An install request may display Steam's installation options.

```powershell
$env:COLDSHELF_TEST_STEAM_APP_ID = "<app-id>"
$env:COLDSHELF_TEST_STEAM_ACTION = "play" # Use "install" for an uninstalled game.
cargo test -p coldshelf-app --lib steam_real_client_handoff -- --ignored
```

### Docker Verification (Linux Container)

The development image includes CMake, libsecret, and patchelf for the Rust workspace and Tauri builds. It uses Debian, so it does not replace testing the Ubuntu GitHub Actions runners.

```bash
docker compose build
docker compose run --rm dev sh -c "npm run typecheck && npm test && npm run build && cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings"
```

---

## Signed Updates and Releases

The desktop app checks GitHub's latest stable release at startup. On x86-64 Windows NSIS and Linux AppImage installations, it offers an update and downloads and installs it only after confirmation; the updater verifies its signature. Debian installations can update through the signed APT repository after authorization with `pkexec`. Finish active operations before updating; the app restarts after installation.

Debian users upgrading from stable version 0.2.0 must run `sudo apt-get update && sudo apt-get install --only-upgrade cold-shelf` once: that version's in-app update command uses the wrong package name.

For a signed release, keep the private signing key outside Git and configure the GitHub Actions repository secret `TAURI_SIGNING_PRIVATE_KEY` with its contents. Configure `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key is password-protected. Never commit or share the private key. The public key in `src-tauri/tauri.conf.json` must match the signing key.

Linux beta and stable builds also require a **separate OpenPGP signing key** for APT. A Tauri `.key` is not an OpenPGP key and cannot be used for `APT_GPG_PRIVATE_KEY`. In Git Bash, create a password-protected GPG signing key and display its fingerprint:

```bash
gpg --full-generate-key
gpg --list-secret-keys --keyid-format long
```

Choose a signing-capable key and save its passphrase securely. Set `APT_KEY_ID` to its full fingerprint, then export its private key into the Git-ignored `.keys` directory:

```bash
APT_KEY_ID='YOUR_FULL_FINGERPRINT'
mkdir -p .keys
gpg --armor --export-secret-keys "$APT_KEY_ID" > .keys/apt-private.asc
```

Enter the key's passphrase when GPG asks. In GitHub repository **Settings → Secrets and variables → Actions**, create `APT_GPG_PRIVATE_KEY` with the full contents of that ASCII-armored file, including the `BEGIN PGP PRIVATE KEY BLOCK` and `END PGP PRIVATE KEY BLOCK` lines. On Windows, `clip.exe < .keys/apt-private.asc` copies it without printing it in the terminal. Add the key's passphrase as `APT_GPG_PASSPHRASE`. Do not share the private key or passphrase, and keep a secure backup.

Both Linux beta and stable builds need the private key **and** its passphrase: the preparation step imports the key without an interactive prompt and tests that it can sign before bundling. Its errors distinguish an invalid private-key export from an import or signing failure; they never print the secret.

The workflows export the public key from that secret into the Debian package. The stable workflow also uses it to sign the APT repository, publishes its contents to `gh-pages`, and deploys them through GitHub Pages Actions; configure GitHub Pages to use GitHub Actions as its source. Keep using the same APT signing key for later releases: changing it without a trusted key-rotation procedure prevents existing installations from verifying the new repository.

Linux CI prepares Tauri's GStreamer asset plugin with a verified download before packaging. When upgrading the Tauri CLI, keep the checksum in `scripts/prepare-tauri-gstreamer.sh` in sync with the CLI's pinned plugin.

Choose one command to update the shared app, npm, Tauri, and Rust workspace versions and lockfiles:

```bash
npm run version:patch  # 0.2.0 -> 0.2.1: fixes
npm run version:minor  # 0.2.0 -> 0.3.0: new functionality
npm run version:major  # 0.2.0 -> 1.0.0: major release
```

These commands do not create commits or tags. They refuse to proceed when existing versions disagree; resolve any mismatch first. Review and commit the changes, create and push a matching stable tag such as `v1.2.3`, then manually run **Signed stable release** using that tag as the workflow ref. To use a newer workflow for an existing tag without moving it, dispatch the workflow from the branch and provide the tag in its `tag` input; the build still checks out that tag. After Windows and Linux tests and signed builds pass, the workflow creates the installers, signatures, and `latest.json` on a draft release and publishes it as latest. Beta builds are prereleases and do not become latest. Existing beta releases that were previously marked stable must be corrected separately in GitHub; until a signed stable release exists, update checks may report an error.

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
