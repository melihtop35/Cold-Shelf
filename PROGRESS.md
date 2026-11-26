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
