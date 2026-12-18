# Stage 6 — Sampling observers and the work-process kind — Post-stage report

**Backlog items:** ADR-0088 D6, D7
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-daemon/src/process_registry.rs` — `mod kind; mod observers;`. `Members` gains two default
  methods, `totals()` (unknown) and `activity()` (no turns, no input). `Console` keeps `root` (the first process
  that entered, as pid and creation time), the last `Sample` (totals and work count) and the last input.
  `Registry::observe(self: &Arc<Self>, Observer) -> ObserverGuard` (one `Observers` per registry, made on first
  use, sampling through a `Weak<Registry>`), `sample_once(id)`, and the private `sample_all` / `sample`. `summary`
  now fills `memory`, `commit`, `cpu_ms`, `work` from the last sample, and `last_activity` always: the later of
  the last input (as of the last sample) and the last row that entered or left. `Console::work_count`,
  `is_agent_process`, `last_activity`.
- `crates/ralphy-daemon/src/process_registry/observers.rs` (new) — `Metrics { totals, per_process }`,
  `Observer { every, metrics }`, `Observers::new(SampleFn)`, `acquire -> ObserverGuard`. One tokio task runs
  while at least one guard lives, at the smallest `every`, with the union of the metrics; each tick runs the
  sample in `spawn_blocking`. A change of plan aborts the task and starts a new one; the last guard aborts it.
- `crates/ralphy-daemon/src/process_registry/kind.rs` (new) — `Turn`, `Turns { list, dropped }`, `Activity`,
  `Kind { Agent, Work }`, `kind(row, agent_process, turns)`.
- `crates/ralphy-daemon/src/process_registry/tests.rs` — the fake `Members` gains parents, totals, activity and a
  count of totals reads; `registry_in(mode, alive, parents)`; the six proofs.
- `crates/ralphy-daemon/src/session/manager/agent_status.rs` — `TurnLog` keeps the last 32 turns as
  `(start, Option<end>)` in Unix ms from the `working` transitions (the hook's `ts`, else the time the daemon read
  the line), with `dropped` and a `moved` flag; `last_input`; `AgentStatus::activity()` (no turn source for a
  console without hooks) and `take_turn_moved()`.
- `crates/ralphy-daemon/src/session/manager/pump.rs` — `resync_on_turn`: on each tick, when a turn started or
  ended, `registry.resync(id)` in `spawn_blocking`.

Outside the declared list (mechanical, see Deviations):

- `crates/ralphy-daemon/src/process_registry/rows.rs` — `ProcessRow` gains `memory`, `commit`, `cpu_ms` and
  `sampled(&facts)`.
- `crates/ralphy-daemon/src/session/manager.rs` — `ConsoleMembers` implements `totals()` (through the session's
  container) and `activity()` (through its agent status).

## Gate results

- `cargo fmt --all --check`: pass (after one `cargo fmt` of `kind.rs`).
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass.
- `oversized --check`: pass. `complexity --check --base main`: pass (`sample` 8).
- nextest, `process_registry::` + `agent_state` + `session::manager`: 93 run, 93 pass. The six proofs pass; each
  was seen red alone under its mutation below (the other five passed under it).

## Acceptance criteria audit

- C6.1 `the_first_observer_starts_sampling_and_the_last_stops_it` — red: `replan` returns before the abort when
  no observer is left.
- C6.2 `a_process_left_running_after_its_turn_is_work` — red: `alive_after` always `false`.
- C6.3 `a_process_born_outside_a_turn_is_agent` — red: `born_outside` always `Work`.
- C6.4 `without_a_turn_source_a_child_is_work` — red: no turn source gives `Agent`.
- C6.5 `the_sampler_runs_at_the_smallest_interval` — red: the plan takes the largest interval.
- C6.6 `a_sample_fills_the_summary` — red: the summary does not read the sampled memory.

## Deviations from plan

- `rows.rs` (not listed): the per-process sample is kept on the row, so the process view of Stage 7 reads
  `memory`, `commit`, `cpu_ms` in the row shape of the one-way door.
- `session/manager.rs` (not listed): `ConsoleMembers` is the one `Members` of a live console; the registry reads
  the container totals and the agent's turns through it. `Session.contained` is visible there (child module).
- `work` is filled only by a sample, not live: C5.4 (`a_fact_not_read_is_null_in_the_summary`) keeps `work`
  `null` before any sample. `last_activity` is filled always, but its input part is the one read at the last
  sample.
- `observe` and `sample_once` carry `cfg_attr(not(test), expect(dead_code))`: their callers come in Stages 7
  and 8.

## Decisions

- The root is the first process that entered the console; in `job` mode the launcher stays as the root, so its
  direct child (the agent) is also `Agent`. Rejected: "a row whose parent is not a member" — an orphan whose
  parent ended would read as a root.
- A process born before the first kept turn, after older turns were dropped, is `Work` (its turn cannot be
  told). A process born in a turn that still runs is `Agent` until that turn ends.
- A turn's times come from the hook line's `ts`; the daemon's read time is the fallback when it does not parse.

## Surprises / notes

- Under `tokio::test(start_paused = true)` the sampler's `spawn_blocking` works with auto-advance.
- Linux and macOS still get the member list only from the resync; the resync at each turn start and end now adds
  to the 60 s one.
