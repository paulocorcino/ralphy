# Stage 1 — ADR-0032 amendment, ADR-0072 D7 pointer and the CONTEXT.md term — Post-stage report

**Backlog items:** #1138
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-c.md

## Files changed
- docs/adr/0032-daemon-mode-supervised-launcher.md: new last section `## Amendment (2026-12-06, #1138)`, *Proposed.*, decisions 1-9 (8 from the issue + same-on-every-start), Consequences (ralphy-pty order fact), Compliance (six test names).
- docs/adr/0072-the-security-model.md: header line `Amended 2026-12-06: D7, ...`; D7 gains one sentence pointing to the ADR-0032 amendment.
- CONTEXT.md: `**Shell environment**:` term before `**Idle (console)**:`, with `_Avoid_: login env, profile env.`

## Gate results
gate --fast: passed, exit 0 (first run failed MD024 on the duplicate heading; fixed).

## Acceptance criteria audit
C1.1-C1.4 pass via the verify script. C1.5: gate --fast.

## Deviations from plan
The new section's consequences heading is `### Consequences of the shell environment amendment`, not `### Consequences of this amendment`: that heading already exists (line 432) and markdownlint MD024 refuses a duplicate.

## Surprises / notes
- ralphy-pty (`crates/ralphy-pty/src/lib.rs` ~L186) applies all env_remove before all env, so phase D must filter the merged map, not rely on builder call order. Recorded in the amendment's Consequences.
- `git check-ignore` does not report the report file as ignored in this worktree; it was not staged.
