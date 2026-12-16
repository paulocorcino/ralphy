# Stage 6 — ralphy vault shell — Post-stage report

**Backlog items:** #1412 (CLI, daemon)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed

- `crates/ralphy-proc-util/src/shell.rs` — new: `default_shell` (moved from the console
  spec, same rule) and `run_in_this_terminal` (see Decisions).
- `crates/ralphy-proc-util/src/lib.rs` — `mod shell;` and
  `pub use shell::{default_shell, run_in_this_terminal};` (492 lines).
- `crates/ralphy-daemon/src/session/spec/console.rs` — `console_spec` calls
  `ralphy_proc_util::default_shell()`; the local `fn default_shell` is gone (C6.6).
- `crates/ralphy-cli/Cargo.toml`, `Cargo.lock` — `ralphy-pty` under `[dev-dependencies]`.
- `crates/ralphy-cli/src/vault/run.rs` — `ChoiceArgs` (`--profile`, `--secret`, `--in`) with
  `payload()`, flattened into `RunArgs`; `Variable`, `warn_replaced` and `exit_code` are
  `pub(super)` for `shell.rs`.
- `crates/ralphy-cli/src/vault.rs` — `VaultCommand::Shell(run::ChoiceArgs)`, its `--in`, its
  dispatch.
- `crates/ralphy-cli/src/vault/shell.rs` — new: the terminal guard, `vault.env` with
  `shell: true` and the shell's file name as `program`, the opening line
  `Vault REPO · profile NAME · A, B`, the shell started with the variables and
  `RALPHY_VAULT=REPO/PROFILE` (repo alone when there is no profile), its exit code.
- `crates/ralphy-cli/tests/verbs/vault_cli_shell.rs` — new: C6.1–C6.3; the PTY test answers
  the ConPTY cursor query and strips escape sequences (the window title included).
- `crates/ralphy-cli/tests/verbs/main.rs` — `mod vault_cli_shell;`.
- `crates/ralphy-daemon/src/vault/uses.rs` — `UseVerb::Shell`.
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` — `Choice.shell`; a shell use is recorded as
  `Shell` with its profile; `use_of` requires a program for `run` and `shell`; the reply of a
  shell request adds `repo` and `profile`; `repo_key` (registry key of the checkout, an
  `owner/repo` key before a `path-<hash>` one).
- `crates/ralphy-daemon/src/vault/tests/cli_profiles.rs` — C6.4 (also asserts `repo` and
  `profile` in the reply).
- `crates/ralphy-daemon/assets/ui/wb-vault-uses.ts` — the verb `shell`, the optional `profile`;
  the Command column shows `<command> · profile <name>`, and `Shell from the command line`
  when a shell use has no program.
- `crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs` — C6.5.
- `docs/vault.md` — the `vault shell` row and section (the shell rule, `RALPHY_VAULT`, the
  opening line, no mask, an agent started inside gets every variable, the terminal rule, the
  record of uses).
- `changelog.d/1412.md` — new, `kind: internal`.

## Gate results

- Before the commit: `gate --fast` first failed on fmt, clippy (`wildcard_enum_match_arm` in
  `verbs.rs`), doc (`<repo>` read as HTML in a `///`), lint-added (the same two sites) and
  ratchets (`peer_reply_pin`); each was fixed and its step rerun green (fmt, clippy, doc,
  `docs/lint/gate.py added`, `cargo nextest run --locked -p xtask`). Every other row was ok.
- Crate suites with `--retries 2`: see the verify script's stamp (the parent reads it).
- `node --test crates/ralphy-daemon/ui-tests`: 2096 passed.

## Acceptance criteria audit

Red, one production mutation each, only the new test failed:

- [x] C6.1 `ralphy-cli/src/vault/shell.rs` guard `if false && …` — fails only C6.1.
- [x] C6.2 `shell.rs` `RALPHY_VAULT` renamed — fails only C6.2.
- [x] C6.3 `shell.rs` opening line prints `NAME=value` — fails only C6.3.
- [x] C6.4 seen red before the change (the use was recorded as `run`).
- [x] C6.5 seen red before the change (`useOf` refused the verb `shell`, no record read).
- [x] C6.6 `grep 'fn default_shell'` in `console.rs`: absent.

## Deviations from plan

Consequences outside the file list:

- `crates/ralphy-daemon/src/vault/verbs.rs` — the call sites of `cli::env`, whose signature
  gained `registry_path: Option<&Path>`: `cli_reply` passes `Some(registry_path)` for `Env`,
  `reply` passes `None`.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` — the `VaultUse` page type gained the optional
  `profile` and the verb `shell`; the pin keeps version 7 with the new hash and one comment line,
  as Known traps says. An older peer sends neither; an older page drops a `shell` line.

Other:

- The terminal guard text is lowercase, by the Rust baseline (`err-lowercase-msg`):
  `standard input is not a terminal: use \`ralphy vault run -- COMMAND\``.
- C6.1 sends piped stdin and also puts the helper shell in place, so a missing guard shows as
  a shell that ran.

## Decisions

- **The `vault.env` reply to a shell names the repo and the profile.** Literal shape:
  `{ status, env, repo, profile }` only when the payload has `shell: true`; the reply of
  `run` and its shared fixture are unchanged. `repo` is the registry key of the checkout the
  daemon located. Rejected: the CLI reads `repos.toml` and finds the deepest registered folder
  itself — a second copy of the locate rule (`checkout_holding`), which the daemon owns. Rejected:
  the CLI computing "no flag means `dev`" — the rule lives in `Choice` in the daemon.
- **`run_in_this_terminal(cmd)` in `ralphy-proc-util`.** A Ctrl+C reaches every process of the
  terminal; with a plain `status()`, `ralphy` would end under the shell and leave two shells on
  one terminal. On Unix the process becomes the shell (`exec`); on Windows it installs a
  `SetConsoleCtrlHandler` handler that swallows Ctrl+C and Ctrl+Break while it waits (a handler
  is not inherited, unlike the null handler, so the shell still gets both). Rejected:
  `stop_signal::install` — its second signal ends the process.

## Manual verification

human-required, not done by this stage: run `ralphy vault shell` from the shell tool of each
agent adapter (Claude, Codex, Cursor, Copilot, OpenCode, Gemini, Kimi, agy) and record whether
its standard input is a terminal; name in `docs/vault.md` an adapter that gives one. Then, in a
Windows console, `ralphy vault shell` and `echo $env:<NAME>`. Also press Ctrl+C at the prompt
of the shell on Windows and on Linux: the shell must stay and `ralphy` must not end.

## Surprises / notes

- Stage 5 also changes `peer_reply_pin.rs` (`VaultState`) and `verbs.rs`: the parent merges
  two pin hashes; the new hash is the one the ratchet prints after both.
- ConPTY sets the window title with an OSC sequence that holds the program's path; a test that
  reads PTY output must end an OSC only at BEL or `ESC \`, not at a bare `\`.
- ConPTY keeps the output open after the child exits; the test stops reading once `ralphy`
  exited and the output is quiet for 300 ms.
- Stage 7: a shell use reads as `{ verb: "shell", program: "<shell file name>", args: [],
  profile? }`.
