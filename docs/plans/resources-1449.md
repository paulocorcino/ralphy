# Resources: each daemon reads its own machine (epic #1449) - Staged Program

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/resources-1449-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449.md <phase id> <event> "<detail>"
   ```
   Events: `phase-started`, `phase-closed` (with its closing commit or summary), `halted`.
   After a compaction, a resume, or any doubt: read this run log, then the run log of each
   started phase, before the next action.
2. **Phase frontier.** A phase is *ready* when every phase its `Depends on:` names is closed.
   Start ready phases in table order: log `phase-started`, then run that phase plan's own
   `## Execution model` as its parent, from this same session.
   Phases ready together run side by side: their ready stages form one frontier, launched
   longest `chain` first across phases, never more in flight than `Concurrency` below, and each stage is launched, integrated and verified as
   its own phase plan says, in its own phase's tree, under `## Execution policy` § Worktree root.
3. **Phase close.** A phase is closed when its plan's last step is done (end-to-end
   verification, reviewer gate, summary). Log `phase-closed`, then recompute the ready phases.
   A closed phase lives on in git, its run log and its summary; its plan is not read again.
4. **Red.** A phase that halts for a human holds only the phases that depend on it; the others
   go on. Once nothing can run, stop with the halted phase's own message and notification.
5. **After the last phase**, fill `## Program summary` and list what is left for a human (the
   pull requests to open, and their merge order from `## Context`).

## Execution policy
- Concurrency: 3 — stages in flight across every phase that runs; each phase
  plan's own policy governs its stages (retries, stall window, working tree, reviewer).
- Worktree root: `C:/Dev/ralphy/worktrees/` — `.gitignore` already ignores `/worktrees/`. The Ralphy guard
  hook refuses `git worktree add` from Bash: create a tree from PowerShell with backslash paths
  (`git worktree add C:\Dev\ralphy\worktrees\<tree-name> -b <new-branch> <base-commit>`).

## Context
Epic #1449 builds the Resources view of ADR-0107 (`docs/adr/0107-each-daemon-reads-its-own-machine.md`): a CPU and
memory meter in each machine header of the Projects tree, a load summary, a Resources tab (Performance, Top
consumers, Ports), a detached popup, and two attention requests (short memory, nearly full disk). Its nine issues
#1450–#1458 are nine pull requests, so the work is nine phase plans, one per issue, in the slice order of the ADR
and the epic. The mockup is `docs/design-system/resources/`; the measured facts per system are
`docs/research/host-resources-0107/`.

**What each phase delivers.** A: the sampler type with an interval per metric, and `windows-sys` declared once in
the workspace (refactors). B: one process-table
reader per platform and one `StartTime` type in `ralphy-proc-util` (refactor). C: the leaf crate `ralphy-machine`
(CPU, memory), the 24 h history, the `machine` socket channel at level `meter`, and the local header meter and
load summary. D: one shared peer subscription and the meters of every daemon of the local fleet. E: the memory
state, free disk space and two attention kinds. F: uPlot and `wb-chart.ts`, disks and network, the `detail`
level, the Resources tab with Performance, and the popup. G: Top consumers with "Belongs to". H: Ports. I: GPU.

**What already exists, and what this program consolidates** (read-only inventory of 2026-12-22):
- The process table is walked twice with Toolhelp (`ralphy-proc-util/src/lib.rs` `kill_tree_windows`,
  `container/facts.rs` `windows::snapshot`) and once over `/proc` (`container/group.rs` `session_of`). The
  `OpenProcess` alive check, the executable path (`QueryFullProcessImageNameW`) and the macOS `proc_pidinfo` call are
  each written twice or three times across `pid.rs`, `facts.rs`, `group.rs` and `facts/macos.rs`. A start time has
  three units: `pid::process_created` gives FILETIME ticks (Windows), clock ticks since boot with `boot_id`
  (Linux) or microseconds (macOS); `ProcessFacts.created` gives Unix milliseconds. Phase B makes one reader and one
  `StartTime`, and the old walks become its callers.
- The observer sampler (`process_registry/observers.rs`) runs every metric at the smallest interval any observer
  asked for. Phase A turns it into the sampler type of D8.
