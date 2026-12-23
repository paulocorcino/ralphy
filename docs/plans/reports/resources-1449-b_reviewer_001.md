verdict: pass-with-fixes

# Reviewer gate: resources-1449-b (deep)

Reviewed range `d3a90c6a4..4da7f2464`. One fresh Opus reviewer, one fix round (`5e49acce6`),
one parent refactor (a jscpd clone the fix made), and one re-review, because F2's fix went
outside its finding's file.

## Evidence

- verify-all 2/2.
- `gate --fast` green at 4da7f2464 and again at the last fix commit.
- The Windows suite passed 5092 tests at 4da7f2464, and the doctests and `changelog --check` pass.
- After the fix: `ralphy-proc-util` and `xtask` passed 419 tests, and the macOS cross clippy passes.
- Nothing has run natively on Linux or macOS. That needs the release workflow run.

## Checks

All 17 checks (C1.1–C1.9, C2.1–C2.8) have a green proof and a located assertion. P3 holds:
`process_created` gives the same values as before. Windows proves it with a test (C1.4); Linux
and macOS were confirmed by reading the code.

## Fault injection

| # | Fault | Result |
|---|---|---|
| 1 | The Windows truncation stop takes any tail | killed (C1.2) |
| 2 | Linux `comm` parsed with `split_once(')')` | killed (C2.1) |
| 3 | A missing `io` file reads as zeros | killed (C2.2) |
| 4a | A `read_dir("/proc")` planted in the daemon | killed (C2.4) |
| 4b | `Path::new("/proc")` then `read_dir(root)` | survived. After the fix the scan finds it (C2.5) |
| 5 | `process_created` returns `unix_ms` | killed (C1.4) |

## Findings and arbitration

| ID | Severity | Finding | Ruling | Result |
|---|---|---|---|---|
| F1 | medium | the walk ratchet matched only `read_dir("/proc")` | must-fix | `"/proc"` literal + `WTSEnumerateProcesses`, `5e49acce6` |
| F2 | medium | macOS `session_of` read the whole table on each sample | must-fix | this user's pids again (`proc_listpids`), `5e49acce6` |
| F3 | low | Linux `StartTime::unix_ms` reads `btime` each call, no `Seen` pinning | open | phase G: use `ProcessFacts.created`, or pin |
| F4 | info | C1.7 tests the pure `tree_to_kill` only | note | - |
| F5 | info | the `process_created == start_time` line is true by definition | note | lines 75/81 carry P3 |
| F6 | info | the Windows parser assumes 64-bit, with no `target_pointer_width` guard | note | only x86_64 ships |
| R1 | low | `user_pids` gives the bytes-to-slots rule to `per_slot`; no test runs it natively | note | release workflow on macOS |
| R2 | low | `unix_tests.rs:141` says the unfilled slots are "stale"; they are zeros | note | - |
| R3 | low | the walk ratchet misses `"/proc/"` and a `concat!` root | note | a known limit of a text ratchet |

Privacy: the parent replaced the process names in the recorded Windows fixture with neutral
names before the stage was integrated. The reviewer confirmed that only generic Windows names,
`vmmemWSL` and the test binary remain. The `/proc` fixture names are made up.
