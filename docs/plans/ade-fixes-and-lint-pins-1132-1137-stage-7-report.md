# Stage 7 — Update lint tool pins — Post-stage report

**Backlog items:** #1132
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed
- rust-toolchain.toml: Rust 1.100.1.
- .github/workflows/ci.yml: Rust 1.100.1, oxlint 1.96.0, tsgolint 7.0.2009, oxfmt 0.81.0, HTML Validate 11.24.0 and three archive checksums.
- .github/workflows/release.yml: all eight Rust toolchain pins.
- .github/workflows/capabilities.yml, refresh-seed.yml and security.yml: matching Rust pins.
- crates/xtask/src/gate/steps.rs: matching four JavaScript tool versions.
- crates/xtask/tests/ratchets/tool_pins.rs: matching expected versions.
- docs/lint/gate.py: matching oxlint and tsgolint commands.
- docs/lint/lint-transition.md: matching oxlint fix command.
- docs/lint/pins.txt: exact target versions and registry check date.
- docs/plans/ade-fixes-and-lint-pins-1132-1137-tool-research.md: primary sources, hashes, rule comparisons, formatting evidence and recovery.
- wb-console-terminal-link.ts:257, wb-console-dormancy.ts:95 and wb-console-spawn.ts:313: explicit void return types; each existing never guard now returns its value at lines 304, 112 and 324 respectively.
- docs/plans/ade-fixes-and-lint-pins-1132-1137.md: parent-prepared user-approved semantic cleanup allowance.
- docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-7.py: matching explicit allowed files.
- This report records the stage results. The existing changelog fragment is unchanged and valid.
- Formatter-produced files: none. The three TypeScript edits above are the explicitly approved semantic lint cleanup.

## Gate results
- PASS: cargo build --locked --workspace.
- PASS: focused tool_pins ratchets, 3 tests.
- Initial required Stage 7 verification/full gate: exit 1 only for oxlint-types, at the three never guards. All other executed rows were ok; source-pins was the declared full-mode skip.
- PASS in that full run: 1738 UI tests, 297 xtask tests and 3657 workspace tests (3954 Rust tests total), and workspace doctests. Nextest had 14 existing skips and reported 5 leaky tests while exiting 0.
- Initial full log: docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-7-full-20261203-085059-179.log.
- PASS after the approved cleanup: exact failed oxlint-types command, ordinary oxlint, tsc, oxfmt, ast-grep scan, oversized and lint-added --base main.
- PASS after cleanup: 47 existing focused tests in wb-console-dormancy.test.mjs, wb-console-terminal.test.mjs, wb-console-terminal-channel.test.mjs and wb-console.test.mjs.
- PASS: oxfmt 0.81.0 processed 249 configured TypeScript files without a formatter delta.
- PASS: editorconfig-checker and git diff --check after writing this report.
- The already-green full-gate rows are retained. The parent runs the final complete end-to-end gate after this commit.
- drift.py age exits 1 for the deliberately unchanged shellcheck update. This is a research signal; the research note explains all remaining drift.

## Acceptance criteria audit
- [x] Every active occurrence uses the exact five target versions.
- [x] Checksums of the actual downloaded Linux archives match CI.
- [x] Existing tool-pin ratchets pass.
- [x] The only failed full-gate row passes after the explicitly approved guard cleanup; all other executed rows passed.
- [x] Formatter impact measured: no delta, so no formatter-only commit is needed.
- [x] Each exhaustive switch retains its never assignment; no lint policy, suppression or debt baseline changed.

## Deviations from plan
The first full gate found the documented tsgolint non-call void fix in three
existing guards. Execution stopped at the original formatter-only scope
boundary. The user then explicitly authorized the three semantic cleanups and
plan/verifier synchronization. The parent amended both support files. The
failed step and affected checks were rerun; already-green full-suite checks
were retained under the repository retry rule and the parent's instruction.
No executor identity was supplied, so no co-author identity was invented.

## Surprises / notes
Rust/Clippy has 1106 rules in both versions. Oxlint grows from 873 to 886
rules, matching its release notes; configured rule names remain valid.
Explicit void return annotations allow the never guards to return their values
while satisfying the existing consistent-return rule. Reachable behavior is
unchanged. No new tests were added. No workflow dispatch, push, release or
operator-daemon update was performed.
