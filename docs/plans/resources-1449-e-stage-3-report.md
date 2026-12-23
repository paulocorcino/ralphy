# Stage 3 — The two attention rows in the ADE — Post-stage report

**Backlog items:** #1454
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-e.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts`: kinds `memory-short` and `disk-nearly-full`;
  their text, the action `machine`, and an empty dot class.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts`: `actionTitle` for `machine`, `act` calls the new
  `openMachine`, which sends `workbench:machine-open` (`daemon: null` for this daemon).
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the event `workbench:machine-open`.
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts`: `init` listens to the event; `openSummary` opens the
  summary under that daemon's key (`local` for `null`).
- `crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs` (new) and `ui-tests/index.mjs` (import).

## Gate results
See the verify script stamp (`gate --fast`). The five proofs C3.1-C3.5 pass.

## Acceptance criteria audit
- C3.1-C3.5: each named test passes. C3.4 holds because the daemon sends `dismissable: false`.

## Deviations from plan
None. The red run showed 4 of 5 tests failing; the Dismiss test passes before the change because the fixtures
already say `dismissable: false`.

## Surprises / notes
- A peer's daemon id is read by `daemonOfRef`, which accepts only a 26-character ULID head.
