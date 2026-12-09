Final verdict: pass-with-fixes

(reviewer's original first line follows)
pass-with-notes

## Reviewer verdict

**Verdict:** pass-with-notes (deep). Diff `main..HEAD` = 66e16b3f, docs only, the three declared files.

### Check table

| Check | Proof run | Evidence (`file:line`) | Result |
|---|---|---|---|
| C1.1 | `python docs/plans/issues-2026-12-06-c-verify-stage-1.py C1.1` | `docs/adr/0032-daemon-mode-supervised-launcher.md:1012` `## Amendment (2026-12-06, #1138): ...`; decisions 1-9 at :1032-1081, Consequences :1083, Compliance :1091 | PASS |
| C1.2 | `... C1.2` | `docs/adr/0072-the-security-model.md:169-171` "Ralphy's secrets are removed after it is merged (ADR-0032, amendment of 2026-12-06)" inside D7 | PASS |
| C1.3 | `... C1.3` | `docs/adr/0072-the-security-model.md:24` `Amended 2026-12-06: D7, ...` | PASS |
| C1.4 | `... C1.4` | `CONTEXT.md:312` `**Shell environment**:` with `_Avoid_: login env, profile env.` at :316 | PASS |
| C1.5 | `cargo run -q -p xtask -- gate --fast` | every row ok or `skipped (docs)`, rc=0 | PASS |

### Fault injection (scratch worktree from HEAD, removed after)

| # | Mutation | Check | Result |
|---|---|---|---|
| 1 | heading date 2026-12-06 -> 2026-12-05 (ADR-0032:1012) | C1.1 | FAIL (killed) |
| 2 | D7 pointer rewritten without "ADR-0032" | C1.2 | FAIL (killed) |
| 3 | whole D7 pointer sentence deleted | C1.2 | FAIL (killed; no later ADR-0032 text satisfies the 2500-char window) |
| 4 | header `Amended 2026-12-06: D7` -> `D8` | C1.3 | FAIL (killed) |
| 5 | `**Shell environment**:` -> `**Shell env**:` | C1.4 | FAIL (killed) |
| extra | deleted the removals line of decision 6 (ADR-0032:1059) | C1.1 | PASS (survived; see finding 5) |

### Security lens

D7 stays first: decision 6 (ADR-0032:1056-1063) puts the removals after the shell environment and only `spec.env` after them; the Consequences (:1085-1089) record the `ralphy-pty` remove-before-set fact and require filtering the merged map, so a secret a profile exports is not set. Decision 2 forbids logging values; decision 4 lists names only. ADR form matches the earlier amendments (italic status, numbered decisions, Consequences, Compliance). Plain English holds; no idioms found.

### Findings

1. `docs/adr/0032-daemon-mode-supervised-launcher.md:1056-1060` — **medium** — Contradiction with phase D. Decision 6 says one merge order for every spawn site, with removals = secrets, inherited session markers and colour suppressors. Phase D Stage 1 (`docs/plans/issues-2026-12-06-d.md` order step 3 and check C1.3 `a_pipe_child_removes_only_the_secrets`) keeps the `Pipe` children of runs and verbs at "secrets removed only". With the shell environment now merged into Pipe children, a profile that exports a session marker or `NO_COLOR` reaches a `ralphy` run child under phase D but not under the ADR text. One of the two must say which removal lists apply per child kind (D7 is kept either way, since `SECRET_ENV` is removed for both).
2. `docs/adr/0032-daemon-mode-supervised-launcher.md:1064-1065` — low — Decision 7 (`PATH`) speaks only of the Unix unit pin. Windows `PATH` composition (phase D C4.3 `path_joins_the_system_and_user_values`: system value then user value) and how it relates to the `PATH` widening in `pty_command` (phase D Stage 5) are not decided in the ADR; a phase D agent must infer them.
3. `docs/adr/0032-daemon-mode-supervised-launcher.md:1032-1081` — low — The plan's `## Swept` maps data lifecycle to C1.1 ("the resolved environment lives in memory only; nothing is written to disk"), but the amendment never states it. Add one sentence, or correct the Swept row.
4. `docs/adr/0072-the-security-model.md:169` and `CONTEXT.md:315` — low — "reaches every child" / "every child it starts" is wider than the decision: phase D Context excludes the daemon's own tool calls (git, autostart, peer tunnels, hook check), and decision 6 names only the PTY sessions and `ralphy` children. Say "every session and run the daemon starts" or similar.
5. `docs/plans/issues-2026-12-06-c-verify-stage-1.py` (check_C1_1) — low — C1.1 checks only the heading; deleting the removals of decision 6 (the D7-relevant sentence) survives. The decision content is proven only by reading. Acceptable for a docs stage, noted for the record.
6. `docs/adr/0032-daemon-mode-supervised-launcher.md:1096` — low — Compliance maps `a_hanging_profile_costs_one_timeout` to decisions 2 and 4, but phase D's C3.3 proves the timeout only; decision 4 (last good result) is proven by phase D C5.4 under another name. Also `a_profile_banner_does_not_break_the_result` is a parser unit test in phase D Stage 2, not a real-shell test (the real-shell banner test is `a_banner_in_the_real_shell_is_ignored`). Names match phase D; only the mapping is loose.

## Arbiter classification

| file:line | sev | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| 0032:1056-1060 | medium | must-fix | yes | yes | ADR claimed run/verb children lose markers and suppressors; phase D keeps today's rule |
| 0032:1064-1065 | low | nice-to-have | no | - | Windows PATH join is a build detail of phase D C4.3 |
| 0032:1032-1081 | low | must-fix | yes | yes | memory-only stated by Swept, absent from text |
| 0072:169, CONTEXT:315 | low | must-fix | yes | yes | "every child" wider than the decision |
| verify C1.1 | low | nice-to-have | no | - | docs stage; read by the reviewer |
| 0032:1096 | low | nice-to-have | no | - | test names match phase D; mapping loose only |

## Fixes applied

Parent applied, commit 0c40101f: decision 6 names the removals per child kind (every child loses SECRET_ENV; a PTY child also loses markers and suppressors and gets terminal values; a run/verb child keeps the rest as before); decision 2 says the result lives in memory only; ADR-0072 D7 and CONTEXT.md name consoles, agent sessions, runs and verbs. Verify 8/8, gate --fast exit 0.

## Resolved by the parent

Finding 1: which side is right? Phase D's plan (Stage 1 order step 3, C1.3) keeps today's Pipe rule; that is the no-behavior-change choice for runs, so the ADR text was corrected to match it (D7 holds either way).

## Pending

None.

