## Summary
<!-- Concise description of what this Pull Request changes and why. -->

## Related Issues / Roadmap Phase
<!-- e.g., Phase 2.8 / Fixes #123 -->

## Verification Checklist
- [ ] `cargo test --workspace -j 1` passes with zero failures (including `ts-rs` IPC contract & round-trip tests)
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with zero warnings
- [ ] `npm run typecheck` (`tsc --noEmit`) passes cleanly
- [ ] `npm test` (Vitest user flows & `i18n.parity.test.ts` for `en.json` / `tr.json`) passes cleanly
- [ ] `npm run build` succeeds
- [ ] All user-facing UI strings use `react-i18next` keys in both `en.json` and `tr.json` (zero hardcoded UI text)

## Policy & Legal Acknowledgments (Mandatory)
- [ ] I have read and agree to the **Source-Available PR-only [LICENSE](../LICENSE)** (no redistribution or commercial use without permission).
- [ ] I agree to the **[CONTRIBUTING.md](../CONTRIBUTING.md) Contributor License Grant** (granting the Project Owner a perpetual, irrevocable license to use and re-license my contribution, including under a future OSI open-source license).
- [ ] My changes adhere strictly to the **Clean-Room Implementation Policy** (zero GPL/C# launcher code copied) and the **Zero-Hardcoding Engineering Law** (no hardcoded game titles, franchise names, drive letters, or personal paths in production code).
