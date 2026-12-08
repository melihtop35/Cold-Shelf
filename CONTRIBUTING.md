# Contributing to ColdShelf

ColdShelf is created and maintained by **meganss** ([meganss.com.tr](https://meganss.com.tr)). Thank you for helping preserve digital games on physical cold storage! Please read these guidelines carefully before opening an issue or submitting a Pull Request.

---

## 1. Licensing & Contributor License Grant

ColdShelf is currently **Source-Available (All Rights Reserved — Contribution Only)** as defined in [LICENSE](./LICENSE). You may fork the repository and build it locally solely to prepare and test Pull Requests for the official upstream repository.

**Contributor License Grant:**  
By submitting a Pull Request (or any patch, code, documentation, or asset) to the ColdShelf repository, you represent that your contribution is your original work (or that you have the right to submit it) and you hereby grant **meganss** ([https://meganss.com.tr](https://meganss.com.tr)), the ColdShelf Project Owner, a **perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable copyright and patent license** to use, reproduce, modify, prepare derivative works of, publicly display, distribute, and **re-license your contribution under any future license chosen by meganss**, including an OSI-approved open-source license at v1.0 or final release.

---

## 2. Clean-Room Implementation Policy (Strict)

ColdShelf is a 100% original, clean-room Rust and TypeScript implementation:

- **NEVER** copy, translate, or adapt source code from GPL-licensed projects (such as Heroic Games Launcher) or C#-based Windows launchers (such as Playnite).
- Use only publicly documented or observable local manifest schemas (e.g., Steam `libraryfolders.vdf` / `appmanifest_*.acf`, GOG `goggame-*.info`, Epic `.egstore` / `LauncherInstalled.dat`).
- Do **not** include DRM circumvention, license bypass, or encrypted container extraction (Xbox / Microsoft Store / UWP containers remain strictly out of scope).

---

## 3. Architecture & Code Quality Standards

- **Decoupled Core ("Digital Legacy" Rule):** All archival, compression, checksum verification, manifest parsing, store detection, and ISO building logic must live in `crates/coldshelf-core` with zero GUI/Tauri dependencies.
- **Modularity:** Keep modules small, single-purpose, and aligned with [ARCHITECTURE.md](./ARCHITECTURE.md) and [SPEC.md](./SPEC.md).
- **Internationalization:** Every user-facing string in `src/` must use `react-i18next` keys in both `src/i18n/locales/en.json` and `src/i18n/locales/tr.json`. Zero hardcoded UI display text.

---

## 4. Pull Request Workflow & Verification Gates

1. Fork the repository and create a focused branch from `main` (e.g., `feat/steam-vdf-parser`).
2. Keep documentation up to date (`ROADMAP.md` / `PROGRESS.md` when completing roadmap items).
3. Install the dependency-free Git `pre-push` hook with `npm run hooks:install`. The hook runs `node scripts/ci-local.mjs --changed-only` before every push and skips expensive checks for documentation-only changes.
4. Run `npm run ci:local` before opening a Pull Request for the full Windows + Linux Docker CI sequence. If Docker is intentionally unavailable, use `npm run ci:local:fast` for the frontend and local Rust checks only.
   - Real-account, removable-media, restore-recovery, and network-storage checks for Phases 2.17–2.23 are documented in [MANUAL_TESTING.md](./MANUAL_TESTING.md); keep them separate from automated CI evidence.
5. Ensure **all** verification gates pass cleanly before opening or merging a PR:
   - `cargo test --workspace`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `npm run typecheck` (`tsc --noEmit`)
   - `npm test`
   - `npm run build`
6. Open a Pull Request clearly describing the change, tests run, and any spec impacts.
