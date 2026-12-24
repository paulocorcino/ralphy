verdict: pass-with-fixes

# Reviewer gate: resources-1449-f (deep)

Reviewed range `8e554aa85..58127e22d`. One fresh Opus reviewer, one fix round
(`fbbe240d1..011afdc6e`), one parent lint fix (`3142006d6`), and one re-review, because the
F1 and F2 fixes went outside their findings' files.

## Evidence

- verify-all 5/5 at 58127e22d.
- The Windows suite passed 5148 tests at 58127e22d, and the doctests and `changelog --check` pass.
- After the fix round:
  - `ralphy-daemon` passed 2190 tests, and the UI suite passed 2214.
  - `gate --fast` is green except `lint-added`, which failed on one indexing site; `3142006d6` fixes it.
  - The re-review commands pass.
- Nothing has run natively on Linux or macOS.

## Checks

All 41 checks (C1.1–C5.6) have a green proof and a located assertion.

## Fault injection

| # | Fault | Result |
|---|---|---|
| 1 | A local detail channel's hold is not released on close | survived, held only until the mux abort. After the fix it is killed by `the_view_reads_stop_when_the_channel_closes_or_drops` |
| 2 | `per_second` uses `wrapping_sub` | killed (C2.8) |
| 3 | The ADE shows an unknown rate as 0 | killed (C4.4) |
| 4 | `setView` sends no `view` frame | killed (C4.7) |
| 5a | The popup reads `$store.tabs` but does not use it | survived. After the fix it is killed by the Proxy in the popup test |
| 5b | The popup uses the tab store | killed (C5.4) |
| R | The re-review's fault: `carry_history` keeps no history | killed |

## Findings and arbitration

| ID | Severity | Finding | Ruling | Result |
|---|---|---|---|---|
| F1 | medium | a second page of a peer's performance view got no history | must-fix | partly closed, `1bd3def25` (see N1) |
| F2 | medium | an older peer that refuses `detail` lost its header meter | must-fix | `PeerState::MeterOnly`, `f0e6f910c` |
| F3 | low | the 1 h / 24 h charts stop being current after 5 min with the tab open | open | for a person |
| F4 | low | one disk with no volume listed showed "0.0 GB" | must-fix | `4924feb9a` |
| F5 | low | a summary's channel stayed open after its header was gone | must-fix | `4daea14c7` |
| F6 | low | a hidden browser window keeps the 1 s reads | open | a product choice |
| F7 | low | no test proved the reads stop when a channel closes | must-fix | `fbbe240d1` |
| F8 | low | the popup test caught a use of `$store.tabs`, not a read | must-fix | `59f03d928` |
| F9 | low | the `timed_out` tooltip text differed from the plan | must-fix | `1cc3a9a0b` |
| F10 | note | the list's CPU (5 s meter) and the stat row (1 s reader) can differ | open | - |
| N1 | medium | the kept peer history is from the current open; a page that joins later sees a gap | open | fix: reopen the upstream when a performance hold joins, or append samples |
| N2 | low | race: a hold that drops during the refusal can end an old peer's meter | open | fix: decide the fallback from the refused payload |
| N3 | low | after a peer reconnects, an open page drops the fresh history | open | fix: reset `history_sent` on a state that is not live |
| N4 | low | the full history is copied every second per frame and per page | open | fix: `Arc`, or strip it before the copy |

The plan allows one fix round, so N1–N4 stay open and go to the program summary.
