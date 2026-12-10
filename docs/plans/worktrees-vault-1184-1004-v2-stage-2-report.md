# Stage 2 — Capture: add, remove, watch and the git warnings — Post-stage report

**Backlog items:** #999
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v2.md

## Files changed
- `crates/ralphy-daemon/src/vault/capture.rs` — new (457 lines; its nudge task is in the child
  `capture/nudges.rs`, see Deviations). `read_open`, `change` (one locked
  read-modify-write of a vault; the file is written again only when the body changed, by a
  synced sibling renamed over it), `read_file`/`FileNow`, `now`; the full-vault source
  (`FullVault`, `full_vaults`, `forget`) and the dropped count (`add_dropped`, `dropped`);
  `Capture` (`new`, `catch_up`, `follow`, private `scan`, `watch`, `hold`, `repo_of`), the
  nudge task `nudged` with the per-folder quiet time, `start` and `follow_running`.
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` — new: `list`, `add`, `remove`, `ignore`,
  `vault_warnings`; private `listing`, `tracked_warnings`, `entry_path`, `on_disk`,
  `ignore_line`, `body_refusal`, `entry_refusal`.
- `crates/ralphy-daemon/src/vault/verbs.rs` — `VaultVerb::{List, Add, Remove, Ignore}`, their
  `VAULT_VERBS` rows and `run` arms; `vault.open` follows the opened vault.
- `crates/ralphy-daemon/src/vault.rs` — `mod capture;`, the Stage 1 `expect(dead_code)` on
  `mod entries` dropped, `pub(crate) use capture::{full_vaults, start as start_capture, FullVault}`.
- `crates/ralphy-daemon/src/dispatch/verb.rs` — `Verb::{VaultList, VaultAdd, VaultRemove,
  VaultIgnore}` in the enum, `from_query`, `ALL` and `effect_class` (list Observe, the rest
  Native).
- `crates/ralphy-daemon/src/dispatch/tests.rs` — four rows in the vault family; `ALL` is 64.
- `crates/ralphy-git-read/src/lib.rs` — `Read::{Tracked, Ignored}` (`ls-files --error-unmatch
  --`, `check-ignore -q --`), both prefixes on `READ_ONLY`, `run_on` appends one path after
  `--`, `is_tracked`, `is_ignored`, `exit_answer`.
- `crates/ralphy-daemon/src/attention.rs` — `Kind::VaultFull` (not dismissable),
  `RunsRead::vault_full`, `vault_request` chained at the end of `list`.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` — `"vault-full"`: "The vault is
  full", action `none`, no dot.
- `crates/ralphy-daemon/src/serve.rs` — `crate::vault::start_capture(&registry_path)`.
- `crates/ralphy-daemon/src/vault/tests/capture.rs` — new: C2.1–C2.7 and the fixture test.
- `crates/ralphy-daemon/src/vault/tests.rs` — `mod capture;`.
- `crates/ralphy-daemon/src/vault/entries.rs` — no change was needed: the `expect` sat on the
  `mod entries;` line of `vault.rs`.
