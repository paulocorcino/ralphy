# Stage 3 — Peer header states in the ADE — Post-stage report

**Backlog items:** #1453 (ADE)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-d.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` — `MeterEntry.state` is `live | disconnected | unsupported`
  and `at` may be null; `entryOf` returns only a live entry; new `disconnectedShown(g)`, `summaryTitle(g)`;
  `meterTitle(g)` starts with "WSL virtual machine · " when the environment starts with `WSL` (`wslPrefix`).
  No `wb-machine-meter.ts` (parent ruling).
- `crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html` — the `.machine-meter-off` word "Disconnected".
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html` — `:title` on the summary head.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` — `.machine-meter-off`.
- `crates/ralphy-daemon/ui-tests/wb-machine-peers.test.mjs` (new), `index.mjs` — C3.1–C3.4 on `machine-meter--fleet`.
- `docs/design-system/machine-meter.md` — the three states and the WSL rule.
- `changelog.d/1453.md` — feature fragment.

## Gate results
`gate --fast`: every row ok (ui-tests 2189 passed). Workspace tests not run (UI-only change).

## Acceptance criteria audit
C3.1–C3.4 pass. red: `wb-machine-store.ts` `disconnectedShown` compares with `"unsupported"` fails
"a disconnected peer header shows Disconnected" (and the unsupported test, which shares the word).

## Deviations from plan
- `crates/ralphy-daemon/ui-tests/wb-machine-meter.test.mjs`: consequence. Its `LOCAL` and `PEER` headers
  gained an `environment`, which a real `Group` always has and the store now reads.

## Surprises / notes
- Load-flaky `the menu reads the setup status again on workbench:setup-reread` failed once in a mutation run only.
