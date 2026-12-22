# Stage 2 — windows-sys is declared once in the workspace — Post-stage report

**Backlog items:** #1450 (operator's request of 2026-12-22)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-a.md

## Files changed
- `Cargo.toml` — `[workspace.dependencies]` gains `windows-sys = "0.101"` (no features).
- `crates/ralphy-cli/Cargo.toml` — the `[target.'cfg(windows)'.dependencies]` entry and the
  `[target.'cfg(windows)'.dev-dependencies]` entry take `workspace = true`, features kept.
- `crates/ralphy-core/Cargo.toml` — `workspace = true`, features kept.
- `crates/ralphy-daemon/Cargo.toml` — `workspace = true`, features kept; the `windows` entry not touched.
- `crates/ralphy-proc-util/Cargo.toml` — `workspace = true`, features kept.
- `crates/ralphy-tray/Cargo.toml` — `workspace = true`, features kept.
- `crates/xtask/tests/crate_dependencies.rs` — new test `windows_sys_comes_from_the_workspace` (text scan of
  `crates/*/Cargo.toml`, names file and line of each pin); module doc gains one line.
- `docs/plans/resources-1449-a-stage-2-report.md` — this report.

## Gate results
- Red: before any edit, `windows_sys_comes_from_the_workspace` failed and named all seven pins
  (ralphy-cli x2, ralphy-core, ralphy-daemon, ralphy-proc-util, ralphy-tray).
- Green: `cargo nextest run -p xtask --locked -E 'test(windows_sys_comes_from_the_workspace)'` passed.
- `cargo nextest run -p xtask --locked --retries 2`: 300 run, 300 passed.
- `cargo metadata --locked --format-version 1 --no-deps`: exit 0 (the lock would not change).
- Whole suites of the changed crates (`--locked --retries 2`): ralphy-proc-util, ralphy-core, ralphy-tray,
  ralphy-daemon, ralphy-cli (results in the stage log; see Surprises).
- `Cargo.lock`: unchanged from `0088e1609`.
- First verify run: `gate --fast` stopped at the `fmt` row (rustfmt wanted line breaks in the new test). Fixed
  with `cargo fmt --all`, which changed only `crate_dependencies.rs`; the stage commit was amended (unpushed) to
  keep one commit per stage. `cargo fmt --all --check` then passed.

## Acceptance criteria audit
- C2.1 (ratchet test named and passing): done.
- C2.2 (root pins `windows-sys = "0.101"`): done.
- C2.3 (`Cargo.lock` unchanged since `0088e1609`): done.

## Deviations from plan
- None in the file list. Every changed file is on the stage's list.

## Surprises / notes
- The ratchet's red run was on the unmodified manifests: the six crate pins (seven lines) were the mutation,
  and the test named each one. No other test in `xtask` reads those lines.
- The new test reports paths with a `..` segment (`crates/xtask/../ralphy-cli/Cargo.toml`). Cosmetic only.
- The changed `Cargo.toml` files are not on the shipped surface (`crates/*/src/`, UI assets, `assets/`),
  so no changelog fragment is needed.
