# Stage 6 — Follow project rekeys in the live ADE — Post-stage report

**Backlog items:** #1135 (read trigger and live page)
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed
| File and location | Change |
| --- | --- |
| `docs/adr/0036-workbench-daemon-integration-protocol.md:773` | Define Git-config invalidation before the implementation. |
| `docs/ARCHITECTURE.md:236` | Add the invalidation trigger to the fact index. |
| `crates/ralphy-daemon/src/routes/presence.rs:170` | Add config stamps to the existing blocking observation and retain its timer, Repos push and shutdown signal. |
| `crates/ralphy-daemon/src/routes/presence/repo_stamps.rs:8` | Stamp only registered hash roots, resolving Git pointers and shared worktree config with the existing Git-read helpers. |
| `crates/ralphy-daemon/src/routes/presence/tests.rs:5` | Drive production stamps and the Repos push decision through config and registry changes. |
| `crates/ralphy-daemon/assets/ui/wb-console-session.ts:393` | Find one canonical row by host daemon, session and optional record identity. |
| `crates/ralphy-daemon/assets/ui/wb-console-feeds.ts:169` | Update the same window before its old-ref comparison and redraw its title and tooltip. |
| `crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts:22` | Follow identified peer sessions while preserving their daemon prefix, and share the live-dot projection. |
| `crates/ralphy-daemon/assets/ui/wb-projects-store.ts:62` | Apply the current sessions to final project rows in either read order; follow peer selection and share names after sessions. |
| `crates/ralphy-daemon/ui-tests/wb-console-feeds.test.mjs:105` | Check same-number sessions on two hosts, record controls, unknown/ambiguous hosts and retained window state. |
| `crates/ralphy-daemon/ui-tests/wb-projects-rekey.test.mjs:66` | Check peer selection and final live dots with fleet-first and sessions-first replies. |
| `tests/browser/console/wb_project_rekey.py:24` | Run visible and suspended-page scenarios against scratch daemons without publishing a remote. |

This report is committed with those files. The existing track fragment already says that consoles survive project renames, so its capability sentence needs no change. No new UI test file was added; both existing files are already imported by `ui-tests/index.mjs`.