- `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json` — six failures:
  `vault-closed`, `vault-bad-path`, `vault-not-a-file`, `vault-entry-too-large`,
  `vault-is-full`, `vault-no-entry`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.{list,add,remove,ignore}.json` — new shared
  replies; `vault.state.json` and `vault.state--none.json` gain `"warnings": []`.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — four tests read the new fixtures.
- `crates/xtask/tests/ui_contract/reply_fields.rs` — four `FLAT_REPLIES` rows.

## Gate results
- `cargo clippy -p ralphy-daemon -p ralphy-git-read --locked --all-targets -- -D warnings`: pass.
- `cargo nextest run -p ralphy-daemon --locked --no-fail-fast`: 1519/1519 pass.
- `cargo nextest run -p ralphy-git-read --locked`: 5/5 pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297/297 pass.
- `node --test crates/ralphy-daemon/ui-tests`: 1803 pass, 0 fail.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (no function over 10).
- `cargo run -q -p xtask -- oversized --check`: pass.
- `gate --fast` and the suites of the changed crates: run by the verify script after the commit.

## Acceptance criteria audit
Every mutation was applied alone, over the whole `vault::tests::` set, and failed only its test.
- C2.1 `one_content_change_gives_one_version_after_the_debounce` — pass (red: `nudges.rs` quiet
  time `quiet * 0`).
- C2.2 `a_touch_with_no_content_change_gives_no_version` — pass (red: `capture.rs` clears the
  last hash when the file's modification time is after the last version).
- C2.3 `a_change_while_the_daemon_was_stopped_is_captured_at_start` — pass (red: `catch_up`
  follows no checkout).
- C2.4 `adding_a_tracked_file_warns_with_add_to_gitignore` — pass (red: `tracked_warnings`
  filter `&& false`).
- C2.5 `an_ignored_vault_file_warns` — pass (red: `state` replies no warnings).
- C2.6 `a_full_vault_is_an_attention_item` — pass (red: `note_full` never records a refusal).
- C2.7 `no_log_line_of_a_capture_carries_content` — pass (red: a `trace!` of the content in
  `capture_one`).
- C2.8 `every_read_is_on_the_read_only_list` — pass (red: `["ls-files"]` taken off `READ_ONLY`).
- Extra: `the_entry_verbs_reply_their_shared_fixtures` — pass (red: `ignore` appends twice).

## Deviations from plan
Consequences outside the file list, each with its cause:
- `crates/ralphy-daemon/src/vault/capture/nudges.rs` — capture.rs passed 500 lines (507); the
  nudge task moved to a child module, no behavior change.
- `crates/ralphy-daemon/src/vault/verbs/open.rs` — C2.5: `vault.state` replies `warnings`, so the
  `FLAT_REPLIES` key check finds `"warnings"` in the file that writes it; `append_line` was taken
  out of `attributes` so `vault.ignore` appends a line by the same rule (one rule, one function);
  `refusal`, `failed`, `read_optional` became `pub(super)` for the entry verbs.
- `crates/ralphy-daemon/src/vault/keystore.rs` — `checkouts()` lists the open vaults from their
  records, for the scan at start; `vault_id` became `pub(crate)` for the attention item id.
- `crates/ralphy-daemon/src/vault/format.rs` — the `expect(dead_code)` on `write_body` dropped:
  capture calls it.
- `crates/ralphy-daemon/src/vault/access.rs` — the exhaustive arms of the four verbs (operator
  only, no password).
- `crates/ralphy-daemon/src/dispatch/argv.rs` — the exhaustive arm: the four verbs build no argv.
- `crates/ralphy-daemon/src/attention/tick.rs` — one line: the tick reads `full_vaults()` into
  `RunsRead`, so the route and the push see the full vaults.
- `crates/ralphy-daemon/src/attention/telegram.rs` — the exhaustive arms of `Kind::VaultFull`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state.json` — the reply gained `warnings`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json` — the reply gained `warnings`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.list.json` — new shared reply (ruling).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.add.json` — new shared reply (ruling).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.remove.json` — new shared reply (ruling).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.ignore.json` — new shared reply (ruling).
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — reads the new fixtures (ruling).
- `crates/ralphy-daemon/src/wording.rs` — the six refusals (ruling).
- `assets/wording/daemon.json` — their catalog entries (ruling).
- `crates/xtask/tests/ui_contract/reply_fields.rs` — four `FLAT_REPLIES` rows (ruling).
- `crates/ralphy-daemon/src/vault/entries.rs` is on the list but did not change: the Stage 1
  `expect` was on the `mod entries;` line of `vault.rs`.
- In `dispatch/tests.rs` the vault family rows moved to their own test,
  `vault_verb_effect_classes`, because `verb_effect_classes` passed clippy's 100-line limit;
  `takes_checkout_cwd_is_exactly_the_git_backed_family` now pins 64 verbs (the vault verbs find
  their checkout through `locate`, not as a working directory).

## Decisions
- **One reply shape for `vault.list`, `vault.add` and `vault.remove`**: `{status, entries:
  [{path, state, last, size}], dropped, warnings}`, the one-way door's list shape, so the ADE
  redraws the list from any of them. `vault.ignore` replies `{status, ignored: <path>}`.
- **A warning is an object**: `{"kind": "tracked", "path": …}` and `{"kind": "vault-ignored"}`.
  Rejected: bare strings — "Add to .gitignore" must send the path of the tracked file.
  `vault.state` replies `warnings` in all three states.
- **`dropped` counts since the daemon started**, by checkout, in memory. Rejected: a field in the
  body — that changes the persisted schema for a number the modal only reports.
- **The full-vault source is in memory** (`capture::FULL`, keyed by the canonical checkout), set
  by a refused capture and cleared by a capture of the same entry that fits or by its removal;
  `RunsRead::vault_full` carries it to `attention::list`. Its id is `vault:<key store id>`: an id
  with a `/` reads as a peer's. `vendor` is empty and `detail` is the path that did not fit.
  The kind is not sent to Telegram (`what` is `None`).
- **The quiet time is per folder**: a nudge names a folder, so the folder's entries are read once
  it was quiet for 1 s; a lost nudge (`Lagged`) reads every folder.
- **Capture has its own `WatcherManager`**, keyed by the canonical checkout, so the tree's
  watch counts are not shared; `start` keeps one capture for the daemon in a `OnceLock`, and the
  verbs call `follow_running`, a no-op in tests that run verbs alone.
- **The vault file is replaced by a sibling file renamed over it**, with plain permissions: the
  operator commits it. One process-wide lock serializes every read-modify-write of a vault.
- **The repo of a vault** is the deepest registered folder that holds the checkout.
- **`vault.add` refuses** a path that is absolute, climbs with `..`, holds `:`, starts with
  `.git`, or names the vault file; a missing file or a folder is `vault-not-a-file`.

## Surprises / notes
- Stage 3: `vault.list.json` holds one entry; C3.3 asks for three, so it needs a new variant
  fixture with its daemon test.
- `crates/ralphy-git-read/src/lib.rs` is at 464 lines and `dispatch/verb.rs` at 468: both within
  10% of the cap. The next read or verb there should split the file first.
- The verbs are operator-only; `src/tests/vault_access.rs` and `src/tests/peer_command.rs` list
  the verbs of the first slice and do not name the four new ones (Noticed, not touched).
