# Stage 2 — ralphy vault and the masking of run — Post-stage report

**Backlog items:** #1045
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v7.md

## Files changed

- `crates/ralphy-cli/src/vault.rs` — new: `VaultCommand` (`list`, `show`, `run`, `set`, `add`)
  and its dispatch `run`; the output of `list` and `show` (a hidden value is never printed,
  even if a reply held one); `set` refuses a value argument before it reaches the daemon, and
  reads stdin (`read_value`).
- `crates/ralphy-cli/src/vault/client.rs` — new: `Daemon`, one `POST /api/command` per verb,
  with the daemon token and the absolute `cwd`; a refusal of the daemon becomes the error as a
  `ralphy_wording::Failure`, so `failure_exit` prints its cause and remedy.
- `crates/ralphy-cli/src/vault/run.rs` — new: `RunArgs`, `vault.env`, the warning for a
  replaced variable, the spawn, the two copy threads and `Mask`, and the exit code.
- `crates/ralphy-cli/src/cli.rs` — the `Vault(vault::VaultCommand)` variant after `Config`
  (464 → 467 lines).
- `crates/ralphy-cli/src/main.rs` — `mod vault;` and one dispatch line (488 → 490).
- `crates/ralphy-cli/src/bin/vault_env_test_child.rs` — new: `env`, `split <NAME>`,
  `exit <code>`, `touch <file>`.
- `crates/ralphy-cli/tests/verbs/vault_cli.rs` — new: C2.1 to C2.8 against a real
  `ralphy daemon` on a free port, with a temp store and a temp checkout.
- `crates/ralphy-cli/tests/verbs/main.rs` — `mod vault_cli;`.
- `docs/vault.md` — the section "The vault from the command line" and "What the masking does
  not stop".
- `changelog.d/1045.md` — the fragment (`kind: feature`, `topic: vault`).
- `crates/ralphy-cli/Cargo.toml` — not changed: Cargo finds `src/bin/*.rs` by itself, as it
  does for `runlock_test_child`.

## Gate results

- Narrow proofs: `cargo nextest run -p ralphy-cli --locked -E 'test(/cli::tests/) |
  test(/vault/)'`: 32 of 32 pass (C2.1–C2.8, the two `Mask` unit tests, the CLI parse tests
  with `no_help_text_cites_an_adr`).
- `cargo clippy -p ralphy-cli --all-targets --all-features --locked -- -D warnings`: pass.
- `cargo run -q -p xtask -- oversized --check`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (`list` scores 8).
- `cargo run -q -p xtask -- changelog --check`: pass.
- The first verify run failed four `gate --fast` rows, all in this stage's code, now fixed:
  `markdownlint` (the table of `docs/vault.md` needs spaces around its pipes), `doc`
  (`<SECRET>_<FIELD>` in a doc comment is read as HTML), `lint-added` (`clippy::indexing_slicing`
  on new lines: reply members are read with `Value::get`, the mask walks slices) and `ratchets`
  (`lint_expects_do_not_grow`: the test child and the test no longer need a `print_*` expect).
  Each step was rerun alone and passes; `cargo nextest run -p xtask`: 297 of 297.
- `gate --fast` and the full `ralphy-cli` suite: run by the verify script after the commit; its
  stamp holds the result.

## Acceptance criteria audit

- C2.1 `run_masks_every_hidden_value_in_the_child_output` — pass.
- C2.2 `a_value_split_across_two_reads_is_masked` — pass.
- C2.3 `run_with_no_secret_is_refused` — pass.
- C2.4 `run_returns_the_exit_code_of_the_command` — pass.
- C2.5 `set_reads_the_value_from_stdin_and_refuses_it_as_an_argument` — pass.
- C2.6 `every_command_fails_without_a_prompt_when_the_vault_is_closed` — pass.
- C2.7 `a_command_outside_a_checkout_does_not_reach_the_vault` — pass.
- C2.8 `the_hidden_value_is_in_no_log_line_or_record_of_use` — pass (the daemon runs with
  `RUST_LOG=debug`; the test reads its stderr log, `daemon-audit.jsonl` and the record of uses).
- C2.9 the grep — no match.
- C2.10 `changelog --check` — pass.
- Each new test was seen red alone under its own mutation; the commit body has the `red:` lines.
  C2.8's mutation is in the daemon (`vault/verbs/cli.rs`, a log line with the variables),
  because the CLI sends no hidden value.

## Decisions (doors found mid-stage)

- **The test daemon is the real `ralphy daemon`**, started by the test with
  `RALPHY_DAEMON_DIR`, `RALPHY_USAGE_DIR` and `RALPHY_EVENTS_DIR` in a temp store, the release
  watch off (`daemon-release-watch-off`), on a port the test finds free. The CLI finds it as it
  finds the user's daemon: the port in the store's `daemon.pid`.
  Rejected: the daemon's `router` in the test process. It needs `tokio` as a new dev-dependency
  of `ralphy-cli`, and it does not test how the CLI finds the daemon.
- **A store with no token gets one** (`auth::ensure_token_at`) when the CLI first asks, as the
  peer announce does. The CLI must send a token: without an `Authorization` header a loopback
  request is the operator, whose verbs need `repo` and not `cwd`. On a loopback bind the
  daemon accepts any token, so the policy does not change; `ralphy daemon status` then says
  "access token: set".
  Rejected: failing with "run `ralphy daemon require-token on`". It changes the auth policy to
  use the vault.
- **`origin` is not sent.** No console or run id is in the environment of a console today
  (`RALPHY_GUARD_CONSOLE` is `1`, and `main` removes it), so every use says `terminal`.
  Rejected: inventing a variable for the id. It needs a change in the daemon's console spawn,
  which is outside this stage.
- **`vault add <path>` takes a path from the root of the checkout**, as the daemon reads it.
  Rejected: a path from the current folder. The CLI does not know the root of the checkout that
  the daemon finds, so it would need its own git call or a new reply field.
- **`set` refuses a terminal on stdin.** The value would show on the screen as it is typed,
  and the command would wait for a person. A pipe, a file or a closed stdin is read.
- **The mask holds back less than the plan says.** The plan keeps the last `longest - 1` bytes;
  the code keeps only an end of the output that is the start of a hidden value. A value split
  across two reads is still replaced (C2.2), and a prompt such as `Password: ` shows at once.
- **The exit code** is the command's own when it is 0–255; a signal or a larger Windows code
  gives 1.

## Deviations from plan

- `crates/ralphy-cli/Cargo.toml` is not changed (see above).
- `main.rs` grows by two lines, not one: `mod vault;` and the dispatch line.

## Surprises / notes

- C2.8 finds `vault.env` in the files the daemon writes (log at `debug`, audit, record of
  uses), and no hidden value in them.
- Once, in a mutation run right after a rebuild, `set_reads_the_value_from_stdin_and_refuses_it_as_an_argument`
  failed together with the mutated test; its output was not kept. Six runs of the eight daemon
  tests after it, and two more runs of that mutation, passed. It may be the vault write that
  Stage 1 saw fail once under load (`vault-step-failed`). Noticed, not touched.
- A test daemon starts in about one second on Windows; each of the seven daemon tests runs in
  about two seconds.
