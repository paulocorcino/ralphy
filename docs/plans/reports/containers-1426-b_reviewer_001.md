# pass-with-fixes

Range `400f0aec7..684154528`; fixes in `b7c5fd4cc`.

## Reviewer verdict

`pass-with-notes` (condensed by the parent). All 21 checks have a located assertion. The findings come from reading the code; the
reviewer did not reproduce them and injected no fault. No leak of a task or a tunnel, no wrong load math and no value outside the
field list was found.

## Arbiter classification

The parent classified the findings. All are defects or visible gaps.

- F1, medium-high, `daemon/src/containers.rs`, `containers/reader.rs`: after an engine restarts, the list can stay on "stopped" or
  lose the row. Design choice: open.
- F2, low-medium, `containers.rs`: a silent engine delays the list of the others. Design choice: open.
- F3, low-medium, `containers/src/tunnel/end.rs`: a tunnel program that hangs is never ended. Design choice: open.
- F4 to F7, low: a missed change at the first open, a read by a hidden page, a fold that moves to another engine, a false warning
  of the sweep. Mechanical: must-fix.
- 4a: an engine that starts while the tab is open is seen only after Refresh. Design choice: open.
- 4b: an engine that refuses `/events` makes the page read about every 5 s. No change: that read keeps the list right.
- From the stages: the page does not show the `wslc` code, and the reader has no log line. Mechanical: must-fix.

## Fixes applied

All in `b7c5fd4cc`, one test for each, seen red alone: F4 to F7, the `wslc` code in the text, the log lines of the reader, and a
Refresh button that spins only for the user's own read. The test of C2.6 has a new name, because the first open reads the list too.

## Resolved by the parent

- F1: an engine that was reached keeps its row while a page is subscribed, and is read again after it comes back.
- F2: a read does not wait for an engine that its reader knows is lost.
- F3: a tunnel program ends 30 s after its pipes closed, through its own handle (ADR-0105 D4).
- 4a: while a page is subscribed, the daemon searches again every 60 s (ADR-0105 D5).
- `PEER_REPLY_PIN`: the hash changed for the optional field `code`; the protocol version stays 7, as the test allows.

Limits that stay: an engine that hangs with its stream open is known as lost after about 70 s at most, and a hung engine can delay
one load sample by 5 s.

## Pending

None.
