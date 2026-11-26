# ColdShelf

**Digital-to-Physical Game Preservation & Cold Storage Studio** (Windows & Linux / Steam Deck).

ColdShelf reverses the "Disc-to-Digital" shift: archive your installed PC games onto physical media you own (USB flash drives, MicroSD cards, external HDDs/SSDs, or split burn-ready `Disk1.iso`, `Disk2.iso` optical images) as immutable **Cold Storage**, free up primary SSD space, and restore & verify games back to your SSD on demand.

---

## Core Design Principles

1. **Cold Storage, Not Direct Play:** Games are stored compressed (`tar` + `zstd`) with `blake3` verification and extracted back to your SSD for native playback.
2. **Media-Agnostic & Multi-Volume:** Works identically on single drives and multi-volume splits (`Part 1`, `Part 2`, or optical `Disk1.iso`, `Disk2.iso`).
3. **Read-Only Base:** Archives are immutable by default. Official stores (Steam, GOG, Epic) handle license checks and delta updates after restoration.
4. **Decoupled Core ("Digital Legacy"):** All core logic lives in `crates/coldshelf-core` and `crates/coldshelf-cli` using open, plain-text/standard formats (`TOML`, `tar`, `zstd`, `blake3`) so archives remain recoverable decades from now without the GUI.
5. **100% Clean-Room:** Original Rust + TypeScript codebase. No GPL or external launcher code copied.

---

## Documentation

- [SPEC.md](./SPEC.md) — Formal `coldshelf.toml` schema, multi-volume rules, checksums, and split ISO specification
- [ARCHITECTURE.md](./ARCHITECTURE.md) — System design, crate boundaries, Tauri IPC contracts, store adapters, and future extension hooks
- [ROADMAP.md](./ROADMAP.md) — Master phased checklist (Phases 0–3)
- [PROGRESS.md](./PROGRESS.md) — Chronological engineering log and verification history
- [LICENSE](./LICENSE) — Source-Available (Contribution-Only) license terms
- [CONTRIBUTING.md](./CONTRIBUTING.md) — PR workflow and Contributor License Grant

---

## Prerequisites

- **Node.js** 20+ and `npm`
- **Rust** stable toolchain via [`rustup`](https://rustup.rs/)
- **Windows:** Visual Studio 2022 Build Tools ("Desktop development with C++") and Microsoft Edge WebView2
- **Linux / Steam Deck:** `webkit2gtk`, `gtk3`, `librsvg2`, `libssl-dev`, `build-essential` (per Tauri v2 prerequisites)

---

## Development Commands

```bash
# Install frontend dependencies
npm install

# Type-check & build React + TypeScript frontend
npm run typecheck
npm run build

# Verify Rust workspace (requires Rust + C++ toolchain)
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets

# Run Tauri v2 desktop studio in dev mode
npm run tauri dev
```

---

## Docker Development & Testing

If Rust / MSVC Build Tools are not installed on the host, you can run the full frontend + Rust workspace build, test, and clippy suite inside Linux Docker:

```bash
# Build the ColdShelf Linux dev/test container
docker compose build

# Start Vite UI dev server at http://localhost:1420
docker compose up

# Run full frontend + Rust verification suite inside Docker
docker compose run --rm dev sh -c "npm run typecheck && npm run build && cargo check --workspace && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings"
```
