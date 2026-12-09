# Stage 2 — Show the adapter's mark on each row — Post-stage report

**Backlog items:** #1145
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-b.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-agents.ts`: `RosterRow.mark?`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-mark.ts`: new; `markOf` and `paintMark`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: each row carries its mark; `paintMark` exposed.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: the mark slot.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css`: mark size, SVG fill, monogram square.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-mark.test.mjs`, `index.mjs`: tests C2.1 to C2.4.
- `docs/design-system/consoles-view.md`: status line.
- `changelog.d/1145.md`: feature fragment.

## Gate results
`gate --fast`: see the return to the parent. UI tests pass.

## Acceptance criteria audit
- C2.1 to C2.4: named tests run and pass; each was seen red alone.
- C2.5: no vendor id in the three modules.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: the `AgentRow` route type gets the optional `mark`.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the peer reply pin hash follows the new optional
  field, as the ratchet's exception allows (an older peer sends none; the row shows `bi-terminal`).

## Surprises / notes
- The brief says `AgentRow` in `wb-agents.ts`; the type there is `RosterRow`.
- `setSanitizedSvg` does not sanitize; `paintMark` runs `DOMPurify.sanitize` with the SVG profile first.
