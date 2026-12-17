# Stage 1 — Correct the stale facts of ADR-0083 and ADR-0088, and add the glossary terms — Post-stage report

**Backlog items:** #789
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-p.md

## Files changed

- `docs/adr/0083-an-idle-console-is-suspended-then-hibernated.md`: Cursor cell of the Context table and of the
  2026-11-15 D7 table now says a UUID that Ralphy makes, passed with `--resume`. The line references became
  symbols. A new amendment of 2026-12-17 keeps the root identity (PID, creation time, executable) in every
  container mode, and is listed in the header.
- `CONTEXT.md`: terms Custody record, Start queue and Console survey, after Work process.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`: not changed. No stale fact found.

## Gate results

Stage verify script: 11 of 15 checks pass before the commit. The four that fail need the commit (clean tree,
commit subject, scope, report). markdownlint and typos pass on the three files.

## Acceptance criteria audit

- C1.1 to C1.8: pass.

## Deviations from plan

- The amendment date is 2026-12-17, the date of the run.

## Surprises / notes

- None. ADR-0088 "Left open" has no stale fact.
