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
| **PlayStation (PSN · Beta)** | Experimental/untested catalog-only integration (`catalog_only_store`; console games do not install or run on PC, archiving disabled): isolated PlayStation WebView + manual NPSSO token (`ssocookie`), paginating `gamelist/v2` played games and `trophy/v1` trophy titles | Console catalog &amp; Print Studio box-art collector support |
| **Manual / DRM-Free** | Arbitrary local folder with custom title, executable path, and version tag | Direct folder restore with launch executable summary |

### Account security and limitations

- GOG sign-in uses a private WebView session and stores the captured session cookies in the OS keyring (Windows Credential Manager or Linux Secret Service); no GOG OAuth client secret is embedded. Existing GOG OAuth links require signing in again, and the old refresh token is deleted during migration. The existing library remains available until a complete sync succeeds. Sessions expire no later than 24 hours after capture, or earlier when a captured cookie expires, and require another sign-in. The unofficial web endpoints can change; libraries reporting hidden products are not replaced because completeness cannot be established.
- Epic and PlayStation still use embedded client credentials, including a Base64-encoded PlayStation credential. Base64 is not encryption, and credentials distributed in a desktop application are extractable. These are client credentials, not user passwords; their presence alone does not establish account compromise. No supported secret-free flow with the permissions needed to read the existing libraries has been established. Epic's [authentication documentation](https://dev.epicgames.com/docs/en-US/web-api-ref/authentication) describes client-credential-based flows; [Playnite's Epic integration](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/Services/EpicAccountClient.cs) also uses embedded client credentials. Sony offers a [partner program](https://partners.playstation.net/en-us/), but its availability does not establish the permissions needed for this integration. An authorized provider-issued public client with PKCE or an authorized confidential backend would require provider support and appropriate library permissions; neither is assumed available.
- Other providers use a mixture of public client IDs, user-provided API keys, OAuth tokens, and web sessions. User credentials stored by ColdShelf use the OS keyring, but the existing non-GOG WebView profiles can also retain browser data on disk; their protection depends on the platform and user profile. Treat the local account and its browser data as sensitive. Existing auth callbacks for some providers carry temporary credentials in intercepted navigation URLs; callback origin authentication and provider-side revocation are not guaranteed.
- Signing out waits for local keyring and WebView-profile cleanup before reporting success; this does not guarantee revocation at the provider. All 8 account-capable stores (`Steam`, `GOG`, `Epic`, `Amazon`, `EA`, `Ubisoft`, `Xbox`, `PlayStation`) serialize auth, refresh, activity, and sign-out operations via per-store `StoreOperations` generation guards so signing out mid-sync prevents stale results from resurrecting a disconnected account, and local bridge callbacks require a per-window nonce. The nonce protects ColdShelf's local bridge; it is not provider-verified OAuth state or PKCE. Sync results classify into `Complete`, `Stale (>7d)`, `Partial`, `Failed`, and `Session Expired`, showing **Last complete sync** separately from **Last attempt** and preserving cached titles without advancing the complete-sync timestamp on warning or failure paths. Error messages and diagnostic logs sanitize URL query/fragment parameters and redact common token/cookie patterns. Bulk synchronization continues after an individual store fails and updates each account's persisted sync status.
- Real-account verification across Windows and Linux Desktop (sign-in, repeat/bulk sync, expiration, partial/failed network behavior, and mid-sync sign-out) remains pending manual testing in [MANUAL_TESTING.md](./MANUAL_TESTING.md). Never share passwords, tokens, cookies, or credential-bearing URLs when reporting results.

The current integration review distinguishes the following:

| Store | Authentication and remaining caveat |
| :--- | :--- |
| Steam | A user-supplied API key or WebView session token is used; API requests can carry a credential in the query string, so upstream infrastructure may see it. Partial community-page fallbacks retain cached titles and do not advance the last complete sync time. |
| GOG | A private WebView session is captured into the OS keyring. Its unofficial endpoint and cookie compatibility still require real-account testing. |
| Epic | An embedded client credential and keyring refresh token are used. Linking requires a refresh token and a successful library fetch before replacing the stored token; the documented EOS login flows do not establish secret-free access to the user's entire store library. |
| Amazon | Device authorization uses PKCE and a generated device identifier; the refresh token is stored in the keyring. API failures retain cached and local titles. |
| EA | WebView session tokens are stored in the keyring; the existing implicit-token flow and non-GOG browser profile remain limitations. Failed fetches and potentially incomplete session imports retain cached entries. |
| Ubisoft | A session ticket is stored in the keyring; its metadata and existing WebView profile also need protection. Missing or failed sessions retain cached titles. |
| Xbox | The Microsoft client ID is public, not a client secret; tokens are kept in the keyring. The current OAuth flow does not establish PKCE support. Failed history retrieval and incomplete session imports retain cached titles; package identity conflicts remain unresolved rather than selecting a mapping. |
| PlayStation (Beta) | Marked as experimental/untested without a live PSN account; console games are never installed or archived on PC. Uses Playnite-style NPSSO WebView / manual token exchange (including `ssocookie` fallback) and paginates `gamelist/v2` played titles plus `trophy/v1` trophy titles, deduplicating and retaining cached entries rather than treating partial results as authoritative. |

### Playnite interoperability assessment

Phase 2.27 documents the interoperability boundary but does not add Playnite import or sync. A future import would accept only a user-selected backup/export or library copy as read-only input, preview conflicts and supported fields, and require explicit confirmation. Candidate fields are limited to confidently portable identity and metadata, re-selectable launch/emulator paths, user-owned personal values and safely staged local artwork.

Playnite absolute Windows paths, internal database IDs, extension/plugin settings and account credentials are not portable or trusted import data. ColdShelf does not execute Playnite `.dll` extensions, themes or PowerShell scripts, because they can run code and are not sandboxed or permission-bounded. General themes and extensions remain unimplemented; the Phase 3 Playnite / Decky Loader external-launcher bridge is not authorized by this assessment.

### Supported Storage Media &amp; Formats

- **Local Archive Folders:** Add local folders in Settings or choose a folder for an individual single-game or Vault archive. Fixed-disk roots remain blocked; eligible removable drives still work as before. EFI/Recovery, optical, network and virtual volumes remain ineligible.
- **Nextcloud and similar sync clients:** A locally mounted sync folder such as `C:\Users\Name\Nextcloud\GAMES` can be registered for archive discovery. ColdShelf uses local filesystem access, not a NAS API; the sync client must make files available and complete its upload/download. Sync status, remote backup and transfer speed are not guaranteed by ColdShelf. Removing a registered folder does not delete its files.
- **Best-Fit Advisor &amp; Smart Bundle Planner:** Evaluates connected removable drives with live Zstd compression estimates and packs Multi-Game Vaults automatically.
- **Burn-Ready Split Optical ISOs:** `CD-700`, `DVD-5`, `DVD-9`, `BD-25`, `BD-50`, or `Custom` MiB budgets emitting `Disk1.iso`, `Disk2.iso`, &hellip; without requiring a physical burner at pack time.

---

## Key Features

- **Personal game details:** Expand **My game** in a game's details to save a favorite, play status, personal tags, collections, notes, optional platform label and edition, a personal rating (1–5), and custom title, description, cover and background locally. Custom images are copied into managed personal storage (PNG, JPEG or WebP, up to 10 MiB). Empty custom fields use downloaded information; refreshing metadata, clearing its cache or fixing a match does not replace them. Filter by favorite, play status, personal tag, collection, platform, edition, rating or missing information; bulk editing previews only selected fields and allows explicit clearing. Search also supports `#platform:windows`, `#edition:deluxe`, `#rating:>=4`, `#rating:unrated` and `#missing:cover,description`. Combined personal filters must match the same copy rather than mixing conflicting values. Grouped store copies share unambiguous data; conflicting copies are shown for explicit resolution. Previous values are preserved and can be selected from **Previous versions**. These personal fields do not alter store metadata.
- **Field-level metadata sources:** In Settings, select sources separately for description, developer/publisher, release year, genres and artwork, then save and refresh metadata. **Automatic** uses confident matches; a specific source (including this copy's native store) never silently substitutes another provider when unavailable. **Disabled** stops enrichment for that field without deleting existing data. Populated fields are preserved by default; disable preservation to allow text refresh. Personal data and Fix Match identities stay protected independently of this setting. Missing-information filters use available grouped metadata and unambiguous personal overrides; conflicting personal ratings are not presented as one shared rating.
- **Installed game scanning:** Store and manually configured games can appear in the library while slower standalone-game discovery continues. The refresh indicator remains active until the complete scan finishes.
- **Standalone Emulator Profiles & Separate ROM Discovery:** Configure standalone emulator profiles (Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, Xenia [Windows only], xemu, RetroArch, or Custom) in Settings with separate ROM/game folders, extension filters, recursive depth control, `.m3u`/`.cue` multi-disc deduplication, and read-only scan previews, while keeping existing emulator-bundled PC game discovery intact. Customize per-game profile, core, working directory, ROM path, and structured launch arguments in game details (launched directly without a command shell), and note that single-file ROMs in shared folders disable whole-folder archival (`single_file_rom`) to avoid packing unrelated ROMs. **Legal-use & non-distribution policy:** ColdShelf never bundles, downloads, or distributes copyrighted games, ROMs, BIOS/firmware images, or decryption keys; users are solely responsible for supplying legally owned software, firmware, and emulator binaries.
- **Game save protection & independent versioned backups:** In the archive wizard, optionally select save files or folders for each game and confirm them before starting a single-game or vault job; in a game's details modal, expand **Independent versioned save backups** to manage verified save paths and create, inspect, restore, or explicitly delete immutable timestamped save snapshots outside game archives (defaulting to the app data `save_backups` folder, configurable in Settings). Even while collapsed, the archive wizard's save selector shows whether locations are absent, missing on disk, unconfirmed, or confirmed, and surfaces unverified candidate counts when nothing is selected. Automatic local discovery combines a bundled offline [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest), compiled upstream from PCGamingWiki and Steam installation information, with heuristics across all ColdShelf stores: in-game save folders, Steam `userdata`, Ubisoft Connect `savegames`, GOG Galaxy storage, Xbox/UWP `Packages/<Identity>_*/SystemAppData/wgs` & `RoamingState`, EA `Documents/Electronic Arts` & `BioWare`, Epic `EpicGamesLauncher/Saved/Saves`, Windows `Saved Games` / `Documents` / `My Games` / `AppData\Roaming` / `LocalAppData\Saved\SaveGames` / `LocalLow` (including 1-level developer folders), and Linux XDG Data/Config. Nothing is selected or verified automatically. These are community-database or heuristic candidates, not verified saves, and may be unrelated, incomplete or from another account; users can remember verified locations or select others manually. Close the game before capturing saves. Archives and independent backups are unencrypted and include source paths, structured relative names and per-file BLAKE3 hashes; empty source directories, links, nonportable file names, more than 10,000 files or more than 10 GiB per selected source are rejected. Empty subdirectories are not retained. Restore a set or backup version separately from the game: choose an existing target (or explicitly create a missing directory set's original folder when its parent exists), verify and preview files, conflicts, and local cloud-sync conflict signals, then either explicitly acknowledge the cloud overwrite risk or choose **Restore to a separate folder instead** before confirming. Existing conflicting files are copied to a safety directory inside the target; displaced originals are retained there too. The target filesystem must support hard links for no-overwrite installation. Close the game and pause cloud sync first; ColdShelf checks local sync metadata, folders, NTFS attributes, and running launcher processes, but does not query remote cloud servers, so remote-only changes are not visible. An interrupted or failed save restore can be partial; use the safety copy to recover. Older generic extras have no restore mapping. Sync-Back is disabled for archives with protected save sets to avoid deleting them; create a new archive instead.
  - Discovered and manually selected save locations share one list. **Add** changes to **Remove** in place instead of creating a second row; selected locations show their file count and size. Alternate Windows drive-path spellings are combined, and changing the selection requires confirmation again.
  - The game restore wizard lists archived save sets before the game restore controls and makes clear that game restoration alone does not restore saves. For a directory save set, you may explicitly use its original folder; the button creates that folder if missing, provided its parent exists. Verify that the old path is appropriate for this computer. Selecting a destination starts verification and conflict preview; save contents are restored only after cloud-risk confirmation. Complete each set or explicitly skip the remainder before starting the game restore. If saves are inside the game destination, skip them first and restore them after the game so game extraction cannot overwrite them.
  - Discovery runs when the game's selector mounts or its identity/path changes and can be repeated manually. Steam/GOG IDs take precedence; other stores and manual games use an exact normalized title, alias or unambiguous installation-directory match, never a fuzzy match. The UI shows the matched title, database revision and each candidate's source.
  - **Update database manually (Internet required)** downloads the public primary manifest only when requested, validates it before replacing the local cache, then rescans without selecting anything or discarding the user's existing selection. Save discovery itself makes no network requests and uploads no game names or local paths. Failed updates retain the previous database and display an error. Snapshot provenance and the upstream MIT notice are in [the bundled data directory](./crates/coldshelf-core/data/ludusavi-manifest/NOTICE); desktop installers also include the notice and license.
  - Supported database rules resolve existing Windows and native Linux files/folders with OS/store filtering and bounded component globs. Registry saves, recursive `**` rules, unsupported placeholders, Wine/Proton prefixes and secondary manifests are not supported. Warnings report unsupported entries, ambiguous/missing matches, local errors or scan limits; no source guarantees every game's complete save set.
- **Shelf health overview:** On demand, check cataloged archive locations sequentially for historical verification and conventional sibling manifests. Individual directory volumes can also be scanned for parity health without repairing them; ISO parity scans are unsupported. Missing siblings may be elsewhere, errors are reported, and historical checks do not prove current health. Scans may take time and do not verify save extras or all volumes.
- **Offline-play reports:** Archive inspection lets you record or remove your own dated report that you restored and tested a game offline. Reports are stored in the local catalog by archive ID and canonical location and included in application catalog backups. ColdShelf does not perform or independently verify these tests, and results can change across devices, accounts or updates.
- **Remembered archive locations & independent copy boundaries:** Archive inspection can search registered folders and connected eligible removable drives for matching directory archives (`find_archive_copies_cmd`), remember any inspected or discovered location (including an inspected ISO), and explicitly check whether its manifest still matches. Each copy and remembered location displays its storage class (`Removable drive`, `Local folder`, `Local sync folder`, `Network / virtual`, or `Disconnected / unavailable`), per-location verification freshness (`Never verified`, `Verified historically`, or `Stale verification (>90d)`), same-volume duplicate warnings, and explicit caveats when a copy sits inside a local sync folder (Nextcloud, OneDrive, Dropbox, Google Drive, iCloud, Syncthing, Proton Drive). Unavailable, stale, or changed locations remain listed until forgotten (forgetting removes only the catalog entry). Direct NAS/SMB/NFS shares remain blocked as archive write targets (`BlockedNetworkOrVirtual`); ColdShelf checks local files only and never treats a local sync folder or same-volume copy as proof of a verified remote or physically independent backup (see [SPEC.md Section 12](./SPEC.md#12-independent-copies-external-sync-folders--nas--network-storage-evaluation)).
- **Restore operation notices:** Desktop game and save restores record their source and destination before work starts. A failed or process-interrupted operation stays visible in the restore wizard until the user reviews and dismisses it; running operations cannot be dismissed. A notice means the target may have changed, even if the failure occurred before installation. It does not resume or roll back work, and sudden power-loss durability is not verified; CLI restores are not tracked.
- **Local cloud-sync conflict detection:** Save restore previews analyze local client metadata (`remotecache.vdf` + `localconfig.vdf` for Steam, `settings.yaml` + `.upload`/`.metadata` for Ubisoft, Xbox `wgs`/`containers.index`), Ludusavi `cloud` flags, OS sync roots (OneDrive, Nextcloud, Dropbox, and Windows NTFS Cloud Filter / offline file attributes), Steam `userdata/<account>/<app>/remote` path layout, and running store/OneDrive client processes. The panel explains detected signals, lists affected files/evidence, states that remote cloud servers are not checked, and requires either explicit risk confirmation or choosing **Restore to a separate folder instead**.
- **Recoverability overview:** View five separated recoverability dimensions — **archive integrity**, **save inclusion** (archive-embedded save sets plus standalone versioned save backups and user-verified locations), **launcher and license dependencies** (including incomplete or unconfirmed metadata warnings), **known restore steps**, and **offline-play verification** — per archive in Storage & Cold Media (including one-click inspection from mounted device/Vault rows) and per game copy/archive inside Library game details and the Physical Shelf inspector. The overview shows whether the game payload was verified in this session alongside the last successful desktop verification recorded in the catalog per archive ID and canonical location; a past success does not establish current integrity, and save extras are excluded from that payload verification. In Storage & Cold Media you can also check conventional sibling volume manifests for a first volume and search registered folders up to four levels deep for matching directory archives and Vaults (excluding ISO images and unregistered folders); matching paths do not prove separate devices or remote copies. The overview identifies the source store, surfaces store-specific restore guidance, and explicitly warns that activation, offline play, launchers and online services remain unverified; inspection errors and archive identity mismatches are reported explicitly without loading data from mismatched archives.
- **Multiple game archives & independent save versions:** When a game has multiple cataloged archives, select the archive in the Physical Shelf inspector before checking, restoring or removing it. Archived save sets remain associated with their respective game archive, while **Independent versioned save backups** in game details manage standalone save-only snapshots until manually deleted.
- **Local activity:** ColdShelf records observed playtime for installed PC games only while it is running, independently of store activity. Tracking is enabled by default and can be switched off in settings. It uses explicit manual game executables and unambiguous executable metadata from GOG, Epic, EA and Xbox where available. For any installed copy (desktop or console details), expand **Advanced process tracking** to switch between **Automatic**, **Direct executable only**, or **Launcher bootstrap to child** (observing a bootstrap launcher without counting its idle time and following spawned game children even after the launcher exits), register additional executables (deduplicated to 1x elapsed time), ignore crash handlers/helpers, or opt into non-shell external children, and reset overrides at any time. Known store clients, OS shells, ambiguous paths and inaccessible processes are excluded. PlayStation console gameplay cannot be monitored on the PC. Sampling (`5s` intervals), sleep/suspend (`> 12s`), clock jumps, shutdowns and crashes leave gaps that are skipped rather than inferred, so local values are estimates rather than complete play histories. Unknown activity is not treated as zero. Group sorting combines known copy times and uses the latest observed date; selecting a store sorts by its copy.
- **Alternative per-game launch actions:** Alongside store handoffs, local Manual/GOG launches, and Emulator launches, add up to 16 per-copy alternative launch actions in desktop game details (and run saved actions directly from Console Mode's game sheet) with custom executables, one-argument-per-line `argv` lists (`{install_dir}` expansion), optional working directories, pre-launch command previews, explicit PID/error feedback, and strict shell-free execution (`cmd.exe`/`sh` are never invoked; Windows permits direct `.exe`/`.com` only).
- **Start with the computer:** Enable optional automatic startup in settings on Windows or Linux. On automatic startup ColdShelf starts in the system tray; if the tray cannot be created, the window stays visible. Startup uses the current user's Windows Run entry or Linux desktop autostart entry.
- **Application data backup:** Settings can create, inspect, rehearse recovery of, and schedule restoration of a versioned, integrity-checked backup of the SQLite catalog, settings, and current or historical personal artwork. The catalog snapshot includes committed WAL data. The settings UI explicitly separates included application data from excluded game files, physical game archives, save files/save backups, account links, credentials, and sessions, and marks v1 backups clearly as **unencrypted**. Existing destination files are never overwritten, and creation/restoration aborts cleanly before writing if measured free space is insufficient. Inspection reports unavailable configured game and archive paths; **recovery rehearsal** verifies SQLite integrity, schema compatibility, personal artwork hashes, account exclusion, and restore space sufficiency in an isolated sandbox (or an optional empty disposable folder) without modifying live application data. After confirming a restore, quit all ColdShelf instances (including the tray) and reopen: restoration runs before the app starts, creates a safety backup, rolls back an interrupted swap, and disables scheduled backups and automatic deletion. You must reconnect accounts afterward. Optional scheduled backups run at most once every 24 hours while ColdShelf is running, track **last successful backup** separately from **last attempt** and errors, show available vs estimated space (warning below 1 GiB and alerting on insufficient space), and retain all backups by default until you explicitly configure, preview, and confirm an opt-in retention policy (which ignores non-scheduled files and always preserves at least one verified recoverable backup).
- **Cross-Platform Store & Local Game Handoff:** Game details provide per-store brand-themed primary actions on both **Windows and Linux** across all nine `StoreKind` entries using argument-safe shell/process execution (no command-shell string interpolation):
  - **Steam:** Sends `steam://run/<id>` or `steam://install/<id>` on Windows and Linux when Steam is detected.
  - **GOG:** Launches verified installed game executables (`goggame-*.info` primary playTask on Windows; native executable / `start.sh` on Linux) directly inside the install folder without needing a store client, or triggers GOG Galaxy installation/game view on Windows when uninstalled.
  - **Epic Games / EA / Ubisoft / Xbox:** Launches installed games directly where supported on Windows (Epic manifest path URI, EA `origin2://game/launch/` verified via `installerdata.xml`, Ubisoft `uplay://launch/<id>` for numeric IDs, Xbox registered AppModel package family activation) or opens the store client/catalog/product dialog when uninstalled (`com.epicgames.launcher://`, `uplay://install/<id>`, `msxbox://game/?productId=...`).
  - **Amazon Games:** Launches installed games or installation options on Windows via `amazon-games://play|install/<id>` with adaptive process-readiness checks (`25 s` timeout).
  - **Manual / DRM-Free & PlayStation:** Installed Manual entries launch their verified executable inside the contained install folder on both Windows and Linux; PlayStation entries and any store whose desktop client is unavailable on the current OS gracefully open the official store HTTPS web page in your browser (`storeWebFallback`) with a clear localized status notice. None of these handoffs monitor game runtime or verify completed third-party downloads.
- **Steam activity:** Opening a Steam game's detail view automatically requests playtime, last played, and individual achievements for the linked account; use **Refresh** to retry or update them. Results are fetched live and are not saved to the catalog or archives. If the Web API fails, a matching authenticated Steam Community session can provide game activity and achievements when its pages contain sufficient data. An expired session requires reconnecting Steam. Steam may omit data or reject requests depending on game support, privacy settings, or the linked session's API permissions; an API-key link may be needed. Missing data is shown as unavailable, not zero.
- **Store activity:** Epic can request playtime and achievements using the synced artifact and sandbox; its cloud API does not provide last-played dates. Epic login and refresh explicitly request EG1 tokens, as required by the launcher achievement API. Achievement requests follow PlayniteAchievements' launcher-header approach and refresh the token once on HTTP 401/403, validating the account and retaining rotated refresh tokens. Player progress uses Legendary's sandbox query with account/sandbox identity checks and an explicit unlock total to validate sparse records before treating omitted entries as locked. This does not bypass Cloudflare/CAPTCHA; live requests may still be blocked, and failures remain visible without discarding playtime. A null achievement record is reported as unavailable, not zero achievements. Xbox can request playtime, last-played dates and achievements for games matched in TitleHub history. PlayStation can request playtime, last-played dates and paginated trophies, including multiple trophy sets. GOG can request playtime and last-session dates from its web profile and achievements when a public Windows build provides a matching client ID. EA can request playtime, last session end and achievements when an owned game matches. Ubisoft can request achievements, last-played dates and explicitly named playtime statistics for matched games. Ubisoft game statistics can be incomplete or unavailable, and the playtime integration needs live verification with a populated statistic. Amazon activity is not currently available. All requests are live and not archived; unofficial endpoints, account permissions, game support and identity matching can limit results. Missing data is unavailable, not zero.
- **Epic Launcher last played:** The activity panel can read EGLv2's existing `last-played.json` from the local launcher data directory (Windows: `%LOCALAPPDATA%\com.epicgames.eglv2`). It requires an exact linked-account and `namespace:catalogItemId:artifactId` match and labels the date as **Epic Launcher — this computer**. It does not monitor processes, change launcher files, or archive these dates. Only sessions already recorded by the local launcher are available; a missing file/account/game remains unavailable. Invalid or unreadable records are reported separately without hiding cloud playtime or achievements.
- **Ubisoft activity availability:** The current history response uses `gamesPlayed`, `spacePlatformType: "PC"`, and `lastPlayed.updatedAt`; legacy array responses with the `uplay` platform remain supported. An empty history or blank total-playtime statistic remains unavailable, even when achievements are present. Statistic modification dates are not treated as last-played dates, and mode-specific playtime is not substituted for the total.
- **Activity status messages:** Supported store activity loads automatically when game details open or the selected copy or language changes, in both desktop and console views. Amazon does not send an activity request. All stores use localized, field-specific messages for unavailable data and failed playtime, last-played, or achievement requests instead of displaying raw service errors. An empty achievement list remains distinct from an unavailable list, and a failed field does not hide other activity data.
- **Low-Hardware Performance & Adaptive Polling:** ColdShelf paints immediately from the local SQLite catalog (`get_cached_grouped_library_cmd`) before running a cached (15 s TTL) disk scan, throttles startup/bulk-sync metadata enrichment (`<= 2` workers, staggered launch), adapts removable-media polling from `5 s -> 10 s -> 15 s` active down to `30 s` when the window is hidden, and periodically scans registered archive folders. Frontend animations/gamepad loops pause while hidden.
- **Cold Storage + Zstd + BLAKE3 & Sync-Back:** Streaming `tar -> zstdmt -> blake3` archiver with `&lt;= 2 GiB` chunking, cooperative cancellation, full `checksums.b3` / `volumes.b3` verification, and differential **Sync-Back** updates for writable archives.
- **High-Speed Reed-Solomon `GF(2^8)` Bit-Rot Protection & Archive Health Dashboard:** Parallelized bounded-memory Cauchy Reed-Solomon parity (`747+ MiB/s`, `&lt;200 MiB RAM`, `shard_pXXX.rs`), `coldshelf health --repair`, an explicit Archive Health Dashboard (surfacing unverified, unavailable media, missing sibling volumes, payload verification, and confirmed single-volume repair without counting unverified archives as healthy), plus optional opt-in bounded periodic verification in Settings.
- **Built-In Duplicate Hider:** Non-destructive 3-tier cross-store grouping with Sequel &amp; Variant Guard, top-right multi-store badges, copy switcher in `GameDetailModal`, configurable store priority order, and per-game **Split Duplicate** overrides.
- **Direct In-App Isolated Store Login &amp; Keyless Metadata:** Secondary isolated `WebviewWindow` logins (`coldshelf-auth-*` with zero internal IPC privileges) storing tokens in the OS Keyring, paired with keyless multi-source metadata/artwork enrichment + Playnite-style **Fix Match**.
- **Single-Source Unified Box Art &amp; 3D Print Studio:**
  - **One Authoritative Vector Scene IR (`coldshelf-core::print_studio::scene`)** driving the 2D interactive SVG preview, folded 3D WebGL textures, and 300 DPI UTF-8/Turkish Vector PDFs (`krilla` + embedded DejaVu fonts) 1:1.
  - **6 Physical Templates:** PS4/PS5 Blu-ray, Standard DVD, CD Jewel (Booklet + Tray), a one-piece folded Game Card, a two-panel locking cardstock sleeve, and a 6-Up Sticker Sheet.
  - **Cardstock assembly:** Set sheet thickness in millimeters, print at 100%, cut solid lines and score dashed lines. Fold and glue the game card; for the sleeve fold the end flaps and cover, then tuck the tab into the slit. Small media use a separate printed retaining band. Use a soft protective sleeve for discs and test the fit with your printer and material; the 3D folding view is a geometric illustration, not a physical simulation.
  - **Contextual Media Gallery:** Defaults to the active artwork slot's category and ranks candidates by their fit to the selected template. Refreshing requests up to 50 SteamGridDB results for the selected category when an API key is configured; choose **All** to browse every category. Print Studio continues to fetch fresh gallery results independently of the console slideshow.
  - **Interactive 3D Case Viewer (`Three.js`):** Real-time previews use the same supplied CD/DVD/Blu-ray STL meshes as export, with `0°–180°` lid inspection, `Studio / Warm Shelf / Cold Vault` lighting presets, high-res **PNG Snapshots**, and a shared support-free 45° dovetail slide receiver for interchangeable **Optical Disc, MicroSD, Full SD, and parametric USB-A/USB-C holders**.
  - **1:1 3D Print Export:** Adapter mode exports one millimeter STL. Full cases export three separate STL files: hub-free case body with the modular 45° dovetail rail (`5.0 → 9.0 mm`, `2.0 mm` tall), source lid, and selected media holder. CD/DVD/Blu-ray cases retain the supplied `142 × 125 × 10 mm`, `135 × 190 × 14 mm`, and `135 × 170 × 14 mm` nominal dimensions. All four holders share a thick support-free female 45° dovetail base (`5.70 → 9.70 mm` channel, `0.35 mm` side and `0.30 mm` ceiling clearance, `0.90 mm` solid roof, `>= 2.35 mm` side walls, and a `+Y` rear stop wall). Open-bottom USB holders support up to `30 × 75 mm` bodies within the `R = 60.5 mm` disc circle, with maximum body thicknesses of `6.1 mm` (CD), `10.1 mm` (Blu-ray), and `10.1 mm` (DVD); connector dimensions can require additional clearance. The USB cradle's `1.6 mm` left outer wall (`X = 6.2..7.8 mm`) fuses at full `Z = 0..3.2 mm` height into the dovetail base without thin overhangs or bridges. Place each part flat on the build plate and slice separately without supports; 3MF output is disabled. Physical printing and durability have not been validated; artwork is printed separately.
- **Themes & Appearance:** Settings → General → Appearance offers five first-party presets (Obsidian, Midnight, Emerald, Crimson, High Contrast), accent/density/corner/scale/motion controls, separate Console Mode themes, and data-only `*.coldshelf-theme.json` v1 import/export. Opt-in **Code-based theme packages (`.cstheme` v2)** add sanitized/scoped CSS, validated bundled fonts/images/static SVGs/background videos, optional Ed25519 publisher signatures, an instant **Theme safe mode** kill-switch, and CSP-sandboxed Component SDK v1 widgets (disabled by default; zero filesystem/IPC/credential access). Developers can use `coldshelf theme init | keygen | pack | verify | sdk-schema`. Playnite themes were used only as research inspiration; none are imported or executed. See [THEMING.md](./THEMING.md).
- **Tactile Hardware Vault Console UI:** React 19 + TypeScript + Tailwind CSS v4 studio with adaptive `mouse | keyboard | gamepad` HUD footer, `Q/E` (`LB/RB`) tab navigation, 3D Virtual Shelf inspector, Media Inserted Ritual overlay, In-Box Extras viewer, and 100% **EN / TR** localization.
  The console slider displays only screenshots. On startup, ColdShelf prepares up to eight per game in the background with at most two concurrent requests, storing them in the local artwork cache for later reuse. Use the right stick horizontally in slider view or vertically in grid view; D-pad down returns to the first game, or jumps to the last when already at the start.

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

# 9. Run isolated synthetic large-library catalog & deduplication benchmarks
coldshelf benchmark --sizes 100,500,2500 --json

# 10. Scaffold, sign, pack, and verify a .cstheme v2 code-based theme package
coldshelf theme init ./my-theme --name "My Theme" --with-component
coldshelf theme keygen --out ./theme-key.json
coldshelf theme pack ./my-theme --output ./my-theme.cstheme --sign-key ./theme-key.json
coldshelf theme verify ./my-theme.cstheme
coldshelf theme sdk-schema
```

Restore stages the archive in a durable same-filesystem workspace (`.coldshelf-op-<id>`) before touching destination files, checking available space and filesystem capabilities first. The desktop wizard displays the destination, existing-file conflicts (up to 500 paths from volume 1's checksum list), available vs required space, and recovery strategy options (`Safe backup & rollback` vs `Direct replace without rollback`), reporting unsupported filesystems (such as read-only mounts, cross-filesystem targets, network shares, or FAT32/exFAT for hard-linked saves) explicitly. When an operation fails or is interrupted, desktop game and save restore records persist until the user rolls back replaced files, resumes from the verified stage, or explicitly dismisses the notice; sudden hardware power-loss write-cache behavior depends on the host OS and storage hardware.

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

# Frontend type-check, Vitest suites (Print Studio 3D + user flows + i18n parity), Visual QA, and production bundle
npm run typecheck
npm test
npm run qa:visual
npm run build

# Rust workspace tests (unit, scene IR, STL, parity, CLI, IPC contract), Clippy, and build
cargo test --workspace -j 1
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace

# Run Tauri v2 desktop application in dev mode or build production binary
npm run tauri dev
npm run tauri build
```

### Automatic Local CI

Install the repository-provided Git hook once (no extra dependency or Husky required), then every push automatically runs the local CI checks selected for the changed files:

```bash
npm run hooks:install
```

Run the same full local CI manually with `npm run ci:local`. It runs the frontend checks, local Rust tests and Clippy, and then the Rust checks in the Linux Docker Compose `dev` service. Use `npm run ci:local:fast` or `node scripts/ci-local.mjs --skip-docker` when Docker is intentionally unavailable; run `node scripts/ci-local.mjs --help` for all options.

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

Users can also opt in to **Include beta releases** under **Settings → About → Software Updates** (disabled by default) to include GitHub beta prereleases during update checks. When a beta release includes a signed `latest.json` manifest (Windows NSIS and Linux AppImage), it can be installed in-app with the same signature verification; unsigned or Debian beta releases open the GitHub Release page so the user can review notes and download the installer safely.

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

These commands do not create commits or tags. They refuse to proceed when existing versions disagree; resolve any mismatch first. Review and commit the changes. Select a branch as the workflow ref to use its workflow definition.

For AI-assisted project changes, the [project-versioning skill](./.github/skills/project-versioning/SKILL.md) selects a patch or minor bump once the complete user request has been implemented and validated. Read-only or incomplete requests do not trigger a bump.

To promote a published beta, run **Signed stable release** in the default `promote-beta` mode. Leave `tag` empty to select the published beta with the highest beta number for the selected workflow ref's `package.json` version, or provide a beta tag such as `v0.32.0-beta.27` explicitly. The workflow rebuilds and signs the Windows and Linux installers from that beta's commit. If all checks pass, it creates the corresponding stable tag (for example, `v0.32.0`), publishes the signed assets and `latest.json`, and marks the release as latest. The beta release itself remains unchanged. If no matching beta is published, the workflow fails without releasing.

Alternatively, create and push a matching stable tag such as `v1.2.3`, then run **Signed stable release** in `stable` mode. Leave `tag` empty to use the selected workflow ref's `package.json` version, or provide the existing stable tag explicitly. Beta builds remain prereleases and do not become latest; until a signed stable release exists, update checks may report an error.

---

## Documentation

- [SPEC.md](./SPEC.md) &mdash; Archive format specification (`coldshelf.toml` v1.0/v1.1, `coldshelf-vault.toml` v1.2, `checksums.b3`, 2 GiB chunking, split ISO layout, `BoxArtScene` IR, `PhysicalSpecsCatalog`, STL tolerances)
- [ARCHITECTURE.md](./ARCHITECTURE.md) &mdash; Crate &amp; module boundaries, Tauri v2 IPC &amp; capability isolation, Single-Source Scene Engine, clean-room store adapters, and Zero-Hardcoding Law
- [THEMING.md](./THEMING.md) &mdash; Playnite theme research inventory, native theme contract v1, `.cstheme` v2 code-based packages, Component SDK v1, threat model, and safety gates
- [ROADMAP.md](./ROADMAP.md) &mdash; Phased project roadmap (Phases 0&ndash;3)
- [PROGRESS.md](./PROGRESS.md) &mdash; Chronological engineering log, benchmarks, and verification history

---

## Ownership, Licensing &amp; Contributing

ColdShelf is created and owned by **meganss** ([meganss.com.tr](https://meganss.com.tr)).

ColdShelf is currently **Source-Available (All Rights Reserved &mdash; Contribution Only)** under [LICENSE](./LICENSE). You may view, fork, and compile the repository locally to develop and submit Pull Requests to the official upstream repository; redistribution of source or binaries without prior written permission from **meganss** is prohibited until the planned v1.0 open-source transition.

All contributions are governed by [CONTRIBUTING.md](./CONTRIBUTING.md), including the **Contributor License Grant**, the **Clean-Room Implementation Policy**, and the **Zero-Hardcoding Engineering Law**.
