# Stage 2 — The process table on the detail level — Post-stage report

**Backlog items:** #1456
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-g.md

## Files changed
- `crates/ralphy-machine/src/top.rs` (new) — `Sort { Cpu, Memory, Io }` (`named`, `word`, `ALL`),
  `Process` (the input row: pid, start as the stored `u64`, name, `cpu_ms`, memory, `io_bytes`),
  `Ranked`, and `rank(previous, now, elapsed, cpus, sort)`. Rates are keyed by `(pid, start)`. The CPU
  share is of the whole machine, in hundredths, at most 100. The heaviest come first and an unknown
  value sorts last (ties: memory, then pid). `Ok(None)` means the earlier table did not have the
  process; `Err(NotAllowed)` means the table did not give the counter.
- `crates/ralphy-machine/src/top_tests.rs` (new) — C2.1, C2.5.
- `crates/ralphy-machine/src/lib.rs` — `pub mod top;`, `mod top_tests;`.
- `crates/ralphy-daemon/src/machine/top.rs` (new) — `top::read`: one `process::table()`, ranked by
  each sort against the table kept in `DetailReads.top`. Path (`pid::exe_of_pid`), owner
  (`owner::of`) and `BelongsTo` (registry `console_of`, then `cgroup::read`, then
  `services::read(pairs)` once per read) are read only for the up to 10 rows of each sort, and once
  for a process that two sorts show. `consoles_of(Weak<SessionManager>)` answers through the
  registry; `top::section(reads, Sorted)` builds the frame; `row_value` and `belongs_value` build the
  wire form. It logs `machine: the process table is read` at debug on each read.
- `crates/ralphy-daemon/src/machine/top/tests.rs` (new) — `the_top_frame_keeps_its_shape`, which
  writes the golden fixture.
- `crates/ralphy-daemon/src/machine.rs` — `MachineMetric::Processes` (a detail metric),
  `Devices.consoles: ConsoleOf`, `Devices::native(consoles)`, the `Processes` arm of
  `Sources::sample`, and `start_native(peers_dir, me, Weak<SessionManager>)`.
- `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs` (the plan's `mux/kinds/machine.rs`; the
  detail level moved here in phase F) — the open takes an optional `sort` (default `cpu`; an unknown
  one refuses the open). `Ask::Local(View, Sort)`, `Ask::Peer(String, View, Sort)`. The page frame
  `{verb: "sort", payload: {sort}}` is a `PageFrame::Sort`; an unknown sort is dropped and the sort
  stays. In the peer path, `Relay.sort` and `pick_sort` turn a peer's `sorts` into the page's `rows`.