## Gate results
| Check | Result and evidence |
| --- | --- |
| `cargo build --locked --workspace` | Pass, exit 0; `.ralphy/stage6-build-final.log`. |
| New UI test files alone | Pass: feeds 6, rekey 7; existing store 25 also passes. Final feeds check: `.ralphy/stage6-feed-final-green.log`. |
| Stage verification script | Ran before commit. Focused UI and daemon checks passed. The wrapper exits 1 because its fast-gate snapshot contains three failed rows; all three were corrected and rerun below. Full logs: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-6-*-20261203-*.log`; wrapper: `.ralphy/stage6-verifier.log`. |
| Focused daemon suite | 1,445 passed, 2 skipped, 5 leaky annotations; captured command exited 0. |
| Fast gate | Every other executed row passed, including full UI (1,738 tests; 91.3 s), source pins (220), ratchets (297), Clippy, types, format, duplication and security checks. Only its declared workspace/doctest skips occurred. |
| `oversized` recovery | Exact command passed, exit 0, after wrapping a 107-character watcher comment; `.ralphy/stage6-oversized-retry.log`. |
| `oxlint` recovery | Exact command passed, exit 0, after replacing an added `Array(5)` assertion with direct per-window assertions; `.ralphy/stage6-oxlint-final-retry.log`. |
| `lint-added` recovery | Exact command passed, exit 0, with zero new sites in every lane; `.ralphy/stage6-lint-added-final-retry.log`. |
| Windows workspace suite | `cargo nextest run --workspace --locked`: 3,954 passed, 14 skipped, 5 leaky annotations; exit 0. `.ralphy/stage6-windows-suite.log` and `-exit.txt`. |
| Workspace doctests | `cargo test --doc --workspace --locked`: exit 0; `.ralphy/stage6-doctests.log` and `-exit.txt`. |
| Restored browser regression | Both scenarios pass, exit 0; `.ralphy/stage6-browser-restored.log`. |

The initial fast-gate development failures (format-push Clippy, types, formatting and test-helper lint) were fixed and their exact commands passed. Initial logs remain in `.ralphy/stage6-gate-initial/`. The final failed-row snapshots remain in `.ralphy/stage6-oversized-failed.log`, `.ralphy/stage6-oxlint-failed-final.log` and `.ralphy/stage6-lint-added-failed-final.log`.

### Mutation evidence

- Replace `repo_stamps::stamp(&r)` with `store_stamp(&r)` in `presence.rs`: the new config test fails alone at the missing `Repos` event. The complete daemon suite with `--no-fail-fast` has exactly that one failure: 1,444 pass, 1 fail, 2 skip. Logs: `.ralphy/stage6-stamp-red-alone.log` and `.ralphy/stage6-stamp-red-full-suite.log`. An earlier fail-fast run is retained but is not the uniqueness evidence.
- Remove the window repo assignment in `wb-console-feeds.ts`: the new feed test fails alone; the full UI suite has exactly that failure (1,737 pass, 1 fail). Logs: `.ralphy/stage6-feed-red-alone.log` and `.ralphy/stage6-feed-red-suite.log`.
- Remove `followOpen(openAfterSessions(...))` in `wb-projects-store.ts`: the new peer/read-order test fails alone; the full UI suite has exactly that failure (1,737 pass, 1 fail). Logs: `.ralphy/stage6-peer-red-alone.log` and `.ralphy/stage6-peer-red-suite.log`.
- With the config observation wiring removed, rebuild the workspace and run the browser script: its visible case fails the canonical-project wait after 20 s, showing the old hash key. Log: `.ralphy/stage6-browser-red-trigger.log`. Restore the wiring, rebuild and rerun: both scenarios pass.

All mutations were reverted. No force-exit flag was used for these suites. The final full gate belongs to Stage 7 and the end-to-end check.

## Acceptance criteria audit
- [x] A gained origin changes a config stamp on the existing two-second blocking observation. The exact event path is config metadata -> `Push::Repos` -> page socket `repos.dirty` -> existing project reread -> `/api/repos` -> memoized registrar/self-heal -> canonical registry/session replies -> store and feed update. The observer never spawns git or heals, and adds no timer.
- [x] Hash roots include normal `.git` directories, pointer files and linked-worktree shared config. The production decision test covers failed/missing first observations, config creation, replacement, disappearance/restoration, registry rekeys and a real non-hash config control. Unchanged stamps stay quiet; rekeyed roots leave the stamp set.
- [x] One canonical session row updates the existing window using host daemon plus session id and a record control. Unknown or ambiguous hosts are not guessed. The browser retains the exact window, terminal and xterm objects, server session/daemon identity, desk record id, console name and helper-child output text.
- [x] Local selection continues through `openAfterRead`; peer selection uses identified canonical sessions and preserves its daemon prefix. No browser alias registry or protocol shape was added.
- [x] Both asynchronous fleet/session orders produce one canonical live row. The browser asserts the canonical console menu header, console list, one live session and one desk record with its original id.
- [x] A suspended page follows on its existing read triggers without reload. The fixture sets hidden visibility, freezes Chromium for 3 s, resumes it and dispatches the existing visibility/online events. It does not call a project/session refresh method.

Reproduce with `python tests/browser/console/wb_project_rekey.py`; it builds by default. After a current build, use `RALPHY_TEST_SKIP_BUILD=1`. The restored visible run took 2.22 s and one automatic repos read; the frozen/resumed run took 3.50 s and two reads. Both use fresh temporary registries, distinct ports and a local origin URL; no remote is created or pushed.

## Deviations from plan
- At the parent's direction, passing verifier/gate work was retained after the final comment-width and assertion-style failures. Only the three failed step commands were rerun; the remaining Windows suite and doctest commands ran directly because the wrapper stops after a failed fast gate. The wrapper's original nonzero result is preserved rather than described as a green rerun.
- The executor supplied no co-author identity. The parent instructed this stage to omit the trailer rather than invent a person or address.
- No file outside the stage allowlist was changed. Optional allowlisted files were not changed when their existing behavior already served the stage.

## Surprises / notes
- The browser fixture must seed a daemon identity. An unconfigured scratch daemon has no host id, and the new guard correctly refuses to guess. The fixture uses the existing deterministic Rust helper child and closes its sessions before stopping its own daemon handle. A one-second cleanup allowance lets Windows release the helper's working-directory handle.
- Five existing leaky test annotations appear in the daemon/workspace results. Four temporary SSH helper processes briefly retained captured output pipes after the focused runner exited. They all exited naturally; no helper or user daemon was killed. The observed process metadata is in `.ralphy/stage6-owned-helper-pipes.json`.
- The suspended browser scenario is a controlled Chromium freeze/resume, not a measurement of an operating system suspending a physical device. Its existing resume read path is exercised, and its identities and text remain unchanged.
- Native Linux/macOS release tests have not run in this Windows stage. The release workflow must check those platforms before the tag, as required by the repository rules. The installed local daemon was not updated or restarted.
