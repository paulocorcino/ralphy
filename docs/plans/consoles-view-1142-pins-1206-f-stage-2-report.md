# Stage 2 — Research and raise oxfmt and shellcheck — Post-stage report

**Backlog items:** #1206
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-f.md

## Files changed

- `.github/workflows/ci.yml` — `OXFMT_VERSION` 0.82.0 and `OXFMT_SHA256`;
  `SHELLCHECK_VERSION` 0.12.0 and `SHELLCHECK_SHA256` (env block).
- `crates/xtask/src/gate/steps.rs` — the `oxfmt` step runs `oxfmt@0.82.0`.
- `crates/xtask/tests/ratchets/tool_pins.rs` — `PINNED_TOOLS` expects oxfmt 0.82.0.
- `docs/lint/pins.txt` — oxfmt 0.82.0, shellcheck 0.12.0; `As of 2026-12-09` (unchanged date).
- `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` — Stage 2 section:
  sources, breaking changes, checksums, measured result.

## Gate results

- Red: with only `tool_pins.rs` raised, `tool_pins::ci_installs_the_pinned_tools`
  failed with "ci.yml must pin oxfmt 0.82.0"; green after the raise.
- Full gate `cargo run -q -p xtask -- gate` run with shellcheck 0.12.0 first on
  `PATH` (Windows release zip in `target/s2r/scbin`): exit 0, every row ok
  (source-pins is the full-mode skip), after the SC2337 fix.
- `drift.py age docs/lint/pins.txt`: exit 0, every tool current, research not required.

## Acceptance criteria audit

- C2.1 — pin ratchet accepts oxfmt 0.82.0: pass.
- C2.2 — `SHELLCHECK_VERSION: "0.12.0"` in `ci.yml`: pass.
- C2.3 — full local gate: pass (exit 0).
- C2.4 — research note names both releases' changes with links (`oxfmt_v0.82.0`): pass.

## Deviations from plan

- `.github/workflows/release.yml` — consequence: the actionlint gate row (shellcheck
  0.12.0, new SC2337) failed on 3 `daemon status | grep -q` pipes; each now reads a
  here-string.

- No `style: format with oxfmt 0.82.0` commit: oxfmt 0.82.0 in write mode changed no file.
- shellcheck 0.12.0 reports nothing on the 10 tracked `.sh` files, but actionlint
  (shellcheck over `run:` steps) found 4 new SC2337 sites. Fixed in place:
  `.github/workflows/ci.yml` (`no-changelog` label check) and, as a consequence
  outside the file list, `.github/workflows/release.yml` (3 macOS `daemon status`
  checks): each grep reads a here-string instead of a pipe.
- `.github/scripts/fetch-shellcheck.sh`, `docs/lint/gate.py`, `docs/lint/lint-transition.md`,
  `changelog.d/1206.md` unchanged: the script reads the pins from `ci.yml`, gate.py and
  lint-transition quote no oxfmt version, and no shipped file changed.

## Surprises / notes

- The machine's `shellcheck` (WinGet) is still 0.11.0; the parent should provision
  0.12.0 for later local gates.
- `lint-transition.md` row 0.1 keeps "0 sites on 8 files (shellcheck 0.11.0)": it is
  the measurement of that slice, not a pin. Today there are 10 files, still 0 sites.