- `crates/ralphy-daemon/tests/mux/machine_top.rs` (new) — C2.2, C2.3, C2.4. `tests/mux/main.rs` —
  `mod machine_top;`.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail--top.json` (new; the plan named it
  `machine-top.json`) — the golden `top` frame.

## Wire (what Stage 3 reads)
A page's `machine.detail` frame for `view: "top"`: `{daemon, state, view, at, sort, rows, unknown}`.
`rows` is `null` with `unknown.rows` (`first_reading` before the first read, or the reason the table
was not read). Otherwise it holds at most 10 rows:
`{pid, name, path, owner, cpu, memory, io, belongs, unknown}`. `cpu` is the percent of the whole
machine. `memory` is resident bytes. `io` is bytes read and written per second. Each `null` has its
reason word in the row's `unknown` (`cpu`/`io` are `first_reading` on the first read, and for a
process new since the last read). `belongs` is `{kind: "console", label, console: <session id>}`,
`{kind: "container", label: "docker 3f8a1c0b9e2d"}`, `{kind: "service", label: "A, B"}` or
`{kind: "unknown"}`. The open is `{level: "detail", view: "top", sort?}`. The sort frame is
`{verb: "sort", payload: {sort: "cpu" | "memory" | "io"}}`, and the reply to it comes at once with the
new order. A main daemon's upstream (`own: true`) gets `sorts: {cpu, memory, io}` in place of
`sort` + `rows`.

## Gate results
- C2.1, C2.5 (`ralphy-machine`), C2.2, C2.3, C2.4 (`ralphy-daemon`): pass, each seen red alone:
  - red: crates/ralphy-machine/src/top.rs the share without `.min(10_000)` fails two_tables_give_the_cpu_share_of_the_whole_machine
  - red: crates/ralphy-machine/src/top.rs the earlier row found by pid only fails a_new_process_has_unknown_rates
  - red: crates/ralphy-daemon/src/machine/views.rs `hold_view` also holds `Processes` forever for `Top` fails the_top_view_reads_the_table_only_while_held
  - red: crates/ralphy-daemon/src/machine/top.rs the path mapped to an empty string fails a_top_row_names_its_process
  - red: crates/ralphy-daemon/src/mux/kinds/machine/detail.rs the `sort` frame read as `None` fails a_sort_frame_changes_the_order
  - red: crates/ralphy-daemon/src/machine/top.rs the service `label` key renamed fails the_top_frame_keeps_its_shape
  (each run over every daemon test whose name holds `machine`: only the named test failed)
- `cargo clippy -p ralphy-machine -p ralphy-daemon --all-targets -D warnings` (Windows): pass.
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 31 passed, 1 skipped.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2197 passed, 2 skipped; no retry.
- `cargo nextest run -p xtask --locked --retries 2`: 305 passed.
- `oversized --check`, `complexity --check --base main`: pass. `node --test` shared replies
  (`machine-detail*`): pass.
- `gate --fast`, mac clippy and the proofs: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C2.1 two tables 5 s apart on 4 CPUs give 12.5 %, 50 % and 100 % (capped), sorted by CPU.
- [x] C2.2 a `top` view gets a frame with at most 10 rows within 6 s, and no table is read in the
  6 s after the close (the debug log line is counted through a global subscriber).
- [x] C2.3 the row of this test process (busy threads, one per CPU) has its pid, a name, and a path
  or `null` with its reason. No value is an empty string.
- [x] C2.4 a `memory` sort frame gives the next frame by memory. An unknown sort keeps `memory` in
  the next read's frame, and an open with an unknown sort is refused.
- [x] C2.5 a process in one table only has `Ok(None)` CPU and I/O, not 0.

## Deviations from plan
- `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs` — a drifted name: phase F put the detail
  level of `mux/kinds/machine.rs` here. `mux/kinds/machine.rs` itself did not change.
- `crates/ralphy-daemon/src/machine/views.rs` — a drifted name: `View` and its holds are here
  (phase F). Its changes: `View::Top` holds `Processes` at 5 s, `DetailReads.top`,
  `DetailFeed::set_sorted`, `head()`, and `insert_known`/`object`/`FIRST_READING` made `pub(super)`
  so that `top.rs` uses them.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail--top.json` instead of `machine-top.json`.
  The shared-replies ratchet allows only a type or a type + `--variant` name (parent note).
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` (consequence: the ratchet needs a reader
  of `fixture("machine-detail--top")` before Stage 3) — one small shape test.
- `crates/ralphy-daemon/src/machine/top/tests.rs` (consequence: the test module of a listed file).
- `crates/ralphy-daemon/src/machine/belongs.rs` (consequence: Stage 1's `expect(dead_code)`
  attributes are removed now that they have a caller).
- `crates/ralphy-daemon/src/routes.rs` (consequence: the call site of `start_native`). The
  `Arc<SessionManager>` is built before `RouterShared` so that the machine gets a `Weak` of it.
  `start_machine` takes `(port, identity)` as one tuple, and `cloud_claim` is read at the return.
  These keep the file at 500 lines and `build_router` within clippy's 100 lines. No behavior
  changes.
- `crates/ralphy-daemon/src/mux/socket/tests.rs` (consequence: a call site of `start_native`).
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs` (consequence: a call site of `start_native`).
- `crates/ralphy-daemon/src/machine/detail_tests.rs` (consequence: builds `Devices` and
  `DetailReads`, which gained a field each).
- `crates/ralphy-daemon/src/mux/kinds/machine/detail/tests.rs` (consequence: builds `Devices` and
  calls `serve_local` and `Relay::new`, which take the sort now).
- `crates/ralphy-daemon/src/process_registry.rs` (consequence: Stage 1's `expect(dead_code)` on
  `console_of` is removed now that it has a caller).

## Decisions
- **The console's label is `"<repo tail> (<agent>)"`** from `SessionManager::get`. The daemon does
  not know the console name (ADR-0066): it is on the desk record, keyed by the window. The page has
  the console names and can show one by the `console` id. Rejected: reading the desk from the
  sampler, because it is a second reader of the desk for a label.
- **The upstream carries every sort** (`sorts: {cpu, memory, io}`), and the main daemon gives each
  page its own sort. Rejected: the sort in the upstream's view names (`top.memory`). Pages with
  different sorts would change the union, and each change opens the upstream again.
- **`BelongsTo::Unknown` is `{kind: "unknown"}` with no label**: it is not a value the system
  refused, so it has no reason word.
- **The first rows come at the first read (5 s), with `cpu`/`io` `first_reading`;** the rates come
  at 10 s. Rejected: a read at the hold, because it needs a change to the sampler.

## Surprises / notes
- A `detail` read of `Processes` wakes every detail feed. While a top view is open, a performance
  page gets one more frame (the same frame) every 5 s.
- C2.3 makes this process the heaviest by CPU with one busy thread per CPU for about 10 s.
- The C2.2 proof sets a global `tracing` subscriber: the sampler reads on a blocking thread, and a
  thread-local subscriber does not see that thread. nextest runs each test in its own process.
- `services::read` failing gives no services. A process then belongs to its unit or to nothing.

## Noticed, not touched
- `crates/ralphy-daemon/src/routes.rs` is at 500 lines and `build_router` is at 100. The next change
  there needs a split first.
