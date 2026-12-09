# Consoles view (#1142) and lint pins (#1206) - Staged Program

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/consoles-view-1142-pins-1206.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/consoles-view-1142-pins-1206-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/consoles-view-1142-pins-1206.md <phase id> <event> "<detail>"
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
- Worktree root: `C:/Dev/ralphy/worktrees/` — `/worktrees/` is already in `.gitignore`; each phase
  tree lives there on its own branch (named in its plan's hand-off prompt).

## Context
Epic #1142 (the Consoles sidebar view) has four open sub-issues after #1143 (ADR amendments,
merged in PR #1149): #1144 the tracer list, #1145 marks, #1146 states and the waiting count, #1147 the
`+` and the menu move, #1148 click, tap and the context menu. Issue #1206 (raise the lint tool pins) is
unrelated to the view and rides in the same program as its own phase. Issues read on 2026-12-09.

Why phases: six backlog items, one pull request each (every issue asks for its own changelog fragment
and gate). Each phase plan has two stages.

- **A** (#1144) — the list above Files and the reveal. Every other view phase builds on it.
- **B** (#1145) — the roster serves a mark per adapter; rows draw it. Public contract change.
- **C** (#1146) — spinner, halo, time, waiting count.
- **D** (#1147) — the `+` opens the Consoles menu; the canvas button and the Go-to menu leave; the
  shortcuts work from every view. It holds one decision the person should confirm (its Context).
- **E** (#1148) — click, tap, context menu.
- **F** (#1206) — oxlint, typos, html-validate, stylelint, then oxfmt and shellcheck.

B–E all edit the view's component and part, so they are stacked: each starts from the previous
phase's branch tip (A → B → C → D → E). F starts from `main` and runs beside A.

Merge order of the pull requests a human opens: F first (it changes the formatter the others run
under), then A, B, C, D, E, each retargeted to `main` after the one before merges. A view branch made
before F merged reruns the oxfmt step in write mode after its rebase.

Gate warnings carried here: each phase plan's summed stage size is small (about 25k–67k tokens), so the
gate may warn that a phase fits one session; the phases stay staged because each stage ships its own
outcome and the parent gates between them. Phase F Stage 2 lists a glob of existing `.ts` files for the
formatter-only commit (the prior-art exception of docs/BUILDING.md). The gate warns that
`styles/02-rail-sidebar.css` has 693 lines: AGENTS.md caps Rust, TypeScript, HTML and `.mjs` only, so
CSS needs no split. `ui-tests/harness.mjs` (471 lines) grows by one line at most in A and D.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `consoles-view-1142-pins-1206-a.md` | #1144 | none |
| B | `consoles-view-1142-pins-1206-b.md` | #1145 | A |
| C | `consoles-view-1142-pins-1206-c.md` | #1146 | B |
| D | `consoles-view-1142-pins-1206-d.md` | #1147 | C |
| E | `consoles-view-1142-pins-1206-e.md` | #1148 | D |
| F | `consoles-view-1142-pins-1206-f.md` | #1206 | none |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `consoles-view-1142-pins-1206-a.md` | d7a21e6f | closed (feat/1144-consoles-view) |
| B | `consoles-view-1142-pins-1206-b.md` | 90b721dd | closed, reviewer pass-with-notes (feat/1145-console-marks) |
| C | `consoles-view-1142-pins-1206-c.md` | 324acc5e | closed (feat/1146-console-states) |
| D | `consoles-view-1142-pins-1206-d.md` | e13c965a | closed (feat/1147-console-menu-plus) |
| E | `consoles-view-1142-pins-1206-e.md` | b83a8729 | closed (feat/1148-console-row-gestures) |
| F | `consoles-view-1142-pins-1206-f.md` | 5bb9a355 | closed, reviewer pass-with-notes (chore/1206-lint-pins) |

Left for a human: open six pull requests and merge them in this order: F, then A, B, C, D, E. Retarget each
view branch to `main` after the one before it merges. F changes no file format (oxfmt 0.82.0 wrote no delta).
Every verify script was fixed in the F and A branches (commit 5d827d85 / 10cd1cdc).
