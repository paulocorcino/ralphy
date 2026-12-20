# Stage 1 — Always on is a field of the desk record — Post-stage report

**Backlog items:** #755, ADR-0083 D10
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `crates/ralphy-daemon/src/desk.rs`: `DeskRecord::always_on`, the `locked` pattern.
- `crates/ralphy-daemon/src/desk/apply.rs`: `WindowFields::always_on`.
- `crates/ralphy-daemon/src/desk/apply/changes.rs`: `merge_window` sets it.
- `crates/ralphy-daemon/src/desk/apply/tests.rs`: `a_desk_change_sets_always_on`, `always_on_off_is_not_written`.
- `crates/ralphy-daemon/assets/ui/wb-desk-sync.ts`: `setLabels` copies `alwaysOn`.
- `crates/ralphy-daemon/assets/ui/wb-types.d.ts` (outside the list): `alwaysOn` on `DeskRecord` and `DeskWindowFields`.
- `crates/ralphy-daemon/src/desk/tests.rs` (outside the list): the `record` helper uses `..DeskRecord::default()`, so the file stays at 464 lines.
- `crates/ralphy-daemon/ui-tests/fixtures/api-desk--apply-cases.json`: two cases.

## Gate results
Targeted nextest (3 tests) pass; `node --test ui-tests` 2130 pass; red mutation seen (below). Stage gates run by the verify script.

## Acceptance criteria audit
- C1.1, C1.2, C1.3: pass (nextest). C1.4: pass (`every shared case gives the desk the daemon gives`).

## Deviations from plan
- `wb-desk-records.ts` is not changed: its record shape is the `DeskRecord` type in `wb-types.d.ts`, and no console field feeds `alwaysOn` yet (a later stage).
- `wb-types.d.ts` and `desk/tests.rs` edited: the type and the struct literal needed them.

## Surprises / notes
- red: `desk/apply/changes.rs` merge of `always_on` removed fails all three Rust proofs.
