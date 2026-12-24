# Stage 3 — The machine channel detail level — Post-stage report

**Backlog items:** #1455
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-f.md

## Files changed

- `crates/ralphy-daemon/src/mux/kinds/machine.rs`: `Level::Detail` ("detail"),
  `mod detail;`, `open` sends `Level::Detail` to `detail::open`.
- `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs` (new): `Ask { Own,
  Local, Peer }` parsed from the open (`view` must be `summary` or
  `performance`, else `CloseReason::Refused`; `daemon` null or `"local"` is
  this daemon; an `own: true` open reads `views` and skips names it does not
  know); `view_frame` (a command with verb `view` and payload `{ "view" }`);
  `serve_local` (sends `machine.detail` at once and after each read, moves the
  holds on a view frame), `serve_own` (a main daemon's upstream: `machine.meter`
  `{ daemons, views: { <view>: <frame> } }`), `serve_peer` + `PeerHold` +
  `Relay` (the peer's frame of the page's view, renamed to the peer's daemon
  id, the history passed once; `disconnected`/`unsupported` frames without
  numbers).
- `crates/ralphy-daemon/src/machine.rs`: `MachineMetric::{Totals, Disks,
  Network}` and `is_detail`; `Devices` (a second CPU/memory reader, up time,
  disks, network; `Devices::native`); `Kept.volumes` (the 60 s volumes read)
  and `Kept.detail`; `Machine::start_with` (production), `start` now
  test-only; the `detail_read` counter bumped after each sample that read a
  view's metric; `Machine::detail(views) -> DetailFeed`,
  `Machine::hold_peer(daemon, view)`.
- `crates/ralphy-daemon/src/machine/views.rs` (new, see Deviations): `View`
  (names, holds: summary disks+network 5 s; performance totals+disks+network
  1 s; `peer_payload`), `DetailReads`, `ViewsHeld`/`ViewHold` (the reads are
  forgotten when the last view drops), `DetailFeed` (`set_views`, `changed`,
  `sections`), `section` (the frame shape).
- `crates/ralphy-daemon/src/machine/detail_tests.rs` (new): C3.1–C3.4, C3.7 and
  the golden test `the_detail_frame_keeps_its_shape`.
- `crates/ralphy-daemon/tests/mux/machine_detail.rs` (new): C3.5 with a
  stand-in peer that records each `machine` open, C3.6.
