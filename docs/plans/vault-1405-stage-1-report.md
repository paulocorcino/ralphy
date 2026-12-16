# Stage 1 — A hidden field shows dots and the eye loads its value to edit — Post-stage report

**Backlog items:** #1404
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts`: `FormRow.stored`; `placeholderOf`, `canLoad`, `load` (through `vault.reveal`); a load that answers after a close or a cancel is dropped.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: `:placeholder="placeholderOf(row)"` and the eye button `Load value` beside Drop, bindings only.
- `crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs`: tests of C1.1 to C1.4.
- `changelog.d/1404.md`: `kind: internal`.
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css`: see Deviations.

## Gate results
Targeted: the whole ADE UI suite passes (2092 pass, 0 fail). The verify script runs the gate after the commit.

## Acceptance criteria audit
- C1.1 to C1.4: the four named tests pass.
- C1.5: fragment is `kind: internal`.
- Red, one mutation each: `canLoad` returns false fails C1.1; `before` of a stored row set to "x" fails C1.2; `load` asks for field "user" fails C1.3; `cancel` keeps the form fails C1.4. Each failed only its own test.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` (consequence, not in the file list): the form row grid had one 24px cell for Drop, so the eye needed room. The last column is now `3.5rem`, and `.vault-form-acts { grid-column: auto; }` overrides the `grid-column: 4` of `.vault-field-acts`. Stage 5 and 7 touch this file too.

## Surprises / notes
- The eye hides after the value is loaded (the row has a value), as the placeholder does. A kept row whose kind was changed in the form gets no eye (`kind === kindBefore`).
