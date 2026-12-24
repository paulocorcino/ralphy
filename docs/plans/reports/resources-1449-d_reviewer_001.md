pass-with-fixes

# Reviewer gate: resources-1449-d (deep)

Diff range `985eecd81..e63128d97`, then the fix round `e63128d97..4e79bbc99`. Reviewer and re-reviewer: fresh
Opus subagents, deep. The session guard refused a scratch worktree, so faults were injected in the session tree and
each file was restored with `git checkout --`. Arbiter classification by the parent.

## Reviewer verdict

**pass-with-notes.** Every check has a green stamp (tree `e8633207b` = HEAD `e63128d97`) and a located assertion.
Two of five mutants survived, and one behaviour gap was found (stale numbers on a half-open peer socket).

### Check table

| Check | Assertion | Result |
|---|---|---|
| C1.1 | `peer/subscription/tests.rs:184` `upstreams() == 1` after two holds | proven |
| C1.2 | `subscription/tests.rs:193-196` `union(&holds) == {"level":"meter","own":true,"views":["a","b"]}` | proven |
| C1.3 | `subscription/tests.rs:210-220` `upstreams()==1` at 100 ms, `==0` at 400 ms | proven |
| C1.4 | `subscription/tests.rs:228-234` `Unsupported`, `opens == 1` | proven |
| C1.5 | `subscription/tests.rs:244-254` `Disconnected`, then `upstreams()==1` once the port listens | proven |
| C1.6 | `grep -nE 'nudge\|wake' peer/subscription.rs` finds nothing | proven |
| C2.1 | `tests/mux/machine_fleet.rs:218-220` ids `["local", PEER_ID]`, `live` | proven |
| C2.2 | `machine_fleet.rs:242-248` `ids == ["local"]` on every frame | proven |
| C2.3 | `machine_fleet.rs:261-271` "disconnected" within 20 s, `cpu`/`memory` null | proven (graceful stop only: F1) |
| C2.4 | `machine_fleet.rs:282-286` `unsupported` | proven |
| C2.5 | `mux/kinds/machine.rs:148,157` state order; `golden::check("machine-meter--fleet", …)` | proven |
| C3.1 | `ui-tests/wb-machine-peers.test.mjs:53-56` meter shown, tooltip | proven (could not tell the peer's numbers: F3) |
| C3.2 | `wb-machine-peers.test.mjs:62-64` no bar, "Disconnected" | proven |
| C3.3 | `wb-machine-peers.test.mjs:69-70` meter and word hidden | proven |
| C3.4 | `wb-machine-peers.test.mjs:77-81` WSL tooltip and summary title | proven |

### Fault injection

| # | Surface | Mutation | Result |
|---|---|---|---|
| M1 | union change reopens the upstream | `subscription.rs:147` closure returns `changed && false` | survived (F2) |
| M3 | refused → unsupported, no retry | `subscription.rs:328` retries | killed |
| M4 | disconnected drops the numbers | `subscription.rs:331` no `Disconnected` on `End::Lost` | killed |
| M5 | own-only answer | `machine.rs:115` `if own && false` | killed |
| M6 | a header reads its own entry | `wb-machine-store.ts` `entryOf` returns the local entry | survived (F3) |

### Findings

1. **F1 (medium)** `crates/ralphy-daemon/src/peer/subscription.rs:366-379` — the upstream read has no time limit;
   a peer that vanishes without closing its socket (sleep, network loss) stays "live" with its last numbers, which
   breaks D1. The peer sends a channel-0 heartbeat every 2 s (`mux/socket/page.rs:180`).
2. **F2 (low)** — no test proves that a change in the union reopens the upstream; no production caller changes the
   union today; phase F (`views`) depends on this path.
3. **F3 (low)** `ui-tests/fixtures/machine-meter--fleet.json` — the live peer's numbers equal the local entry's, so
   C3.1 cannot catch a header showing the local numbers.
4. **F4 (low)** `subscription.rs:326-329`, `fleet.rs:94-97` — "unsupported" ends the task for good, and the holds
   are renewed every 30 s, so a refused peer that is later updated stays "unsupported" until every page has been
   closed for 30 s (follows P1).
5. **F5 (low)** `subscription.rs:346-349` — a reachable peer with another protocol version reads "disconnected" and
   is dialed every 15 s.
6. **F6 (info)** `fleet.rs:196-202` — a frame from the page drops a pending store read until the next tick; the
   page sends nothing on this channel today.

Nudge and wake: the subscription never calls the nudge or `wake_open`; `diagnose_failed_dial` may start a local
`ssh -L` forward through `tunnel::hold_open` and runs `wsl.exe --list --running --quiet`, which starts nothing on
the remote side (the same probe `/api/fleet` uses). Tasks, concurrency and the bearer token handling are sound.

## Arbiter classification

| `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `subscription.rs:366-379` (F1) | medium | open → fixed | yes | no | The silence limit's value and place were a choice; ruled, then fixed |
| union reopen (F2) | low | nice-to-have | no | — | Test gap; phase F adds the first caller that changes the union |
| `machine-meter--fleet.json` (F3) | low | must-fix | no (test) | yes | A surviving mutant on the stage's own check; one obvious fix in listed files |
| `subscription.rs:326-329` (F4) | low | nice-to-have | no | — | Decided by P1 |
| `subscription.rs:346-349` (F5) | low | nice-to-have | no | — | Every peer of the fleet runs the same protocol version (P1) |
| `fleet.rs:196-202` (F6) | info | nice-to-have | no | — | No sender today |

## Fixes applied

- **F1** — parent ruling: 10 s with no message of any kind on the upstream is lost. `5547dbbd5 fix(daemon): a
  silent peer reads as disconnected (#1453)`: `peer/client/channel.rs` `next_within(silence)` wraps each socket
  read in a timeout (heartbeats and pings are read inside `PeerChannel::next`, so the wait sits there);
  `Timing.silence` (10 s in production). Test `a_silent_peer_is_disconnected_and_dialed_again`.
- **F3** — `c4a8b1b0e test(ade): the peer header shows the peer's own numbers (#1453)`: the peer's golden entry is
  CPU 12 %, 2 of 8 GiB; C3.1 expects them; the M6 mutant now fails C3.1.
- **Re-review (deep, conditional: the F1 fix left its finding's file)** — `pass-with-notes`: the limit restarts on
  any message, the read is cancel safe, `PeerChannel::next` is unchanged for its other callers. One finding: no test
  proved that a heartbeat restarts the limit (a timeout around the whole `next()` survived). Applied by the parent:
  `4e79bbc99 test(daemon): a peer that only beats between frames stays live (#1453)` (real peer, 3 s limit, 8 s
  live); the mutant fails it alone.
- Re-gated: `gate --fast` green at `c4a8b1b0e`, Windows suite 5109 passed, doctests ok, `verify-all` 3/3; the
  test commit `4e79bbc99`: fmt, clippy, the daemon suite (2166 passed) and `gate --fast`.

## Resolved by the parent

- **F2** — follow-up for phase F, which holds `views` and is the first caller that changes the union: its stage that
  holds `views` should prove the reopen.
- **F4, F5** — not human stakes: both follow P1 (one protocol version across the local fleet, updated together).
- **Re-review F-B** (`channel.rs:130`, the pong flush outside the timeout) — no change: the subscription sends only
  `channel.open` and pongs, so the send buffer cannot fill.

## Pending

None.