- `PeerPollers` (`routes/ws_tree/peer_pollers.rs`) holds a peer's tree watch over an HTTP long poll and stops at the
  last release, with no linger. Phase D builds the shared subscription of D11 beside it, on the peer socket-channel
  link (`peer/client/channel.rs`); the file tree stays on `PeerPollers` (ADR-0107 D11: it moves later).
- Nothing reads machine-wide CPU, memory, disks, network, GPU or listening ports today, and ADR-0105's machine load
  (#1430) is not built: there is nothing else to merge. No chart library and no `wb-chart.ts` exist; #1433 is not
  built, so phase F vendors uPlot.
- Facts that look the same but stay apart: container totals (job accounting, cgroup `cpu.stat`, which count ended members) are
  not the sum of a process table; `pid_is_alive` (`kill(pid, 0)`) is a liveness check, not a table read; the resync
  (60 s) and job-event (1 s) rhythms and the ADR-0105 containers load sampler stay their own.

**Decisions taken at plan time** (the operator approved them on 2026-12-22; every phase builds to them):
- P1 — Peer protocol. `PEER_PROTOCOL_VERSION` stays 7, and peers still match it exactly
  (`peer/client/handshake.rs`). `machine` is an added channel kind: a peer whose daemon does not know it refuses
  the open (`channel.closed {reason: "refused"}`), and its header shows no meter. Raising the version was rejected:
  every peer would show "Update Ralphy" until it is updated.
- P2 — Who may open `machine`. ADR-0107 D10 refuses a console token and the MCP tools, but neither exists in the
  daemon yet (ADR-0076 is proposed; `mux::Ctx` has only `SocketAudit` with `Actor::Device | Bearer | Unknown`).
  `Bearer` cannot be refused, because a main daemon opens a peer's channel with it. So `machine` opens for any
  socket the `/ws` guard admits, as `tree` does. When ADR-0076 adds the console token, its first slice adds the
  refusal to `machine`; phase C writes this in a `//` comment beside the open function.
- P3 — `StartTime` and stored data. `custody.json` (`Writer.created`, `Root.created`) and the agent worktree
  record (`owner_created`, with `GONE_AT_OPEN = 0`) keep the values they store today. `StartTime` converts at those
  edges; no stored file changes and nothing is migrated.
- P4 — uPlot. Version 1.6.32 (still the newest on npm, MIT), vendored under `assets/ui/vendor/uplot/`: the ESM build
  served as `uPlot.esm.mjs` and loaded on first use through `loadVendor` (the header meter and the load summary are
  CSS bars and never load it), `uPlot.min.css` and `LICENSE`, pinned in `vendor/manifest.json`. No `uPlot.d.ts`: the
  binary does not embed `.d.ts` files, so a pinned one fails `vendored_files_match_the_manifest`; `wb-chart.ts`
  declares the part of uPlot it uses, with a type guard, as `wb-viewer-sheet.ts` does for Tabulator. `wb-chart.ts`
  is the only module that imports uPlot (ADR-0106 D2). #1433 reuses both.
- P5 — Platform code. Every parser of system data is a pure function compiled on all platforms and tested on
  recorded data in `tests/fixtures/`; only the native call is behind `#[cfg]`. macOS code is linted from Windows
  with `cargo clippy --target x86_64-apple-darwin` (measured 2026-12-22 on `ralphy-proc-util`: it passes, as nothing
  links). The native reads are `#[ignore]` probes a person runs on each system.
- P6 — Dependencies. `windows-sys` is declared once, in the root `[workspace.dependencies]` (phase A stage 2, the
  operator's request of 2026-12-22); every crate, `ralphy-machine` included, takes it with `workspace = true` and its
  own features. The other `windows-sys` versions in the lock (0.52 `ring`, 0.59 `alacritty_terminal`, 0.60
  `file-id`, 0.61 from 26 third-party crates such as `tokio` and `mio`) are third-party and stay until those crates
  move to 0.101, as `deny.toml` records; 0.101 itself also comes from `async-signal` and `dirs-sys`, so pinning ours
  to 0.61 would not remove a version. `ralphy-machine` uses no other Windows binding: the GPU memory total comes from
  D3DKMT in `windows-sys` (`Wdk_Graphics_Direct3D`), not from DXGI through the `windows` crate. It also depends on
  `ralphy-proc-util` and `libc` 0.2; phase F adds `objc2-io-kit` 0.3 for the macOS disks (with the `objc2` 0.6 of
  `ralphy-tray`) and runs `cargo deny check` in that stage; phase I adds `nvml-wrapper` 0.13 on Linux only (on
  Windows every GPU is read through PDH, ADR-0107 D5). Phase I starts with a spike that runs `cargo deny check`,
  because `deny.toml` denies multiple versions.
- P7 — Where the history lives. The 720 + 1,440 point history is a type of the daemon's machine module
  (`ralphy-machine` holds no timer and no state over time except the previous reading of each counter).
- P8 — ADE names. The header meter uses `machine-meter-*` classes (`meter-*` belongs to the Spend bars); the
  Resources styles go into a new `styles/14-resources.css`.
- P9 — The attention action. Phase E's action opens the machine's load summary; phase F changes it to open the
  Resources tab.
- P10 — Out of this program: #1430, #1433 and #1436 of the Containers epic; the file tree's move onto the shared
  peer subscription; the console-token refusal of P2.
- P11 — The native probe. The epic asks for `#[ignore]` probes of the native reads. They are one test file per crate,
  `crates/ralphy-machine/tests/probe.rs`, with one ignored test that phase C adds and later phases extend, so
  `IGNORED_TESTS` (`crates/xtask/tests/ratchets/skipped_tests.rs`) rises once, from 15 to 16, in phase C stage 1.
  This is the one ratchet raise of the program; an examples binary was rejected because it asserts nothing.
- P12 — Known risk, not fixed here: an older main daemon that reads a newer peer's attention list with an unknown
  kind fails that read and shows the peer as not answering, as the cloud kinds already do. Updating every daemon of
  the local fleet together avoids it.

**Branches and trees.** This plan lands on `feat/resources-1449`. Each phase runs in its own tree under the Worktree
root, on its own branch: A `feat/1450-sampler-type` from the landing commit; B `feat/1451-process-reader` and C
`feat/1452-local-meter` from A's tip (B edits the `windows-sys` entry of `ralphy-proc-util` that A rewrites); D
`feat/1453-peer-meters` and E `feat/1454-machine-warnings` from C's tip; F
`feat/1455-resources-tab` from D's tip, then `git merge --no-ff` of E's tip; G `feat/1456-top-consumers` from F's
tip, then `git merge --no-ff` of B's tip; H `feat/1457-ports` and I `feat/1458-gpu` from G's tip. A merge that
conflicts is a halt for a person. The parent creates each tree when its phase starts and removes its `target/` when
the phase closes.

**Pull requests and merge order** (a person opens them; merge is the operator's): A, B, C, D, E, F, G, H, I. Each
pull request targets `main` once the pull requests of its phase's parents are merged; until then it is a draft
based on its parent's branch. Before each pull request: `gate --fast` and the Windows suite (Final gates), and for
a phase that changes Linux or macOS code (B, C, E, F, H, I), a manual run of the release workflow
(`gh workflow run release.yml --ref <phase branch>`), plus the checks by hand on the operator's Mac (macOS 12,
Intel) and the Ubuntu 20.04 peer that each phase plan lists.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `resources-1449-a.md` | #1450 | none |
| B | `resources-1449-b.md` | #1451 | A |
| C | `resources-1449-c.md` | #1452 | A |
| D | `resources-1449-d.md` | #1453 | C |
| E | `resources-1449-e.md` | #1454 | C |
| F | `resources-1449-f.md` | #1455 | D, E |
| G | `resources-1449-g.md` | #1456 | B, F |
| H | `resources-1449-h.md` | #1457 | G |
| I | `resources-1449-i.md` | #1458 | G |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `resources-1449-a.md` | d3a90c6a4 on `feat/1450-sampler-type` | closed, reviewer pass-with-notes |
| B | `resources-1449-b.md` | 003519b06 on `feat/1451-process-reader` | closed, reviewer pass-with-fixes |
| C | `resources-1449-c.md` | 985eecd81 on `feat/1452-local-meter` | closed, reviewer pass-with-fixes |
| D | `resources-1449-d.md` | 9dde9f316 on `feat/1453-peer-meters` | closed, reviewer pass-with-fixes |
| E | `resources-1449-e.md` | d4447fe3b on `feat/1454-machine-warnings` | closed, reviewer pass-with-fixes |
| F | `resources-1449-f.md` | ecc18580f on `feat/1455-resources-tab` (merges E) | closed, reviewer pass-with-fixes |
| G | `resources-1449-g.md` | e80eed573 on `feat/1456-top-consumers` (merges B) | closed, reviewer pass-with-fixes |
| H | `resources-1449-h.md` | 72fcae267 on `feat/1457-ports` | closed, reviewer pass-with-fixes |
| I | `resources-1449-i.md` | d33662c70 on `feat/1458-gpu` | closed, reviewer fail, then pass-with-fixes |

Every phase ran serially in one tree (operator ruling). Each closed with its Windows suite, doctests,
`changelog --check` and verify-all green. Nothing is pushed and no pull request is open.

### Left for a person

1. **Pull requests, in this order:** A, B, C, D, E, F, G, H, I. H and I both start from G, so
   they are independent of each other. Each is a draft on its parent branch until the parent is
   merged.
2. **Release workflow:** run `gh workflow run release.yml --ref` with each of
   `feat/1451-process-reader`, `feat/1452-local-meter`, `feat/1454-machine-warnings`,
   `feat/1455-resources-tab`, `feat/1456-top-consumers`, `feat/1457-ports` and `feat/1458-gpu`.
   They change Linux or macOS code, and only this workflow runs the Linux and macOS suites before a
   merge.
3. **Probes by hand:** run `cargo test -p ralphy-machine --test probe -- --ignored --nocapture`
   on the Mac (macOS 12, Intel) and on the Ubuntu 20.04 peer.
   - H: port 22 with pid 1 on the Mac. The macOS port fixture is built from the XNU layout, not
     recorded.
   - I: the IntelAccelerator on the Mac. In WSL, the NVIDIA card (already passed once in Stage 3).
   - C, E, F, G: the probes their plans list.
4. **Manual checks:**
   - D: a WSL and a Mac peer in the Projects tree.
   - I: the Stage 6 browser check against `03-performance.png` and `05-top-consumers.png`.
5. **Open reviewer items** (details in `docs/plans/reports/resources-1449-<x>_reviewer_001.md`):
   - A: F1, the sampler instants (a design choice).
   - B: F3, Linux `StartTime::unix_ms` reads btime again; R1–R3.
   - C: 2, a failed free on macOS; 3, the Windows total on a per-core failure and processor groups.
   - D: F2, no test that a union change reopens the upstream.
   - E: F4, the name has no host-name fallback; F5, an unknown reading resets the hysteresis;
     F6, the global `WARNINGS` in tests; F7, the `local` key in two places.
   - F: F3, 1 h/24 h staleness; F6, a hidden window keeps reading; F10, two CPU numbers; N1, a
     peer joiner sees a history gap; N2, a fallback race; N3, `history_sent` after a reconnect;
     N4, the history copied every second.
   - G: 11, a nextest test group for the CPU-heavy top test (the repo has none yet); B, a reopen
     can blank a peer's top table; C, no reset check on the Totals, Disks and Network reads;
     12, `routes.rs` is at 500 lines.
   - H: the two wire keys `belongs_to` and `belongs`; `docs/ARCHITECTURE.md` still calls listening
     ports planned; a `127.0.0.2` listener gets Open.
   - I: F5, the D3DKMT adapter list is read every time; F7, no recovery from a hung PDH thread;
     R3, the first rate after a long gap averages the gap.
6. **Load flakes outside the program**, which pass alone:
   - `wb-setup-bar.test.mjs` "the menu reads the setup status again on workbench:setup-reread";
   - `wb-console-checkout.test.mjs` "a worktree.add the daemon never answers…";
   - `peer_channel::a_peer_channel_answers_the_peer_pings`;
   - `peer::cloud_sender` "a vault write in a peer checkout nudges its root".
7. **Disk:** this tree's `target/debug` grew past 100 GB twice during the run. The parent deleted
   `incremental/` (and once `build/`, approved by the operator) to continue.
