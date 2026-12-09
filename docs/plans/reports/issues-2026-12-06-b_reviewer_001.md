Final verdict: pass-with-fixes

(reviewer's original first line follows)
pass-with-notes

## Reviewer verdict

Verdict: **pass-with-notes** (reviewer: deep, diff `6efef865..HEAD` = 871fa894, dc440df5, worktree
`.claude/worktrees/issues-2026-12-06-b`).

The behavior is correct. All 8 checks pass at HEAD. Two of the 5 mutants survive, so two tests have gaps.

### Check table

| Check | Proof run | Settling assertion | Result |
|---|---|---|---|
| C1.1 | verify-stage-1.py C1.1 | `crates/ralphy-daemon/src/tests/usage_project_identity.rs:80` `assert_eq!(row.map(\|r\| r["project"]), Some("o/r"))` for `session_id == "int-sess"` | green |
| C1.2 | verify-stage-1.py C1.2 | `usage_project_identity.rs:91` `assert_eq!(body["tokens"]["total"], 711)` (run + interactive) | green |
| C1.3 | verify-stage-1.py C1.3 | `usage_project_identity.rs:121-122` `fleet.interactive.len() == 1`, `session_id == "peer-int"` | green; weak (see F2) |
| C2.1 | verify-stage-2.py C2.1 | `ui-tests/wb-spend-panel.test.mjs:219-220` `match project=o%2Fr`, `doesNotMatch path-abc` | green; does not cover `loadRepos` (see F1) |
| C2.2 | verify-stage-2.py C2.2 | `wb-spend-panel.test.mjs:230-231` the same on `/api/usage` | green |
| C2.3 | verify-stage-2.py C2.3 | `wb-spend-panel.test.mjs:245-246`, row built by the real `fleetRows` | green |
| C2.4 | verify-stage-2.py C2.4 | `xtask oversized --check` exit 0 | green |
| C2.5 | verify-stage-2.py C2.5 | `xtask changelog --check` exit 0 | green |

### Fault injection (scratch worktree at dc440df5, removed afterwards)

| # | Mutant | Proof | Result |
|---|---|---|---|
| M1 | `usage.rs:270` `slug: key.clone()` (reverts the fix) | C1.1, C1.2 | killed |
| M2 | `usage.rs:443` `fleet.interactive.retain(mine)` removed (`scope_to_project` keeps every interactive row) | C1.3 | **survived** |
| M3 | `wb-projects-store.ts:229` `project: "path-abc"` (the local `loadRepos` mapping is broken) | the whole UI suite (1742 tests) | **survived** |
| M4 | `wb-projects-fleet.ts:91` `project: x.slug` | C2.3 | killed |
| M5 | `wb-spend-panel.ts:107` `openProject()?.slug` | C2.1 to C2.3 | killed |

### The questions in the brief

- **A request sent with another project's identity:**
  - No stale row: `projectIdentity` reads `openProject()`, which looks up the row by `repoRef(p) === openSlug` (`wb-projects-store.ts:80`). `loadLedger` passes `want`, which is `openSlug` at the same tick. Reloading the list replaces the row, so the value is never older than the list.
  - The `?? ref` fallback runs only when no row matches `openSlug`. Then it sends the ref, which is the same value the code sent before this change. That value is the project's own ref and cannot belong to another project.
  - A peer row always has `project`, because `fleet.rs:164` sets it to the slug when the peer sent none.
- **A peer on an older release:** its row gets `project = slug` (`fleet.rs:164`). Its interactive rows carry that same key as `project`, so `/api/usage` still keeps them. `/api/spend` is local only (out of scope, as before).
- **Double counting:** none. Each scanner gives a session to the first matching repo only (`find_repo`, `attribution.rs:77`; `claude.rs:79` `find`). Changing the label does not duplicate a row. When two entries share one project identity, their separate sessions are added together under that identity, which is the intended join.
- **C1.3:** it runs on the fold, not on a live peer route. It was green before the change and stays green under M2, so it proves only that a peer row survives the fold. I accept it as a fold-level check, with F2.
- **`kind: internal`:** correct. #1169 has not shipped in a release, so this change completes it inside the same release.
- **Lens:** no `any`; the one new import in the UI test is a value import; no markup change. The scanner API (`RegisteredRepo`) is unchanged. No security or performance concern.

### Findings

- **F1** `crates/ralphy-daemon/assets/ui/wb-projects-store.ts:229`, should-fix (test gap). No test covers the local `loadRepos` mapping `project: x.project`: M3 survives the full UI suite, because C2.1 and C2.2 put the rows in with `setProjects`. A regression there would quietly send the slug again for every local project. Add one assertion where the `loadRepos` test of `wb-projects-store.test.mjs` already maps a `/api/repos` row (that file has 491 lines), or have C2.1 load its row through `loadRepos`.
- **F2** `crates/ralphy-daemon/src/tests/usage_project_identity.rs:95-122`, nice-to-have. C1.3 has no row that should be dropped, so M2 (no interactive filter) survives. Add a peer row with `project: "path-abc"` and assert that the scope drops it.
- **F3** `crates/ralphy-usage-scan/src/claude.rs:83` (and the same `email_cache.entry(r.slug)` in codex/kimi/opencode/copilot/cursor/antigravity), low, note only. The actor email cache is keyed by `slug`, which is now the project identity. Two clones of one `owner/repo` at different paths share one cache entry, so the second clone's sessions get the first clone's `git user.email`. This only matters when the two clones set different emails. The plan's tier rationale expected the key to stay one per entry, and that no longer holds. This file is outside the diff, so I report it and do not fix it.

## Arbiter classification

| file:line | sev | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| wb-projects-store.ts:229 | should-fix | must-fix | yes (unguarded mapping; a break silently reverts the fix) | yes | test in wb-projects-store.test.mjs |
| tests/usage_project_identity.rs:95-122 | nice-to-have | must-fix | yes (surviving mutant on the filter) | yes | one more peer row |
| ralphy-usage-scan/src/claude.rs:83 | low | open | maybe | no (outside the diff) | actor email cache keyed by project identity |

## Fixes applied

Commit 3c2bb1e0 (fix round, sonnet): F1 test 'loadRepos loads the project identity of a row, not its slug' (red: project: x.slug); F2 peer row of another project must be dropped (red: scope_to_project keeps every row). Parent re-ran verify stage 1 9/9, stage 2 12/12, UI suite 1743/1743.

## Resolved by the parent

F3: the registry now refuses a second clone of one project on the same machine (phase A), so two local clones cannot share the cache entry; across machines each daemon scans its own sessions. Left as a note for a possible issue, no code change in this phase.

## Pending

None. Manual, for Paulo after update-ralphy: Spend and the Ledger of a re-keyed repo show run and interactive spend together.

