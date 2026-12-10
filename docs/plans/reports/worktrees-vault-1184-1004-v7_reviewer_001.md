pass-with-fixes

# V7 (#1045) reviewer gate, run 001

## Reviewer verdict

Level: deep. Verdict: pass-with-notes. Every check C1.1-C1.9 and C2.1-C2.10 has a located assertion and a green stamp
(C2.2 weak: the split is tested only at the middle of a value). A bearer reaches exactly list, show, env, set and add;
`vault.env` and `vault.set` are under the clear-text rule; a bearer cannot pick a checkout by `repo`; a `cwd` outside
every project is refused. The record of uses holds no value and no environment and is owner-only. The CLI spawns the
command directly, with no shell.

Fault injection (scratch worktree, removed):

- M1 a bearer also reaches `vault.reveal` - killed by C1.1.
- M2 `show` returns hidden values - killed by C1.2.
- M3 a failed record write is logged and `vault.env` replies anyway - survived.
- M4 `locate` takes the shallowest project - survived.
- M5 a held end of one byte is not held by the mask - survived.

Findings:

- `vault/verbs/cli.rs:90` - medium - "a use that cannot be recorded gets no value" has no test (M3).
- `ralphy-cli/src/vault/run.rs:266,300` - medium - the hold-back is untested for a split after the first byte (M5).
- `vault/locate.rs:68` - low - "the deeper project wins" and the worktree branch are untested (M4).
- `vault/capture.rs:108` - low - the rename has no retry on a Windows sharing violation; the likely cause of the
  `vault-step-failed` flake seen in Stage 1, Stage 2 and the final suite.
- `docs/vault.md:89-98` - low - the "does not stop" list leaves out a split across stdout and stderr, direct writes to
  the terminal, a same-user process reading the child's environment, and the exit code.
- `vault/uses.rs:44-50`, `verbs/cli.rs:235-242` - low - the record of uses has no size bound and no cap on argv.
- `ralphy-cli/src/vault/client.rs:91-97` - low - the CLI mints the daemon token when it is missing.
- `vault/verbs/cli.rs:133-145` - info - `vault set` on a new field without `--hidden` stores text, shown by `show` and
  not masked by `run`.
- `routes/ws_command/vault_verbs.rs:34` - info - under the `Localhost` policy a local process with no header is the
  operator (decided in V1).
- `ralphy-cli/src/vault/client.rs:37` - info - the CLI always calls `127.0.0.1`.
- `ralphy-cli/src/vault/run.rs:167-174` - info - a grandchild that keeps the pipe open makes `run` wait.

## Arbiter classification

- M3 - medium - must-fix - a security promise (D13) with no test.
- M5 - medium - must-fix - a masking promise with no test.
- M4 - low - must-fix - mechanical tests.
- rename retry - low - must-fix (parent ruling) - defect: yes, seen three times; the file is outside the phase's
  lists, and the parent widens the fix to it.
- masking limits in the docs - low - must-fix - the operator must know what the mask does not stop.
- record bound - low - must-fix - an owner-only file a bearer can grow without limit.
- CLI mints the token - low - nice-to-have - without a token the CLI would be the operator under `Localhost`, so the
  token keeps it in the bearer scope; the side effect on `daemon setup` is noted in the PR.
- `set` stores text by default - info - must-fix (parent ruling) - a secret stored without the flag is exposed; a new
  field is hidden unless `--text`.
- local process is the operator - info - nice-to-have - decided in V1 (ADR-0092 amendment).
- `127.0.0.1` only - info - nice-to-have.
- grandchild keeps the pipe - info - nice-to-have.

## Fixes applied

Split `95fa26f4` (the vault file write moves to `capture/replace.rs`), fix `71dd862d fix(vault): the CLI keeps a new
field hidden and the record stays bounded`: tests for M3, M5 and M4 (each fails under its mutant); the rename retries
on Windows access denied or sharing violation (5 tries, 20 ms doubling), with a Windows test that holds the file
open; the masking limits in `docs/vault.md`; `program` capped at 256 and `args` at 1024 characters, the record
trimmed to its newest half past 1 MiB under one lock; a new field set from the CLI is hidden unless `--text`. After
the fix: `gate --fast` ok, daemon + CLI 2446 passed.

## Pending

None in this phase.
