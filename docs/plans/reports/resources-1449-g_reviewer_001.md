verdict: pass-with-fixes

# Reviewer gate: resources-1449-g (deep)

Reviewed range `9f8eb682b..d2803af49`, and the merge of phase B itself. One fresh Opus
reviewer, one fix round (`8dc8b6382..b6350b9dc`), one re-review, because fix 3 went into
`peer/subscription.rs`. The parent then undid the daemon half of fix 7 (`37685e580`): the
re-review found it made a peer page say "unsupported" for a moment, and that text is false.

## Evidence

- verify-all 3/3 at d2803af49.
- The Windows suite passed 5176 tests, and the doctests and `changelog --check` pass.
- After the fixes:
  - `gate --fast` is green.
  - `ralphy-daemon`, `ralphy-machine` and `xtask` passed 2542 tests, and the UI suite passed 2220.
  - The re-review commands pass, and so do the 61 detail and top tests after `37685e580`.
- The probe on this Windows machine: one service read in 2.1 ms, 148 services.
- Nothing ran natively on Linux or macOS.

## Checks

All 16 checks (C1.1–C1.6, C2.1–C2.5, C3.1–C3.5) have a green proof and a located assertion.

## Fault injection

| # | Fault | Result |
|---|---|---|
| F1 | `console_of` ignores the start time | killed (C1.2) |
| F2 | a new process gets a CPU rate of 0 | killed (C2.5) |
| F3 | the `top` hold leaks on close | killed (C2.2) |
| F4 | a path is inserted as HTML | killed (C3.2) |
| F5 | the peer relay always sorts by CPU | survived. After the fix it is killed by `a_peer_top_frame_carries_the_rows_of_the_page_sort` |
| R | the re-review's fault: `forget_top` does nothing | killed |

## Findings and arbitration

| ID | Severity | Finding | Ruling | Result |
|---|---|---|---|---|
| 1 | medium | the peer `top` path had no test | must-fix | `8dc8b6382` |
| 2 | medium | stale top rows were shown as live after Top → other → Top | must-fix | `0f0f37556` |
| 3 | low-medium | Top frames went out every 1 s while a Performance view was held | must-fix | `20e53057b` |
| 4 | low | the Linux owner was root for a non-dumpable process | must-fix | `9fc9fb346` |
| 5 | low | no buffer growth in `EnumServicesStatusExW` and `getpwuid_r` | must-fix | `2a20330ad` |
| 6 | low | the walk ratchet missed the extended and full process classes | must-fix | `e13d4b940` |
| 7 | low | a peer without Top data showed an empty table with no reason | must-fix | `b6350b9dc`; daemon half undone in `37685e580` |
| 8 | low | the note gave only one meaning of "—" | must-fix | `c7a395737` |
| 9 | low | an unrelated test title lost a space | must-fix | `d55e591ad` |
| 10 | low | `DASH` was written in three places | must-fix | `a877fb536` |
| 11 | low | C2.3 keeps every CPU busy while other tests run | open | the repo has no nextest test group yet; a person decides |
| 12 | note | `routes.rs` is at 500 lines and `build_router` at 100 | open | the next change there splits first |
| 13 | note | the macOS coalition cost and behaviour are not measured | open | the Mac probe |
| A | medium | from fix 7: a peer page said "unsupported" while its new open started | parent fix | `37685e580` |
| B | low | a reopened upstream can blank the peer's top table for 5–10 s | open | accept, or open the new upstream before closing the old one |
| C | low | the Totals, Disks and Network reads have no reset check like Top's | open | a person decides |

An older peer that has no top view now leaves the Top table waiting with no note, as it did
before fix 7. That is the original low finding 7, and it stays open.
