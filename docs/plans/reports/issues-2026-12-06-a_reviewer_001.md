Final verdict: pass-with-pending

(reviewer's original first line follows)
Final verdict: pass-with-notes (reviewer); arbiter: _parent_

## Reviewer verdict

**Verdict: pass-with-notes** (deep review; diff `main..HEAD` = 23632060, 24a86f61, 48b54fee, b4533d8b;
the worktree `issues-2026-12-06-a`, `CARGO_TARGET_DIR` unset)

All 22 checks passed at HEAD b4533d8b. Each verify script returned rc=0. The logs are in
`docs/plans/logs/` in the phase tree. One finding is a real data risk (F1). It is a regression
against `main` in a rare state, and it needs a design choice, so it is `open` and not mechanical.

### Check table

| Check | Proof run | Settling assertion | Result |
|---|---|---|---|
| C1.1 | verify-stage-1 C1.1 | crates/ralphy-daemon/src/registry/tests/project.rs:19 `assert_eq!(entry.project.as_deref(), Some("owner/repo"))` (and :16 the TOML text) | PASS |
| C1.2 | verify-stage-1 C1.2 | registry/tests/project.rs:30 `assert_eq!(…project_identity…, key)`, :28 no `project` written | PASS |
| C1.3 | verify-stage-1 C1.3 | registry/tests/project.rs:45 `assert_eq!(entry.project.as_deref(), Some("owner/repo"))` | PASS (mutant M1 killed) |
| C1.4 | verify-stage-1 C1.4 | crates/ralphy-daemon/src/tests/agents_repos.rs:228-229 `project("path-abc") == "owner/repo"`, `project("owner/plain") == "owner/plain"` | PASS |
| C1.5 | verify-stage-1 C1.5 | crates/ralphy-daemon/src/fleet/tests/project.rs:15-16 | PASS |
| C1.6 | verify-stage-1 C1.6 | fleet/tests/project.rs:36 `project("owner/old") == "owner/old"` | PASS (mutant M4 killed) |
| C1.7 | verify-stage-1 C1.7 (narrowed regex) | crates/ralphy-daemon/assets/ui/wb-api.ts `RepoRow.project: string`, `FleetRepoRow.project: string` | PASS |
| C2.1 | verify-stage-2 C2.1 | registry/tests/project.rs:52 `entry.project_name("path-abc") == "o/r"` | PASS |
| C2.2 | verify-stage-2 C2.2 | fleet/tests/project.rs:52-53 | PASS |
| C2.3 | verify-stage-2 C2.3 | crates/ralphy-daemon/src/rekey/tests.rs:283 `claim_candidates(...) == []` | PASS (mutant M2 killed) |
| C2.4 | verify-stage-2 C2.4 | crates/ralphy-daemon/src/routes/presence/tests.rs:103 stamp unchanged after a config write | PASS (mutant M3 killed) |
| C2.5 | verify-stage-2 C2.5 | crates/ralphy-daemon/src/audit/read.rs:152 `events[0]["repo_name"] == "o/r"` | PASS |
| C2.6 | verify-stage-2 C2.6 | grep; checked by hand too: every non-test `is_hash_key(` call is on a project identity (rekey.rs:77, repo_stamps.rs:16, registry.rs:147) | PASS |
| C3.1 | verify-stage-3 C3.1 | crates/ralphy-cli/src/daemon/register/tests.rs:69-76 (`reg.slug == hash`, `entry.project == Some("o/r")`) | PASS |
| C3.2 | verify-stage-3 C3.2 | register/tests.rs:106-111 (the ledger moved, holds `"project":"o/r"`) | PASS |
| C3.3 | verify-stage-3 C3.3 | register/tests.rs:126-135 (the registry file is byte-identical) | PASS |
| C3.4 | verify-stage-3 C3.4 | register/tests.rs:197-203 (`("o/r","o/s")`, `former_slugs` empty) | PASS |
| C3.5 | verify-stage-3 C3.5 | register/tests.rs:174-180 | PASS |
| C3.6 | verify-stage-3 C3.6 | register/tests.rs:224-225 | PASS, but see F2 (mutant M5 survived) |
| C3.7 | verify-stage-3 C3.7 | crates/ralphy-daemon/tests/repos_rekey.rs:112-137 | PASS |
| C3.8 | verify-stage-3 C3.8 (narrowed grep) | no production `former_slugs` push or `store.rekey(` in crates/ralphy-cli/src or src/bin | PASS |
| C3.9 | `xtask changelog --check` | changelog.d/1169.md | PASS |

### Fault injection (scratch worktree at b4533d8b; removed after)

| Mutant | Change | Proof | Result |
|---|---|---|---|
| M1 | registry.rs `upsert`: `project` -> `project: None` | C1.3 | killed |
| M2 | rekey.rs:77 `is_hash_key(project)` -> `is_hash_key(slug)` | C2.3 | killed |
| M3 | repo_stamps.rs:16 back to `is_hash_key(&slug)` | C2.4 | killed |
| M4 | fleet.rs:164 peer `project` `unwrap_or_else(slug)` -> `unwrap_or_default()` | C1.6 | killed |
| M5 | register.rs:131 the second same-project check -> `if false && …` | C3.6 | **SURVIVED** |

### Parent rulings

1. `project: None` in `routes/api_desk/tests.rs` and `routes/api_sessions.rs:373`: sound. Both are in
   `#[cfg(test)]` modules (api_sessions.rs:257). The new field forces these one-line changes.
2. C1.7 and C3.8 narrowed: sound. C3.8 still catches a `former_slugs` push or extend, a `vec!` literal,
   and `store.rekey(`. `EventsStore::rekey` is the events-sink move that D3 requires. C2.6 skips any line
   that contains "project", which is loose, so I checked its sites by hand (above).
3. jscpd 25 -> 24 in ci.yml and steps.rs: sound. A ratchet count only goes down, and it changes in both
   places together.
4. The A3 test move in the same commit as the behavior change: a small breach of the plan's file note
   ("in their own commit"). It is acceptable because review of a moved and edited test file in one
   commit is harder but not wrong. It is a note, not a defect.

### Questions from the parent

- **`RegistryStore::rekey` has no production caller** (registry.rs:218): this is correct for this phase.
  D4 keeps the alias code for one release, and #1171 removes it. It is `pub`, so removing it now would
  change the public API outside the plan. Note only: #1171 must delete it together with its tests in
  registry/tests.rs:327-358 and attention/tick.rs:344.
- **`upsert` overwrite on a key collision**: this is a real data risk. See F1.
- **Self-heal after A3**: safe. `claim_candidates` (rekey.rs:77) tests the project identity. After
  the registrar sets `project = "o/r"`, the entry is no longer a candidate, so no loop starts after a
  restart. When the remote URL does not parse to a forge slug, the project stays a hash and the entry
  stays a candidate. That is the same as on `main`: the memo spaces out the retries.

### Findings

- **F1** — crates/ralphy-cli/src/daemon/register.rs:78-88 (`key_for_new_path`) and :120-139 —
  **severity: high (data integrity; regression against main)**. A forge-keyed entry that was renamed
  keeps its old key: key `o/r`, path `/A`, project `o/s`. A new path whose origin still gives `o/r`
  (for example a clone from the old URL, which GitHub redirects) finds no entry with project `o/r`,
  so `key_for_new_path` returns `o/r`. That key is the existing entry's. Then:
  (a) `previous` is the other entry's project `o/s`, so `migrated_from = ["o/s"]`, and
  `migrate_side_stores` renames the `o/s` ledger and events sink to `o/r`;
  (b) `upsert("o/r", "/B")` overwrites `/A`'s path;
  (c) `project` is cleared to `None`.
  The result: the renamed project leaves the registry, and its spend history moves under the old
  name. On `main` the rename moved the entry to key `o/s`, so key `o/r` was free and no
  overwrite happened. A fix needs a choice: refuse when `derived` is already a key with another
  identity, or give the new path a different key. No test covers this case.
- **F2** — crates/ralphy-cli/src/daemon/register.rs:130-134 — **severity: medium (test gap)**. Mutant M5
  disabled the second-clone check that runs after the project is chosen, and C3.6 still passed.
  C3.6 registers a *new* path, so `key_for_new_path` (:79-81) refuses it first. The check at :130 is
  the only guard for a path that *already has an entry*: its hash entry gains a remote whose project
  another entry at an existing path already holds. Without the guard, two entries share one project
  identity, and the first entry's ledger is merged into the other's. No test sees that branch.
  Fix: add a test where both paths are registered without a remote, then both gain `o/r`, and the
  second registration is refused.
- **F3** — crates/ralphy-daemon/src/registry.rs:218-238 — **severity: note**. `RegistryStore::rekey`
  is now production-dead and still writes `former_slugs`. This is correct by D4. #1171 must remove it.
- **F4** — crates/ralphy-daemon/src/bin/command_test_child.rs:131-137 — **severity: note**. The fake
  only handles a bare TOML key (`[repos.path-abc]`), and it adds a `project` line without removing an
  old one. That is enough for C3.7. A future test with a quoted forge key would silently not write the
  attribute.
- **F5** — plan stage 3 file note, commit b4533d8b — **severity: note**. The test move to
  `register/tests.rs` is in the same commit as the behavior change, not in its own commit (ruling 4).

Security, performance and maintainability: no new input surface. `project` is read from the local
`repos.toml` and from a peer reply. The peer value is used only as display text and as a field in
the reply, and it is not used as a path (fleet.rs:163-164). There is no new cost per request:
`project_identity` borrows. The pub fields added to `FederatedRepo` and `PeerRepoRow` change the
public API by addition. The plan's one-way doors name this change.

## Arbiter classification
| file:line | sev | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| ralphy-cli/src/daemon/register.rs:78-88,120-139 | high | open -> resolved by parent | yes | no (design choice) | new clone took the key of a renamed project: path overwrite, ledger moved |
| register.rs:130-134 | medium | must-fix | yes (test gap on a guard) | yes | post-choice second-clone check unreached by tests |
| ralphy-daemon/src/registry.rs:218-238 | note | nice-to-have | no | - | RegistryStore::rekey dead in production; #1171 removes it (ADR-0099 D4) |
| command_test_child.rs:131-137 | note | nice-to-have | no | - | fake handles a bare key only |
| commit b4533d8b | note | nice-to-have | no | - | test move shares the behavior commit |

## Fixes applied
Commit 6efef865 (fix round, opus): F1 untaken_key refuses a derived identity that is another entry's key (moved-repo case kept); F2 test a_second_registered_clone_cannot_take_the_same_project. Red lines in the commit. Re-review: reports/issues-2026-12-06-a_reviewer_002.md, pass-with-notes, 4/4 mutants killed.

## Resolved by the parent
F1: ADR-0099 does not decide a new clone whose identity is another entry's key. The parent chose to refuse (no data loss, cheap to reverse) instead of minting a new key (a new key scheme is a design choice). Evidence: re-review 002 confirms every upsert path is closed.

## Pending
- register.rs:88-99 (untaken_key). Reviewer: "a new clone of o/r takes the key of the entry renamed to o/s". Criterion: regression for someone who depends on today's behavior — on main such a clone registered as a new entry; now it is refused. Decision for Paulo: keep the refusal, or give such a clone its own new key (needs a key rule). Also N1 (002): the refusal message names no next step.

