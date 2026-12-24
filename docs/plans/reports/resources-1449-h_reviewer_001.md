verdict: pass-with-fixes

# Reviewer gate: resources-1449-h (deep)

Reviewed range `e80eed573..29e369c9f`. One fresh Opus reviewer, one fix round
(`23f4d2881..8435b6a50`), one re-review (the gate's tier is critical), and one fix by the
parent (`9742ee2db`) for the part of finding 3 that the re-review found still open.

## Reviewer verdict

pass-with-notes.
- **Checks:** all 20 (C1.1–C1.7, C2.1–C2.3, C3.1–C3.5, C4.1–C4.5) have green stamps from
  verify-all and a located assertion.
- **P11:** `ralphy-machine` keeps one `#[ignore]`.
- **Fault table:**

| Fault | Proof | Result |
|---|---|---|
| F1 `linux.rs` `pid_of` `==` → `!=` | C1.6 | killed |
| F2 `windows.rs:73` needed length leaves out the header | C1.2 | killed |
| F3 `linux.rs:93` message length past the buffer is clamped | C1.4 | killed |
| F4 `machine.rs:224` `forget(View::Ports)` keeps the ports | machine and subscription tests | survived |
| F5 `wb-resources-ports.ts:63` `isPageDaemon &&` removed | C4.2 | killed |

- **Deep lens, no defect:**
  - Windows table sizing and buffer alignment.
  - Netlink length checks: multi-part replies until `NLMSG_DONE`, and the 1 s limit.
  - XNU mirror sizes and offsets under pack(4), and the end-of-list rule.
  - The `// SAFETY:` comments.
  - Daemon: per-view reset counters, a section only on change, the open read on `spawn_blocking`, and an older peer that ignores the view.
  - Cost: about 25 ms per Linux read, every 10 s, only while a Ports view is open.

## Arbiter classification

| # | `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|---|
| 1 | `ralphy-machine/tests/probe.rs:224` | should-fix | must-fix | yes | yes | the Mac probe expected the stub's "not read yet" |
| 2 | `ralphy-daemon/src/machine.rs:224` | should-fix | must-fix | yes | yes | F4 survived: no test forgets the ports |
| 3 | `wb-resources-ports.ts:70` | minor | must-fix | yes | yes | a peer's any-address port was copied as localhost |
| 4 | `wb-resources-ports.ts:63` | minor | must-fix | yes | yes | Open was offered where localhost does not reach |
| 5 | `machine/ports.rs:222` vs `top.rs` | note | nice-to-have | no | - | `belongs_to` vs `belongs`; C3.5 names `belongs_to` |
| 6 | `fixtures/ports/linux-sock-diag*.bin` | low | must-fix | yes | yes | `nlmsg_pid` held the recorder's port id |
| 7 | `docs/ARCHITECTURE.md:143,262` | note | nice-to-have | no | - | outside the plan's files |
| R1 | `wb-resources-ports.ts:82` | medium | must-fix (parent) | yes | yes | re-review: a tunnel page copied localhost |
| R2 | `wb-resources-ports.ts:63` | low | nice-to-have | yes | no | `127.0.0.2` gets Open on localhost |
| R3 | `wb-resources-ports.ts:59` | low | must-fix (parent) | no | yes | `"*"` never arrives |

## Fixes applied

- **1, `23f4d2881`:** the probe expects `cut == None` and a non-empty list on every system. It runs only on macOS, so there is no red line here; the macOS clippy passes.
- **2, `0b2b5bace`:** `the_ports_are_forgotten_when_the_last_ports_view_drops`.
  - red: `machine.rs forget(View::Ports) keeps detail.ports`.
- **3, `8d16b1332`:** a peer's any-address row copies the address as sent. The Resources page knows no host name of a peer.
- **4, `5bf505823`:** `localhostReaches(row)` gates Open.
- **6, `8435b6a50`:** `nlmsg_pid` is 0 in both fixtures. 48 bytes changed, all at header offsets 12–14.
- **R1 and R3, `9742ee2db` (parent):** Copy address writes localhost only when Open would, and the any-address set drops `"*"`.
  - red: `listenAddress keys on isPageDaemon only`.

After the fixes:
- `ralphy-machine` and `ralphy-daemon` pass 2253 tests, and the UI suite passes 2228.
- clippy (also for macOS), fmt, complexity, oversized, tsc and oxlint pass.
- `gate --fast` is green at `9742ee2db`.

## Resolved by the parent

- **R2:** an address in `127.0.0.0/8` other than `127.0.0.1` is rare for a listener. Keep as a note.
- **3 for peers:** copying `0.0.0.0:<port>` is honest but weak. The row's title shows the bind address. A peer host name would need the Hosts data, which is outside this phase.

## Pending

None. The open notes (5, 7, R2) and the Mac probe run go to the program summary.
