# Stage 3 — The machine channel and its meter level — Post-stage report

**Backlog items:** #1452 (channel)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-c.md

## Files changed
- `crates/ralphy-daemon/src/mux/kinds.rs` - `ChannelKind::Machine`, `parse("machine")`, the `queue_depth` arm
  (writer default), the `open` arm, the `Ctx.machine` field, the row in `every_kind_is_read_from_its_name`.
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` - (new) the kind: `enum Level { Meter }` read from
  `payload.level` (any other level, or none, is `Refused`); the task sends the latest entry at once, then one
  `machine.meter {"daemons": [Entry]}` frame per change of the machine's `watch`; the P2 `//` comment on `open`;
  the golden test C3.3.
- `crates/ralphy-daemon/src/routes/presence.rs` - `PageShared.machine` and its copy into `mux::Ctx`.
- `crates/ralphy-daemon/src/routes/shared.rs` - `RouterShared.machine: Arc<crate::machine::Machine>`.
- `crates/ralphy-daemon/src/routes.rs` - `machine: crate::machine::Machine::start_native()` (485 lines).
- `crates/ralphy-daemon/src/mux/socket/tests.rs` - the `page()` helper builds `Ctx.machine`.
- `crates/ralphy-daemon/tests/mux/machine.rs` - (new) the `/ws` proofs C3.1, C3.2, C3.5.
- `crates/ralphy-daemon/tests/mux/main.rs` - `mod machine;`.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-meter.json` - (new) the golden meter payload.
- `crates/xtask/tests/ui_contract/shared_replies.rs` - (second commit, parent ruling) a fourth source of message
  types: `channel_frames` reads the verb literal of `send_command_on(.., "<verb>", ..)` in the production text of
  `src/mux/kinds/`, named with `.` as `-`; the scan test has a channel row and a "channel frame scan is blind"
  guard; `production_text(root, dir)` is shared with the routes scan. `UNSHARED_BASELINE` stays 77.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` - (second commit) `machine-meter: the frame holds the live
  entry of this daemon with its numbers` reads `fixture("machine-meter")`: one entry, `daemon` "local", `state`
  "live", numbers for `cpu`, `memory.used` and `memory.total`.

## Gate results
- Proofs C3.1 to C3.5 pass (`cargo nextest run -p ralphy-daemon --locked --retries 2 -E ...`).
- `cargo clippy -p ralphy-daemon --all-targets -D warnings`, `cargo fmt --check`, `complexity --check --base main`
  and `oversized --check`: pass.
- Whole `ralphy-daemon` suite: 2154 passed (5 leaky), 2 skipped, exit 0, no retry. `gate --fast` runs in the
  verify script after the commit.

## Acceptance criteria audit
- C3.1 a meter open gets one `local`, `live` entry within 1 s: pass.
- C3.2 `{"level": "other"}` ends with `channel.closed` reason `refused`: pass.
- C3.3 the meter payload equals `machine-meter.json`: pass.
- C3.4 "machine" parses to `ChannelKind::Machine`: pass.
- C3.5 a second frame arrives about 5 s later with an `at` at least 4 s newer: pass.
- Gate: the first attempt was red on the ratchet `message_types_without_a_shared_reply_match_the_baseline`
  (STOP); after the parent ruling, the xtask suite (301 passed) and the UI suite (2178 passed) are green, and the
  verify script runs `gate --fast` on the second commit.

## Decisions
- **The first reading is taken when the daemon starts.** Shape: `Machine::start_native()` builds the
  `ralphy_machine::Reader`, reads once, records that reading, then starts the 5 s sampler. Rejected: the kind waits
  for the sampler's first read, which comes one interval (5 s) after the start, so a page that opens in the first
  5 s gets no entry at once (fails C3.1). `Machine::start` is unchanged, so C2.3 (12 reads in 60 s) holds. The
  first entry has `cpu: null` with `unknown.cpu = "first_reading"`: a busy share needs two readings.
