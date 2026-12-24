# Stage 3 — The ports view of the machine channel — Post-stage report

**Backlog items:** #1457
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-h.md

## Files changed
- `crates/ralphy-daemon/src/machine/ports.rs` (new): `PortsFn`, `PortsRead {listeners, processes}`,
  `PortProcess {start, name, services, cgroup}`; `native()` reads `ralphy_machine::ports::read()`, then the
  process table and the services once, and keeps only the PIDs that hold a socket; `reads()` builds the rows,
  sorted by port and address; `belongs()` is the "Belongs to" rule for a socket; `Machine::read_ports_now()`
  runs the sampler's own read of `MachineMetric::Ports` once on a blocking thread; `section()` writes the frame.
- `crates/ralphy-daemon/src/machine/ports_tests.rs` (new): C3.1–C3.4 with a fake source and paused time, and
  `the_ports_frame_keeps_its_shape` (golden `machine-detail--ports`).
- `crates/ralphy-daemon/src/machine.rs`: `mod ports;`, `Devices.ports`, `MachineMetric::Ports`, the Ports arm
  of `Sources::sample`, `Machine.sample` (the sampler's read, kept for the read at the open). `Kept.top_changes`
  became `Kept.changes: BTreeMap<View, u64>` with `changes`/`count_change`/`end_read`/`forget(view)`;
  `start_top_read`/`end_top_read` stay; `forget_top` became `forget(View::Top)`.
- `crates/ralphy-daemon/tests/mux/machine_ports.rs` (new): C3.5 through `/ws`; the test binds its own port on
  `127.0.0.1:0` and finds that row.
- `crates/ralphy-daemon/tests/mux/main.rs`: `mod machine_ports;`.

Frame (`machine.detail`, view `ports`): `daemon, state, view, at, rows, cut, unknown`. Each row:
`port, address, reach ("this_machine" | "network"), pid, process, belongs_to {kind, label, console?}, unknown`.
`cut` is the reason text when the read stopped early, else `null`. Before the first read, `rows` is `null` and
`unknown.rows` is `"first_reading"`.

## Gate results
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: clean.
- `cargo fmt`, `xtask oversized --check` (exit 0), `xtask complexity --check --base main`: pass; no new function
  at 7 or more in the files of this stage.
- Suite `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2209 passed, 2 skipped, no retry.
- `node --test` of `shared-replies.test.mjs` (`machine-detail--ports`): pass.
- Verify script (full `gate --fast` + proofs): run after the commit; its stamp is the parent's to read.

## Acceptance criteria audit
- [x] C3.1 `the_ports_view_sends_on_open`: a frame with the rows comes before 9 s of paused time, after one read.
- [x] C3.2 `ports_are_read_every_10_s_only_while_shown`: 3 reads in 25 s; 0 more in 30 s after `performance`.
- [x] C3.3 `a_console_port_belongs_to_its_console`: a console beats the service; a different `StartTime` does not.
- [x] C3.4 `a_port_with_an_owner_module_belongs_to_its_service`: owner module `RpcSs` on a PID that hosts
  `RpcEptMapper` and `RpcSs` gives the service `RpcSs` only.
- [x] C3.5 `machine_ports_reach_the_page`: the row of the test's own port has `port`, `reach` and `belongs_to`.

Red, one production mutation each, only that test failed among the stage's tests:
- red: crates/ralphy-daemon/src/machine/views.rs `sections` always sends Ports fails the_ports_view_sends_on_open
- red: crates/ralphy-daemon/src/machine/views.rs Ports hold 10 s -> 5 s fails ports_are_read_every_10_s_only_while_shown
- red: crates/ralphy-daemon/src/machine/ports.rs console dropped when services exist fails a_console_port_belongs_to_its_console
- red: crates/ralphy-daemon/src/machine/ports.rs `own_service` always None fails a_port_with_an_owner_module_belongs_to_its_service
- red: crates/ralphy-daemon/src/machine/ports.rs `cut` always null fails the_ports_frame_keeps_its_shape
- red: crates/ralphy-daemon/src/machine.rs native source with no rows fails machine_ports_reach_the_page
- red: crates/ralphy-daemon/src/peer/subscription.rs Ports out of `carry_parts` fails
  a_machine_frame_keeps_the_history_and_the_counted_views_sent_before

## Decisions
- **The reason of an unknown fact of a row is `Why::text()`**, not a reason word. Shape: `"unknown": {"pid":
  "it belongs to another user"}`. Rejected: reason words such as `other_user` mapped in the page. Ten new
  words would each need a new arm in `wb-machine-store.ts` `UnknownReason`, while Stage 1 gave `Why` a
  `text()` for this. C4.5 shows "the frame's reason" as the tooltip. `unknown.rows` before the first read
  keeps the shared word `first_reading`.
- **The owner module names a service only when it is one of the services of its PID.** Measured on this
  machine (probe): a program's socket names its file (`ralphy.exe`, `codex.exe`, `System` for PID 4), and a
  service's socket names the service (`RpcSs`, `Schedule`). Rejected: every owner module is a service. That
  would show `ralphy.exe` as a service.
- **The read at the open runs the sampler's own read** (`Machine.sample`, the same closure as `Sampler::new`)
  on a blocking thread, only when the first Ports view is held. Rejected: a change in `Sampler` to read at
  once. `sampler.rs` is not in this stage, and the other views read one interval after the open.

## Deviations from plan
- `crates/ralphy-daemon/src/machine/views.rs`: this is the file the plan calls `machine/detail.rs` (phase F's
  view enum). It gains `View::Ports`, `View::COUNTED`, `ViewsHeld.ports` with `ViewsHeld::of`,
  `DetailReads.ports`, `DetailFeed.shown` per counted view instead of `top_shown`, and the read at the open.
- `crates/ralphy-daemon/src/machine/top.rs`: `belongs_value` takes `(&BelongsTo, Option<&ConsoleRef>)` and is
  `pub(super)`, so the ports rows reuse the one wire shape of "Belongs to".
- `crates/ralphy-daemon/src/peer/subscription.rs`: `carry_parts` keeps the last `ports` view of an open, as
  for `top` (parent's note).
- `crates/ralphy-daemon/src/peer/subscription/tests.rs`: the carry test also carries `ports`, and its name
  changes to `a_machine_frame_keeps_the_history_and_the_counted_views_sent_before`.
- `crates/ralphy-daemon/src/machine/detail_tests.rs`: a call site. `DetailReads` has `ports: None`, the fake
  `Devices` has `ports`, and `forget_top()` is now `forget(View::Top)`.
- `crates/ralphy-daemon/src/mux/kinds/machine/detail/tests.rs`: a call site. The fake `Devices` has `ports`.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail--ports.json`: the new golden frame.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs`: one reader of `fixture("machine-detail--ports")`,
  for the shared-replies ratchet, until Stage 4 has its own reader.
- No `changelog.d/1457.md` here: Stage 4 writes it, as the plan says.

## Surprises / notes
- For Stage 4: `reach` is `"this_machine"` or `"network"`; Belongs to is under `belongs_to`, while the top
  rows use `belongs`; same shape. `process` is the process name; there is no path and no owner.
- The rows of a peer pass through `Relay::live` unchanged. A peer that does not know `ports` sends no
  `views.ports`, so the page waits and does not say "unsupported".

## Noticed, not touched
- None.
