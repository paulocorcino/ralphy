# Stage 4 — Delete files from the focused tree — Post-stage report

**Backlog items:** #1137
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed

- `docs/DESIGN-SYSTEM.md`: document the tree-local Delete and Cmd+Backspace shortcut.
- `assets/ui/wb-files-delete.ts`: share targets, whole-selection protection and event emission between the menu and keys; reject text fields and unrelated chords.
- `assets/ui/wb-files-menu.ts`: use the shared delete menu row.
- `assets/ui/wb-files-mount.ts`: handle deletion before the existing properties and selection keys.
- `ui-tests/wb-files.test.mjs`: move the existing delete owner into the expanded behavioral test.
- `ui-tests/wb-files-delete.test.mjs`: drive mounted keys and menu targets, real confirmation, protected selections, text fields and both platform chord results.
- `ui-tests/index.mjs`: import the expanded owner.
- `changelog.d/ade-fixes-1132-1137.md`: describe keyboard deletion and retain the previous capabilities within 140 characters; use `kind: feature`.

UI and test paths above are under `crates/ralphy-daemon/`.

## Gate results

- `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-4.py`: focused suites passed. The fast gate ran to completion; five checks initially failed within this stage. Every other executed row passed; only the declared workspace-test and doctest rows were skipped.
- All five failed checks passed after corrections, using their log commands: oversized, markdownlint, oxlint, oxlint-types and lint-added. Successful checks were retained without repetition, as AGENTS.md requires. The initial verifier returned 1; each corrected check returned 0.
- `cargo build --locked --workspace`: passed on final source.
- `node --test crates/ralphy-daemon/ui-tests/wb-files-delete.test.mjs`: passed on final source, including the isolated Mac-platform process.
- Full UI suite in the fast gate: passed (1735 top-level tests, about 91 seconds).
- Key-disconnection mutation: owner failed alone and was the only failing owner in the full UI suite. The mutation suite used `--test-force-exit` after the tests, then production was restored and the focused test passed.
- Protected-target-guard removal: the same owner failed alone; restored green.
- Chromium with an isolated daemon/store and scratch repository: Cancel preserved both selected files byte for byte; Confirm removed both; Delete edited rename/search text and the Monaco model without deleting the remaining file. Final scratch script exited 0; screenshot: `.ralphy/screenshots/stage-4-delete.png`.
- `git diff --check`: passed before report creation.

Original verifier logs: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-4-{focused-1,fast}-20261203-*`.
Mutation logs: `.ralphy/stage-4-red-alone-clean.log`, `.ralphy/stage-4-red-suite-clean.log`, `.ralphy/stage-4-red-protected.log`.

## Acceptance criteria audit

- [x] Menu and mounted key emit identical project, paths, titles and folder flags for two selected rows, an unselected focused row, and a selected folder covering its child.
- [x] Cancel sends no writes; Confirm sends one delete per target with the checkout preserved.
- [x] A target set containing the root, `.git`, `.ralphy` or their children emits nothing through either entry point, including mixed selections and case variants.
- [x] Plain Delete and the Mac chord run only for a valid tree target; non-Mac Meta+Backspace, unrelated modifiers and text fields do not run deletion.
- [x] Existing F2, Alt+Enter and Escape behavior remains covered by the focused suites.
- [x] The shortcut is component-local; the browser code editor retains Delete.
- [ ] Native macOS browser Cmd+Backspace check remains pending before release. The automated platform-specific callback test passes.

## Deviations from plan

- No files outside the declared source/test/document allowlist changed. Optional test files were not needed.
- The existing menu delete owner moved to the declared new test file so one test owns parity and refusal.
- No executor name or email was supplied, so the commit omits the coauthor trailer rather than inventing an identity.
- Verification followed the repository rule to rerun failed steps only after the initial fast gate; successful checks were not repeated.

## Surprises / notes

- `underProtectedDir` allows a note directly under `.ralphy/notes`. The shared tree action checks each path segment through that helper, as this stage refuses every protected descendant. Daemon enforcement is unchanged.
- Wunderbaum Ctrl-click changes selection without moving the focused row. In the browser, a still-focused `.ralphy` row was correctly refused; ArrowDown moved focus onto the selected file before deletion.
- Initial edits read through Python's Windows default encoding damaged existing non-ASCII text. All affected existing files were reconstructed from HEAD with explicit UTF-8 decoding, and the intended edits were reapplied. The initial mutation log also contains an upload-label failure from that error; the clean mutation logs supersede it and show only the delete owner failing. Final diffs preserve existing non-ASCII text.
- Browser automation used `.ralphy/stage-4-browser.py` and a fresh scratch daemon; the installed daemon was not restarted.
