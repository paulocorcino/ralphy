# The ADE shows the containers of each host (epic #1426) - Staged Program

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/containers-1426-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426.md <phase id> <event> "<detail>"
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
- Concurrency: 1 — stages in flight across every phase that runs; each phase
  plan's own policy governs its stages (retries, stall window, working tree, reviewer).
- Worktree root: none beside `C:/Dev/ralphy/.claude/worktrees/containers-1426`. The phases are a chain, so all of them run in
  this one tree, each on its own branch from the closing commit of the phase before. A second tree would build the workspace
  from nothing.

## Context
Epic #1426: the ADE shows the containers of every connected host, live, with their logs, their origin and their network, and the
operator operates them. The decisions are ADR-0105 and ADR-0106; both are proposed and both wait for this code. The mockups are in
`docs/design-system/containers/`.

Six phases, one pull request each, 22 stages. Each phase ends in something an operator can use:

- **A** the tab lists the engines and containers of this machine, or says why it cannot.
- **B** the list lives: events, CPU and memory, and the WSL containers engine.
- **C** a container's detail, its logs, start, stop, restart and a shell.
- **D** the containers of every connected peer.
- **E** Origin, Network and Stats.
- **F** images, volumes and networks, removal and pull.

The order is a chain on purpose: each phase changes the same crate, the same route, the same channel and the same tab. D comes before E
and F so that what they add reaches peers with no work of its own.

**Merge order: A, B, C, D, E, F.** Each branch starts at the closing commit of the one before, so the pull requests are stacked. The parent
does not push and opens no pull request unless the operator asks. When a phase is merged, retarget the next one to `main`.

**One check, one place.** Nothing is proved twice on the same code:

- A stage proves its own claims once, in its verify script: narrow gates and the suites of the crates it changed.
- A phase runs the Final gates once. The proofs of `verify-all` are read from their logs, and the next phase's baseline is the same run.
- A browser check runs once per phase, in its last UI stage. The goldens, not a browser, hold the contract between daemon and page.
- The parent runs no test that a fresh stamp proves. The reviewer reads code and injects faults; it does not run the suites again.
- CI runs the Linux suite on each pull request, so no stage does. A stage with Linux code runs the Linux clippy only.

**Decisions the operator approved** (2026-12-26), each recorded where it applies:

- Values that the mockups show and D17 masks stay masked; "Show values" shows them (phase C, phase E).
- Engine verbs refuse a caller with a bearer; the refusal of a console token waits for ADR-0076 (phases A and C).
- The switch turns off the daemon it is on, not its peers (phase A).
- A peer's log follow has its own channel (phase D).
- An operation relayed to a peer is audited once, on that peer, with who asked (phase D).
- The token of a shell is in the custody record on disk (phase C).

**Left for a person at the end:** the pull requests, the status of the two ADRs, the look with a real WSL peer and a real phone, and Windows
containers, which stay "experimental" because nobody has measured them.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `containers-1426-a.md` | #1427, #1428 | none |
| B | `containers-1426-b.md` | #1429, #1430, #1432 | A |
| C | `containers-1426-c.md` | #1431, #1434, #1435 | B |
| D | `containers-1426-d.md` | #1436 | C |
| E | `containers-1426-e.md` | #1433, #1437, #1438 | D |
| F | `containers-1426-f.md` | #1439, #1440, #1441 | E |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `containers-1426-a.md` | `400f0aec7` | closed |
| B | `containers-1426-b.md` | `98fc6aee8` | closed |
| C | `containers-1426-c.md` | `c4f7610e9` | closed |
| D | `containers-1426-d.md` | `793c693d2` | closed |
| E | `containers-1426-e.md` | `336f72018` | closed |
| F | `containers-1426-f.md` | the commit of this row | closed |

Pull requests: one for each phase, merged in the order A to F. `main` was merged into E and F first (the time format of the browser).

Left for a person: accept ADR-0105 and ADR-0106, look at the view on a phone and with a WSL peer after both daemons run this version,
and the spike for Apple container (issue #1574). Windows containers are experimental: no engine for them was measured.
