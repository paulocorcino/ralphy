# Stage 2 - Show each project read failure once - Post-stage report

**Backlog items:** #1134
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed
- `wb-projects-errors.ts`: fold failed project and peer reads into scoped notices by raw reason.
- `wb-projects-store.ts`: expose the notices through `readNotices`, retaining independent read state.
- `wb-projects-fleet.ts`: clear an obsolete failed read when a fleet 404 confirms compatibility.
- `index.html`: render the notices in one iteration with the existing side-error component.
- `wb-projects-errors.test.mjs`: cover equal and different reasons, scope, and last-good times.
- `wb-projects-store.test.mjs`: assert displayed notices, retained lists, recovery, and fleet 404.
- `ui-tests/index.mjs`: import the new focused test.
- `changelog.d/ade-fixes-1132-1137.md`: include the Projects panel capability.

## Gate results
- Workspace build passed: `cargo build --locked --workspace`.
- Stage verifier ran the focused store suite and fast gate. The focused suite passed.
- Fast gate: every executed step passed except the initial editorconfig-checker and oxfmt steps.
  Their exact commands passed after formatting and LF normalization; unrelated green steps
  were retained as AGENTS.md requires. Workspace tests and doctests were skipped by fast mode.
- Complete UI suite: 1,735 tests passed, zero failed, 91.3 seconds.
- Ratchets: 297 passed. Daemon source pins: 220 passed.
- New focused file passed alone after reverting the mutation.
- Red alone: changing the equal-reason comparison to inequality restored two independent
  notices and failed the new regression. Under that mutation the complete UI suite reported
  1,734 passes and exactly that one failure. The mutation was reverted.
- Scratch Chromium check passed: a fleet-only failure named Peers; after stopping only the
  owned scratch daemon, one combined notice appeared while both project lists remained.
- Whitespace check passed. Editorconfig was checked again after writing this report.

## Acceptance criteria audit
- [x] Equal underlying reasons produce one notice naming projects and peers.
- [x] Different reasons produce two scoped notices; a single failure names Projects or Peers.
- [x] Last-good times remain independent, including two times within one combined notice.
- [x] Initial failures stay visible; retained successful lists recover after successful reads.
- [x] Fleet 404 remains compatible and does not retain an obsolete failure notice.

## Deviations from plan
Execution paused for an out-of-scope line-ending failure in the Stage 1 report. The user
approved normalization and resumption. The parent normalized that report's working file;
its committed bytes already used LF, so this required no content change or extra commit.
No Stage 2 code scope changed. No coauthor trailer was added because no executor identity
was supplied, as directed by the parent.

## Surprises / notes
The local Stage 1 report had CRLF while its committed copy already had LF. New reports
must be written explicitly with LF and checked after creation.

The browser used an isolated scratch store and controlled API replies. Its owned daemon
was terminated through its process handle. The user's daemon was untouched. Screenshot:
`.ralphy/screenshots/stage-2-read-failure.png`.

Evidence: `target/stage-2-verify.log`, `target/stage-2-ui-mutation.log`, and
`target/stage-2-build.log`. The initial verifier log preserves the two failed formatting
steps; the exact reruns passed.
