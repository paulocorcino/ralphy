# Stage 2 — The daemon follows console trees, runs the collector and lists the findings — Post-stage report

**Backlog items:** #1187
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w3.md

## Files changed
- `crates/ralphy-daemon/src/dispatch/verb.rs` — `Verb::WorktreeGc` (`worktree.gc`), effect class Spawn, in `ALL`.
- `crates/ralphy-daemon/src/dispatch/argv.rs` — `spawn_argv` arm and `worktree_gc_argv`: `worktree gc --format json
  [--path <p>] [--discard] [--dry-run]`; params outside `repo`, `path`, `discard`, `dryRun` are refused; `discard`
  needs `path`.
- `crates/ralphy-daemon/src/dispatch/tests.rs` — `the_worktree_gc_verb_spawns_gc_with_closed_params`; the registry
  counts 56 → 57 and the `worktree.gc` row.
- `crates/ralphy-daemon/src/session/manager.rs` — `mod worktree_origin;`, the console's `cwd` lifted with its name,
  and one call `worktree_origin::console_started` after the session is listed (492 → 494 lines).
- `crates/ralphy-daemon/src/session/manager/worktree_origin.rs` — new: `console_started` spawns `worktree origin
  start --repo <cwd> --id console:<id> --vendor <agent> --owner-pid <daemon pid>` on a task; `console_ended` waits
  for that task, spawns `origin end ... --format json`, notes the outside trees, then runs `worktree gc --format
  json` in the console's folder. A console with repo `~` or on a peer records nothing (D13). Tests C2.2, C2.3.
- `crates/ralphy-daemon/src/session/manager/pump.rs` — `retire` calls `worktree_origin::console_ended` (it runs for
  a closed console and for a child that exited).
- `crates/ralphy-daemon/src/worktree_notices.rs` — new: the in-memory notices per repo, filled from the JSON of
  `origin end` (`origin_ended`) and `gc` (`collected`), listed as attention requests. Test C2.6.
- `crates/ralphy-daemon/src/worktree_gc.rs` — new: `Runner` (spawner, `ralphy` exe, owner pid) runs one worktree
  child through `dispatch::collect_within` on two slots of its own; `start` sets the runner and collects each
  reachable registered repo once on a task; `collect_registered`; the test `FakeSpawner`. Test C2.4.
- `crates/ralphy-daemon/src/lib.rs` — `pub mod worktree_gc;` and `mod worktree_notices;`.
- `crates/ralphy-daemon/src/serve.rs` — `crate::worktree_gc::start(registry_path.clone())` after the registry path
  is resolved.