- `crates/ralphy-daemon/tests/mux/main.rs`: `mod machine_detail;`.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail.json` (new): written
  with `UPDATE_GOLDEN=1`.

The frame Stage 4 reads (`machine.detail`, golden `machine-detail`):
`daemon`, `state` (`live`, or for a peer `disconnected`/`unsupported` with no
numbers), `view`, `at`; performance adds `cpu`, `memory {used,total}`,
`commit`, `swap`, `uptime {seconds, processes, threads, unknown}`; both views
have `disks [{name, model, busy, read, write, unknown}]`, `network [{name,
received, sent, unknown}]`, `volumes [{mount, total, free, unknown}]`, and
`unknown` (the reason word of each `null` in the same object: `first_reading`,
`timed_out`, `not_supported`, `not_allowed`, `failed`). The first performance
frame after performance opens has `history { hour {at, cpu, memory}, day {at,
cpu_mean, cpu_peak, memory_mean, memory_peak} }`, in columns, oldest first.
The page changes the view with the command `{ verb: "view", payload: { view } }`
on the channel.

## Gate results

- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: clean.
- `cargo run -q -p xtask -- complexity --check --base main`: no function over 10.
- `cargo run -q -p xtask -- oversized --check`: ok.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2186 passed, 2 skipped.
- `cargo nextest run -p xtask --locked --retries 2`: 301 passed (the
  shared-replies ratchet counts `machine-detail` as covered; the baseline is
  unchanged).
- `node --test --test-name-pattern="machine-detail" crates/ralphy-daemon/ui-tests`: 1 pass.
- `gate --fast` and the proofs: the verify script's stamp.

Red, one production mutation each, only the named test failed (run over every
test whose name holds `detail`):

- red: machine/views.rs a `Drop for DetailFeed` that forgets its holds fails detail_starts_reads_with_the_first_subscriber_and_stops_with_the_last
- red: machine/views.rs summary disks every `SECOND` instead of `FIVE` fails a_view_frame_changes_what_is_read
- red: machine.rs `due.iter().any(is_detail)` -> `all` fails performance_reads_the_totals_every_second
- red: machine/views.rs `std::mem::take(&mut self.history_due)` -> `self.history_due` fails the_history_is_sent_once_when_performance_opens
- red: peer/subscription.rs `MACHINE_LEVELS` back to `["meter"]` fails a_peer_detail_goes_through_the_shared_peer_subscription
- red: mux/kinds/machine/detail.rs an unknown view read as `View::Summary` fails an_unknown_view_is_refused
- red: machine/views.rs a failed list's reason -> `first_reading` fails a_detail_frame_shows_an_unknown_value_with_its_reason
- red: machine/views.rs volume key `free` -> `available` fails the_detail_frame_keeps_its_shape

## Acceptance criteria audit

- [x] C3.1 `detail_starts_reads_with_the_first_subscriber_and_stops_with_the_last`:
  10 s with no view reads only the 5 s load; two performance feeds read
  totals, disks and network once per second for both; dropping one keeps them;
  dropping the last stops them while the load goes on.
- [x] C3.2 `a_view_frame_changes_what_is_read`: after `set_views({summary})`
  the totals stop and disks and network go to every 5 s. The mux path calls
  the same `set_views` on a `view` frame.
- [x] C3.3 `performance_reads_the_totals_every_second`: a change at 1, 2, 3, 4
  and 5 s, each frame with CPU, memory, disks and network.
- [x] C3.4 `the_history_is_sent_once_when_performance_opens`: 720 hour points
  and 1,440 minutes in the first frame, none later or in summary, again after
  performance opens again.
- [x] C3.5 `a_peer_detail_goes_through_the_shared_peer_subscription`: two pages
  on the peer's performance make one upstream open `{level: "detail", own:
  true, views: ["performance"]}`; a `view` frame to summary reopens it with
  `views: ["performance", "summary"]`; never two upstreams at once; each page
  reads the peer's frame under the peer's daemon id.
- [x] C3.6 `an_unknown_view_is_refused`.
- [x] C3.7 `a_detail_frame_shows_an_unknown_value_with_its_reason`: disks
  `TimedOut` -> `disks: null`, `unknown.disks: "timed_out"`; a thread count
  `NotSupported` -> `null` with its reason in `uptime.unknown`; a disk busy
  `NotSupported` -> `busy: null`, `unknown.busy: "not_supported"`.

## Deviations from plan

- `crates/ralphy-daemon/src/machine/views.rs` — cause: the 500-line cap;
  `machine.rs` with the views and the frame shape would be about 680 lines,
  so the views and their frames are a sibling module (ADR-0022).
- `crates/ralphy-daemon/src/machine/fleet.rs` — cause: the peer store and the
  shared subscriptions are private fields of `Fleet`; `Fleet::hold_peer` holds
  a payload on the peer the store names (the call site of `Machine::hold_peer`).
- `crates/ralphy-daemon/src/machine/history.rs` — cause: `hour()` and `day()`
  now have a caller, so their `expect(dead_code)` attributes would be
  unfulfilled and fail the build.
- `crates/ralphy-daemon/src/machine/wire.rs` — cause: `reason` is now
  `pub(super)`, so the detail frame maps an unknown with the meter's one rule.
- `crates/ralphy-daemon/src/peer/subscription.rs` — cause: `MACHINE_LEVELS`
  gains `"detail"` at its end, as phase D's report prescribed; without it the
  union asks the peer for `meter`.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` — cause: the
  shared-replies ratchet needs a reader of `fixture("machine-detail")` before
  Stage 4 (the parent's ruling); one small test of the frame's shape.

## Decisions

- **A main daemon's upstream at `detail` sends `machine.meter` frames that
  carry the views:** `{ "daemons": [<own entry>], "views": { "performance":
  {...}, "summary": {...} } }`. The meter and the detail of one peer share one
  subscription (phase D: one per peer and kind), and `PeerState::Live` keeps
  only the last frame. Rejected: separate `machine.meter` and `machine.detail`
  frames on the upstream — the 5 s meter read and the 1 s view read fall on the
  same tick, so the detail frame would replace the meter frame in the watch and
  the fleet's meter would miss the peer's entry. Rejected too: a second
  `SharedKind` for the detail — a second upstream per peer, and phase D's plan
  holds `views` on the same subscription. `fleet.rs` reads the peer's entry
  unchanged.
- **A view's CPU and memory come from a second reader** (`Devices::totals`).
  Rejected: holding `Load` at 1 s — the hour ring would hold 12 minutes, not an
  hour, and the meter would read a span of 1 s.
- **The first frame goes at once,** with `null` and `first_reading` for each
  part not read yet, so the history is drawn before the first 1 s read. The
  reads of the views are forgotten when the last view drops, so no frame shows
  a value read long before.
- **An own open skips a view name it does not know** (a newer main daemon may
  ask for `top`); a page open with an unknown view is refused.
- **A peer the store does not name** gets one frame `{ daemon, state:
  "disconnected", view }`: the open is served before the store is read.

## Surprises / notes

- The history passes to a peer's page only when the upstream sends it: in the
  first frame after the upstream opens (or opens again on a new union). A
  second page that joins a peer's performance with no change of the union gets
  no history; its chart starts empty. Stage 4 should draw a missing `history`
  as no points.
- The first disk and network rates after a view opens span the time since the
  last read of those counters, which may be minutes before (the reader of
  `ralphy-machine` keeps its previous counters). After one interval they are
  current.
- A summary page gets a frame after each read of a held metric, so while
  another page holds performance it gets one each second.

## Noticed, not touched

- `crates/ralphy-daemon/src/machine/fleet.rs:158` `live_entry` names a frame
  that is not `machine.meter` as unsupported; a peer frame of another verb on
  the machine subscription would show the peer as unsupported. Not reached
  today (Decision above).