- **The golden payload comes from a fixed reading, in a unit test of the kind.** Shape: `the_meter_frame_keeps_its_
  shape` in `kinds/machine.rs` builds the payload with `meter_payload(&Entry::from_reading("local", &reading))` and
  `crate::tests::golden::check("machine-meter", ...)` (the same include other unit tests use). Rejected: the frame
  read from a live `/ws` socket: its values change on every read, and the nullable parts differ by system
  (`commit` on Windows, `swap` on Linux and macOS), so one fixture cannot match the frame on all three systems.
  The fixed reading is a Windows shape with cpu 37 and memory 6 of 16 GiB, the numbers Stage 4's C4.1 uses.

- **A channel frame is a message type (parent ruling 2026-12-22).** Shape: the shared-reply ratchet reads
  `send_command_on(.., "<verb>", ..)` in `src/mux/kinds/` and names the type with `.` as `-` (`machine-meter`).
  Rejected: an exemption of `machine-meter` until Stage 4: the ratchet would not see the next channel frame either.
  A UI test reads the fixture now, so the orphan check holds before Stage 4.

## Deviations from plan
- The stage has two commits with the same subject: `9603f0586` (the channel) and a second one with the ratchet
  rule, its UI test and this report, after the parent's ruling on the STOP.
Consequences outside the file list (no design choice):
- `crates/ralphy-daemon/src/machine.rs` - `start_native()`, the `Entry` re-export the kind names, the
  `CPU_AND_MEMORY` constant; the module-level `dead_code` expectation is gone (the Stage 2 report asked for it).
  `latest` and `with_history` keep an item-level `cfg_attr(not(test), expect(dead_code))`: no caller until the
  `detail` level.
- `crates/ralphy-daemon/src/machine/history.rs` - the same item-level expectation on `hour` and `day`.
- `crates/ralphy-daemon/src/sampler.rs` - the `dead_code` expectation on `hold_forever` is removed: the machine is
  now its caller, so the expectation was unfulfilled.
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs` - a second `Ctx` literal the symbol grep found.
- The C3.3 proof lives in `src/mux/kinds/machine.rs` (a listed file's test module), not in `tests/mux/machine.rs`;
  see Decisions.

## Surprises / notes
- **STOP: the ratchet `message_types_without_a_shared_reply_match_the_baseline`
  (`crates/xtask/tests/ui_contract/shared_replies.rs`) fails on `machine-meter.json`.** It reads a fixture name as a
  message type: a registry verb, a UI route, or a push that matches `*.dirty`, `*.failed` or `session-*` in
  `src/routes/`. A socket channel frame (`machine.meter`, sent from `src/mux/kinds/`) is none of these, so no
  fixture name the plan could pick is a type, and `machine-meter` is reported as a stray. The same test's orphan
  check also needs a `ui-tests/*.test.mjs` that reads `fixture("machine-meter")`; that reader comes in Stage 4.
  Fixing it is a design choice in the ratchet (teach it channel frame types, or exempt this fixture until Stage 4),
  outside this stage's files, so it is returned to the parent.
- The first `gate --fast` also found `serve` in `kinds/machine.rs` at complexity 14 (the earlier local check ran
  while the file was untracked). It is split into `sent` and `next_entry`; the check passes.
- Red runs (each mutation reverted): C3.1, C3.2, C3.3 and C3.5 each failed alone. C3.4 extends a table row:
  removing the `"machine"` parse arm fails it and, by consequence, the two `/ws` meter tests.
- C3.2 passed before the kind existed (an unknown kind is refused too); its red is the mutation that maps every
  level to `meter`.
- For Stage 4: the reason words on the wire are `not_allowed`, `timed_out`, `not_supported`, `failed` and
  `first_reading` (underscores, Stage 2). The C4.4 claim spells `"not-allowed"`; the store reads the wire word.
- Red runs of the second commit (each reverted): no `channel_frames` in `message_types` fails both ratchet tests
  (`["machine-meter"]` is a stray); no `.`-to-`-` rename fails the scan row; the verb `machine.metre` in
  `kinds/machine.rs` fails the blind guard; in the fixture, `state` "gone", `daemon` "x", `cpu` null,
  `memory.used` a string, `memory.total` null and two entries each fail the UI test.
- Every router built in a test now starts one machine sampler (one native read every 5 s while the test runtime
  lives).
