# Stage 4 — worktree gc, the richer list, and the repo setting — Post-stage report

**Backlog items:** #1185
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w1.md

## Files changed
- `crates/ralphy-cli/src/mutate.rs`: `WorktreeCommand::Gc`, its dispatch line, and `list --format json` through `list_json`.
- `crates/ralphy-cli/src/mutate/worktree_gc.rs` (new): `gc` (text and JSON), the run lock for an applying run only, and `list_json` with `trees`.
- `crates/ralphy-core/src/settings.rs`: `WorktreeSettings.allow_outside: Option<bool>`, `allow_outside()` (off when unset), and the test.
- `crates/ralphy-cli/src/config.rs`, `config/write.rs`, `config/view.rs`: the key `worktree.allow_outside` (set, unset, text and JSON views, help).
- `crates/ralphy-cli/tests/verbs/worktree_gc.rs` (new), `tests/verbs/main.rs`: the CLI tests.
- `changelog.d/1185.md`: the fragment.

## Gate results
See the verify stamp of the stage; the named proofs C4.1 to C4.6 pass locally.

## Acceptance criteria audit
- C4.1 to C4.6: pass (each seen red alone, see the commit body). C4.7 by the verify script.
- Text output of `gc`: `removed <path>`, `pruned <path>`, `kept <path>: <reason>`, `refused <path>: <error>`,
  `branch kept: <name> (<why>)`. JSON is the `CollectReport` as it is (`removed`, `pruned`, `kept`, `refused`,
  `branches_kept`).

## Deviations from plan
- `crates/ralphy-core/src/checkouts/carry.rs`: two struct literals of `WorktreeSettings` got `..WorktreeSettings::default()` (call sites of the new field).
- `crates/ralphy-core/src/checkouts/tests.rs`: one struct literal of `WorktreeSettings` got `..Default::default()` (call site of the new field).
- `crates/ralphy-cli/src/config/tests.rs`: the sample value `true` for the new key in the registry coverage test.
- C4.5 reads the setting with `config get --json`; there is no `config view` verb.
- A dry run takes no run lock (it changes nothing); an applying run does.

## Surprises / notes
- The setting has no consumer yet: it is stored and shown only.
