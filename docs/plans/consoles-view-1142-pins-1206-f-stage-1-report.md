# Stage 1 — Raise oxlint, typos, html-validate and stylelint — Post-stage report

**Backlog items:** #1206
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-f.md

## Files changed
- `.github/workflows/ci.yml` — OXLINT_VERSION 1.97.0 + OXLINT_SHA256, TYPOS_VERSION 1.53.0 + TYPOS_SHA256, HTMLVALIDATE_VERSION 11.27.0, STYLELINT_VERSION 18.2.0.
- `crates/xtask/src/gate/steps.rs` — html-validate@11.27.0, stylelint@18.2.0, oxlint@1.97.0 (oxlint and oxlint-types steps).
- `crates/xtask/tests/ratchets/tool_pins.rs` — expected OXLINT_VERSION 1.97.0.
- `docs/lint/gate.py` — OXLINT command uses oxlint@1.97.0.
- `docs/lint/lint-transition.md` — slice command quotes oxlint@1.97.0.
- `docs/lint/pins.txt` — As of 2026-12-09; the four raised versions.
- `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` — sources, sha256 table, rule diffs.

## Gate results
- Full gate `cargo run -q -p xtask -- gate`: exit 0, every row ok (source-pins skipped by design).
- `cargo nextest run -p xtask --locked -E 'test(/tool_pins|gate_mirrors|locked/)'`: 8 passed.

## Acceptance criteria audit
- C1.1 pass (tool_pins tests; mutating steps.rs oxlint back to 1.96.0 fails ci_installs_the_pinned_tools and pins_file_lists_every_pin).
- C1.2 pass, C1.3 pass, C1.4 pass, C1.5 pass, C1.6 pass.

## Deviations from plan
None. `_typos.toml` untouched (no false positive).

## Surprises / notes
- `oxlint --rules --format json` run inside a git-ignored folder (e.g. `target/`) prints a "no files" report instead of the rule list; run it outside the repo.
- html-validate 11.27.0 adds `aria-allowed-attr` and `no-deprecated-aria-attr` as `error` in the recommended preset; they report nothing on the ADE markup.
- Both checksums match GitHub's published asset digests.
