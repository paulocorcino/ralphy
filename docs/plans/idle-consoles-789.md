# Idle consoles: the process registry and on-demand start (epic #789) - Staged Program

<!-- scaffolded 2026-12-17 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/idle-consoles-789.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/idle-consoles-789-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/idle-consoles-789.md <phase id> <event> "<detail>"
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
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/` — the repo already keeps its worktrees there; it is inside the
  repo, so add `**/.claude/worktrees/` to `.git/info/exclude` before the first tree is made

## Context
**Why phases.** Epic #789 asks for the survey before slice 1 of ADR-0083 (an idle console is suspended, then
hibernated), and the survey needs the process registry of ADR-0088. The start-up storm of #755 (D10, D12, D13 of
ADR-0083) needs no registry. These are two pull requests that touch different code, and each is too large for one
session. A short prep phase comes first, because both build on its corrected ADR facts, its glossary terms and its
split of `session/manager.rs` (496 lines, at the limit, and both phases add to it).

**What each phase delivers.**
- **P** (`docs/789-idle-consoles-prep`, from `main`): the stale facts of ADR-0083 and ADR-0088 corrected, the
  amendment that keeps the root in the custody record in every mode, the terms Custody record, Start queue and
  Console survey in CONTEXT.md, and `attach`/`watch` moved out of `session/manager.rs`. Two stages.
- **A** (`feat/789-process-registry`, from P's last commit): the Windows job spike that decides ADR-0088 D3, one
  container per console (job, cgroup, process group), the process registry, `ralphy console list|show|processes`,
  and the opt-in survey. ADR-0088 becomes accepted in its last stage. Eight stages in a chain.
- **B** (`feat/789-console-start`, from P's last commit): Always on in a console's gear menu, one start queue, the
  custody record with orphans ended at daemon start, a clean stop that saves each screen, Always on consoles started
  by the daemon, no start on page load, and the saved screen under a grey veil. Eight stages, two at a time at most.

**Merge order.** P first. Then A and B in either order: they meet only at merge, in `session/manager.rs`,
`session/manager/pump.rs`, `routes.rs`, `ralphy-proc-util/src/pid.rs` and two adjacent rows of
`docs/ARCHITECTURE.md`. The second pull request rebases on the first and resolves those files by hand; no file
needs a choice between the two, only both additions.

**Decision made against the gate's answer.** The approval said "accept in Stage 0" for ADR-0083 and ADR-0088.
`docs/adr/TEMPLATE.md` says an ADR is accepted in the commit that ships its code, and AGENTS.md says the source
document wins. So P only corrects facts; ADR-0088 is accepted in A's Stage 8, where the registry ships; ADR-0083
stays proposed, because its slices 1 to 3 are not built by this program.

**Left for a human after the program:** open the three pull requests in the merge order above; run the release
workflow on A and B for macOS (`gh workflow run release.yml --ref` with the branch name); the manual checks of each phase's
`## End-to-end verification`, run after `scripts/update-ralphy.ps1 -Yes`, which restarts the daemon and ends every
console; update the bodies of #755 to #758, which still describe the order before the 2026-11-15 and 2026-11-16
amendments.

**Gate warnings carried here:** P Stage 1 reads ~66k tokens (two long ADRs, read whole on purpose); the parent's part
of A and B is ~21k tokens, past the ~20k target but inside one read; several files are near 500 lines (listed in
each phase's Global conventions), and each stage splits first when it would pass the limit.

**Tools this machine needs.** Python 3.8 or later for `_verify.py` (the `uv` Python at
`C:/Users/paulo/AppData/Roaming/uv/python/cpython-3.12-windows-x86_64-none/python.exe`), and, for A's Linux clippy,
`rustup target add x86_64-unknown-linux-gnu` once before A starts.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| P | `idle-consoles-789-p.md` | #789 (ADR-0083, ADR-0088 facts; CONTEXT.md terms; manager.rs split) | none |
| A | `idle-consoles-789-a.md` | #789 survey, #755 registry (ADR-0088 D1 to D12) | P |
| B | `idle-consoles-789-b.md` | #755 start-up (ADR-0083 D6, D10, D12, D13) | P |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| P | `idle-consoles-789-p.md` | c3a59734b (`docs/789-idle-consoles-prep`) | pass-with-fixes |
| A | `idle-consoles-789-a.md` | da4cb5772 (`feat/789-process-registry`) | pass-with-fixes; F2, F3 open |
| B | `idle-consoles-789-b.md` | a19fdc112 (`feat/789-console-start`) | pass-with-pending |

Every phase ran its stages, end-to-end gates and a deep reviewer on Windows. The suite passes except 5 tests that
need a directory symlink, which this Windows account cannot create. Tests were built with debug info off, and
phase B with 2 build jobs (disk and memory, the operator's choice).

**Left for a human:**
1. Open the pull requests in this order: P first; then A and B, both based on P. A and B share
   `session/manager.rs`, `session/manager/pump.rs`, `routes.rs`, `serve.rs` and `docs/ARCHITECTURE.md`: the
   second to merge resolves.
2. Run the release workflow on A and on B (`gh workflow run release.yml --ref <branch>`): the Linux and macOS
   code (cgroup, process group, SIGTERM, the Unix custody path) was type-checked for Linux only, never run.
3. The manual checks in the `## End-to-end verification` of A and of B, after `scripts/update-ralphy.ps1 -Yes`.
4. Update #755 to #758 with what shipped. #789's suspension (slice 3) is not built: this program builds the
   survey and the start-up work it needs.
5. A F2 and A F3 are fixed on `feat/789-process-registry` (4d1c6baf2, ef77aa2bb). The open findings and
   gaps of B are done on `feat/789-console-start`: one daemon per store (a lock on
   `daemon.lock`; a second daemon stops with an error that names the store), a test of the screen save at a
   clean stop, ended custody entries pruned at start, `DeskRestoreDeps` cut to the reads it uses, Always on read
   from the desk record (so every page shows the same value), Always on for a free console of a WSL peer, and the
   saved screen of a peer console asked of its peer. Still open: a console relayed to a remote peer is not
   started by Always on (it needs the peer protocol), and on Unix the start pass ends no orphan (no creation
   time).
6. The operator accepted a 4th `clippy::exit` exception (A, the console launcher's 32-bit exit code).
