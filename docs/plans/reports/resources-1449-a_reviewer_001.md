pass-with-notes

# Reviewer gate: resources-1449-a (deep)

Diff range `0088e1609..6b1f976ac`. Reviewer: fresh subagent, Opus, deep (fault injection in a scratch worktree,
removed after). The arbiter classification below was done by the parent.

## Reviewer verdict

**Verdict: pass-with-notes**

Every check has a green proof and a located assertion. All 5 injected faults were killed. Nothing blocks the merge.

### Check table

| Check | Proof | Evidence (`file:line`, assertion) | Result |
|---|---|---|---|
| C1.1 | `no_hold_reads_nothing` | `crates/ralphy-daemon/src/sampler/tests.rs:48` `assert!(calls…is_empty())` after 60 s | proven (weak, see F4) |
| C1.2 | `each_metric_runs_at_its_own_interval` | `sampler/tests.rs:57` A `== [2,4,…,20]`; `:61` B `== [10, 20]`; `:69` {A,B} calls `== [10, 20]`; `:74` `calls.len() == 10` | proven |
| C1.3 | `a_metric_runs_at_its_smallest_held_interval` | `sampler/tests.rs:83` `== [2,4,6,8,10]`; `:86` after the drop `== [2,4,6,8,10,20,30]` | proven |
| C1.4 | `a_permanent_hold_runs_with_no_reader` | `sampler/tests.rs:94` `reads_of(A).len() == 12` over 60.5 s | proven |
| C1.5 | `the_last_dropped_hold_stops_the_reads` | `sampler/tests.rs:106` B `== [3, 6]` while held; `:114` `calls.len() == before` after 60 s | proven |
| C1.6 | `each_registry_metric_runs_at_its_own_interval` | `process_registry/tests.rs:217` `totals_read == 2` over 120.5 s; `:222` `facts_read - facts_before == 60` | proven |
| C1.7 | `the_survey_holds_an_observer_while_on` (unchanged) | `process_registry/observers/survey.rs:263` `Some(true)`; `:266` `None` | proven |
| C1.8 | `the_first_observer_starts_sampling_and_the_last_stops_it` (unchanged) | `process_registry/tests.rs:180` `reads()==0`; `:184` `>=2`; `:189` `>=4`; `:194` `== before_last` | proven (see F5) |
| C2.1 | `windows_sys_comes_from_the_workspace` | `crates/xtask/tests/crate_dependencies.rs:235` `pins.is_empty()`, rule at `:224`; red on the 7 original pins | proven (see F3) |
| C2.2 | `assert_grep_nonzero` | `Cargo.toml:91` `windows-sys = "0.101"` under `[workspace.dependencies]` (`:85`) | proven |
| C2.3 | `git diff --exit-code 0088e1609 HEAD -- Cargo.lock` | re-run: exit 0 | proven |

### Fault injection

| `file:line` | Mutation | Proof | Result |
|---|---|---|---|
| `sampler.rs` `take_due` | `break` after the first due metric | C1.2 | killed |
| `sampler.rs` `smallest_intervals` | `.min(every)` → `.max(every)` | C1.3 | killed |
| `sampler.rs` `hold_forever` | `self.add(..)` → `drop(self.hold(..))` | C1.4 | killed |
| `sampler.rs` `release` | `holds.remove` → `holds.get(..).copied()` | C1.5 | killed |
| `process_registry/observers.rs` `Metrics::of` | `totals` from `contains(&PerProcess)` | C1.6 | killed |

### Stage-1 decision: the first read now comes one interval after the hold

It is a real behaviour change, small, one minute long, and on no default path. The old code used
`tokio::time::interval` (first tick at once); now the first totals sample comes at t=60 s. The survey writer's
lines at t=0 (and possibly t=60, a race) carry `memory`, `commit`, `cpu_ms`, `io_bytes`, `work` as `null` after
every `survey on` and every daemon restart (`routes.rs:345` `survey::resume`). The one reader,
`ralphy console survey summary` (`crates/ralphy-cli/src/console/survey.rs`), skips null fields: about 1–2 fewer
known console-minutes per start out of 30 days. A second reader: `session/manager/deactivate.rs:80-86`
`ask_first` adds `AskFirst::WorkProcesses` from `processes.work`, which exists only after a sample; with the survey
on, for the first 60 s after `survey on` or a restart, Deactivate does not ask first about work processes. With the
survey off (the default) nothing changes. Simple fix if wanted: anchor a new metric at `now - every` (changes the
C1.2/C1.3 instants: a design choice).

### Findings

- **F1** `crates/ralphy-daemon/src/sampler.rs:86-88` (`add`, anchor `Instant::now`) — low — first read one
  interval after the hold; effects above; the plan's Context sentence "no change of behavior for the console
  survey" is inaccurate.
- **F2** `sampler.rs` `take_due` / `add` — low (design note) — per-metric anchors: two metrics held at different
  instants never line up, so they are read in separate walks even when intervals divide evenly. Phase C's two
  `hold_forever` calls happen at one instant, so they line up. Worth a doc sentence or grid alignment.
- **F3** `crates/xtask/tests/crate_dependencies.rs:224` — low — the line scan misses a
  `[target.'cfg(windows)'.dependencies.windows-sys]` table or a renamed dependency, and would wrongly flag an
  inline table with `workspace = true` on its own line. Fine for today's manifests.
- **F4** `sampler/tests.rs:44-49` (C1.1) — info — with no hold nothing starts a task, so no sampler mutation can
  fail it; it guards a future change only.
- **F5** `process_registry/tests.rs:184` (C1.8) — info — `reads() >= 2` after 5 s now passes at its bound.
- **F6** `sampler.rs:113-117` (`start`) — info — without a runtime each `add` logs again; matches today's code,
  not the plan's "logs once".
- Info — `Observers::running()` (test-only) reports the held plan even with no runtime; no effect.

Rust/tokio lens: no production `unwrap`, `JoinError` logged, complexity ≤ 9, files ≤ 335 lines; `Notify` keeps
its permit; last-hold removal and task-handle take happen under one lock; no `Arc` cycle. Scope matches both
stage blocks. Out of scope: the parent's shell had `CARGO_TARGET_DIR` set to the main checkout's target.

## Arbiter classification

| `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `sampler.rs:86-88` (F1) | low | open | yes | no | Changing it moves the C1.2/C1.3 instants the plan fixed: a design choice |
| `sampler.rs` `take_due` (F2) | low | nice-to-have | no | — | No current caller is affected |
| `crate_dependencies.rs:224` (F3) | low | nice-to-have | no | — | Today's manifests are covered |
| `sampler/tests.rs:44-49` (F4) | info | nice-to-have | no | — | Test strength only |
| `process_registry/tests.rs:184` (F5) | info | nice-to-have | no | — | Test margin only |
| `sampler.rs:113-117` (F6) | info | nice-to-have | no | — | Matches today's behaviour |

## Fixes applied

None (no `must-fix`).

## Resolved by the parent

- **F1 — is the delayed first read a human-stakes regression?** No. Evidence: the plan's approved checks C1.2
  ("B at 10 s: read 2 times in 20 s, at 10 s and 20 s") and C1.3 fix the first read at one interval; the stage
  report records the decision; the effect needs the survey, which is off by default and turned on by the operator
  (`ralphy console survey on`); no data is lost (null fields are skipped by the summary), and Deactivate's
  work-process warning was never shown with the survey off. Kept as built; reported to the operator with the
  one-line fix (anchor at `now - every`) as an option for a later phase. The program plan's Context sentence is
  corrected by this note, not edited (a closed phase's plan is not read again).

## Pending

None.