- `crates/ralphy-daemon/src/attention.rs` — `Kind::WorktreeOutside`, `Kind::WorktreeKept` (dismissable), and `list`
  chains `worktree_notices::NOTICES.requests()` before the dismissal filter.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` — the two kinds: text "Agent worktree outside the
  project" / "Agent worktree kept", action `none`, dot `""`.
- `crates/ralphy-daemon/ui-tests/wb-attention.test.mjs` — "a worktree notice names its path and opens nothing"
  (C2.7), on the shared replies `api-attention--worktree` and `worktree.gc`.
- `crates/ralphy-daemon/tests/worktree_console_origin.rs` — new: the loopback daemon test C2.5; it writes the
  shared reply `api-attention--worktree`.

## Gate results
- Proofs while working: C2.1–C2.6 pass (`cargo nextest run -p ralphy-daemon --locked -E 'test(...)'`); C2.7 passes
  (`node --test crates/ralphy-daemon/ui-tests`).
- `cargo clippy -p ralphy-daemon --all-targets --locked`: clean. `cargo fmt -p ralphy-daemon`: applied.
- `xtask oversized --check`: pass. `xtask complexity --check --base main`: pass, no new function at 7 or more.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed (the shared-reply baseline holds at 78: the new
  verb comes with its reply file).
- `gate --fast` and the crate suites: in the verify script's stamp.

## Acceptance criteria audit
- [x] C2.1 `the_worktree_gc_verb_spawns_gc_with_closed_params` — red: the unknown-param refusal turned off.
- [x] C2.2 `a_console_records_its_origin_at_start_and_end` — red: `--format json` cut from `origin end`.
- [x] C2.3 `a_console_in_the_home_folder_records_nothing` — red: the `~` check removed from `records`.
- [x] C2.4 `daemon_start_collects_each_reachable_registered_repo` — red: the reachable filter removed.
- [x] C2.5 `a_tree_left_outside_by_a_console_is_an_attention_notice` — red: `outside_root` filter inverted.
- [x] C2.6 `a_kept_tree_is_an_attention_notice_with_its_reason` — red: `pending-changes` left out of the reasons
  shown.
- [x] C2.7 "a worktree notice names its path and opens nothing" — red: `actionOf("worktree-outside")` is `console`.

## Decisions
- The console hook is switched on by a process-wide runner (`worktree_gc::start`, a `OnceLock`), set by `serve` and
  by the loopback test; a `SessionManager` built by any other test spawns no worktree command. Rejected: a field on
  `SessionManager` set where the router builds it — `routes.rs` is outside the stage and the field would make every
  existing console test spawn `ralphy` children (and break the tests that count the children's argv lines).
- `origin end` waits for the task of `origin start` of the same console, so a console that closes at once never
  ends an origin that has not started. The worktree children run on two slots of their own
  (`UPKEEP_CHILDREN`), with a 5-minute deadline, so the collector at daemon start never takes the slots of the
  browser's reads.
- A console on a peer (`environment` set) records nothing, like the `~` console (D13: no project root here).
- Notice ids are `worktree:<ms>.<n>`: no `/` (that reads as a peer's id) and unique across restarts, since
  dismissals are stored. A `gc` reply replaces the kept notices of its repo; a notice that stays keeps its id, so a
  dismissal holds. A notice for an outside tree stays until dismissed or the daemon ends.
- Only the keep reasons `pending-changes` and `unique-commits` are notices: `origin-live` and `locked-live` are trees
  still in use, and `checkout` and `operator` are not Agent worktrees.
- The outside notice's `detail` is the path; the kept notice's `detail` is its reason word (C2.6). Telegram sends
  neither: they wait for no answer.
- `path` of `worktree.gc` is checked by the rule `project.add` uses; that rule moved into
  `dispatch::registry::absolute_path`, with `flag_param`, so both verbs call one function.

## Deviations from plan
Consequences:
- `crates/ralphy-daemon/src/attention/telegram.rs` — the exhaustive matches on `Kind` take the two new kinds.
- `crates/ralphy-daemon/src/dispatch/registry.rs` — `absolute_path` and `flag_param` are shared with
  `worktree_gc_argv` (one rule, one function).
- `crates/ralphy-daemon/src/bin/command_test_child.rs` — `RALPHY_TEST_STDOUT_LINE` prints the JSON reply a `ralphy`
  command would print; the loopback test needs it.
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--worktree.json` — the shared reply C2.5 writes and C2.7
  reads.
- `crates/ralphy-daemon/ui-tests/fixtures/worktree.gc.json` — the shared reply of the new verb (parent ruling: a new
  verb comes with its fixture and a UI test that reads it); C2.7 reads it.
- The loopback test runs no `git worktree add`: the daemon tests cannot run the real `ralphy`, so the stand-in child
  prints the `origin end` reply that names the sibling tree.

## Surprises / notes
- Stage 3: `worktree.gc` answers as a stream (`spawned`, `output` chunks, `exited`); the report is the JSON line of
  the output. Without `path` it runs the whole collector ("Clean finished").
- The kept notice shows the reason but not the path on the attention row (the row has one detail); the Worktrees
  modal of Stage 3 lists the paths.

## Noticed, not touched
- none
