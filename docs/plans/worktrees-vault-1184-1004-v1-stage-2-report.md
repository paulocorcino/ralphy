# Stage 2 — The key store and the create and open verbs — Post-stage report

**Backlog items:** #998
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v1.md

## Files changed

- `crates/ralphy-daemon/src/vault/keystore.rs` (new): `KeyStore` over `<store>/vaults/`; `keep`
  writes `<id>.identity` and `<id>.json` (`checkout`, `opened`, `last_check`) with
  `owner_only::write_owner_only` in a dir made by `create_owner_only_dir`; `identity` reads it
  back with `age::pq::Identity::from_str`; `<id>` is the first 32 hex digits of the SHA-256 of
  the canonical checkout path.
- `crates/ralphy-daemon/src/vault/access.rs` (new): `VaultCaller::{Operator, Bearer}`
  (`VaultCaller::of(Actor)`) and the one function `refusal(verb, caller, secret_ok)`, which
  returns `DaemonFailure::VaultOperatorOnly` or `VaultPasswordInClear`. A bearer reaches no vault verb of this slice;
  `vault.create` and `vault.open` also need `request_may_carry_a_secret`.
- `crates/ralphy-daemon/src/vault/verbs.rs` (new): `VaultVerb::{State, Create, Open,
  Attributes}`, `VaultVerb::of` (a table of the four registry verbs), `Refusal` (an alias of
  `ralphy_wording::Failure`), and `run`, the dispatcher, which replies a failure through
  `wording::failure_reply`.
- `crates/ralphy-daemon/src/vault/verbs/open.rs` (new): `state` (`none` / `closed` / `open`,
  `gitattributes`, and `entries` when open), `create` (password and `confirm`, 15 characters,
  refuses an existing vault, keeps the identity: the new vault is open), `open` (wrong password
  → `vault-wrong-password`), `attributes` (appends `.ralphy.vault binary`
  once). Files are written by temp file and rename.
- `crates/ralphy-daemon/src/vault/locate.rs` (new): `checkout_root(registry_path, slug,
  payload)`: the registered folder, or the named agent worktree confined under it.
- `crates/ralphy-daemon/src/vault.rs`: the new `mod` lines, re-exports, `FILE_NAME`.
- `crates/ralphy-daemon/src/dispatch/verb.rs`: `Verb::{VaultState, VaultCreate, VaultOpen,
  VaultAttributes}`, `vault.*` in `from_query` and `ALL`; `vault.state` is Observe, the other
  three Native (parent ruling).
- `crates/ralphy-daemon/src/wording.rs`: thirteen `DaemonFailure::Vault*` variants (codes
  `vault-operator-only`, `vault-password-in-clear`, `vault-on-a-peer`, `vault-bad-options`,
  `vault-checkout-not-found`, `vault-passwords-differ`, `vault-password-too-short`,
  `vault-exists`, `vault-missing`, `vault-wrong-password`, `vault-unreadable`,
  `vault-step-failed`, `vault-unavailable`) and `failure_reply(&Failure)`, the one builder of a
  catalog error reply (`{status, message, failure}`), moved out of `oneshot/failure.rs`.
- `assets/wording/daemon.json`: the thirteen entries (the plan's path
  `crates/ralphy-daemon/assets/wording/daemon.json` does not exist; the catalog is at the repo
  root, which `wording.rs` includes).
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the four rows in `verb_effect_classes`; the
  verb count 56 → 60 (two places).
- `crates/ralphy-daemon/src/routes/ws_command.rs`: `mod vault_verbs;` and, in `answer_one`,
  the vault answer right after `who.record` and before host, registry and peer routing.
- `crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs` (new): `answer`: the access rule
  with `VaultCaller::of(who.actor)` and `ctx.secret_ok`, then `fleet::route`: a peer's repo gets
  the failure `vault-on-a-peer` and nothing is sent to the peer; a local one runs `vault::run` off the runtime (`blocking_read`).
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` (new): C2.1–C2.6 and C2.10. Each of
  those tests also compares the real reply with its shared fixture (`assert_shared`, through
  `include_str!`), so a fixture holds only a reply the daemon sends.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state.json`, `vault.state--none.json`,
  `vault.create.json`, `vault.open.json`, `vault.open--wrong-password.json`,
  `vault.attributes.json` (new): the shared replies of the four verbs (parent ruling).
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` (new): calls `fixture("<name>")`
  on each and asserts the fields the ADE reads (`status`, `state`, `entries`, `gitattributes`,
  `failure.code`, `message`); `ui-tests/index.mjs` imports it.
- `crates/ralphy-daemon/src/tests/vault_access.rs` (new): C2.7, C2.8, C2.9, C2.11 through
  `POST /api/command` on a router over a temp store.
- `crates/ralphy-daemon/src/tests.rs`: `mod vault_access;`.

## Gate results

See the verify script stamp (`gate --fast`, then the `ralphy-daemon` suite).

## Acceptance criteria audit

- C2.1–C2.11: the eleven named tests pass (run alone with their filters, 11/11).
- C2.12: no `Command::new("git")` under `crates/ralphy-daemon/src/vault/`.
- Order of operations 3: the audit line of a vault verb comes from `audit_layer::verb_event`,
  which keeps the verb and the repo only; the vault code logs paths and error kinds, never the
  payload. C2.11 reads the audit file for the password.

## Deviations from plan

Consequences outside the file list:

- `crates/ralphy-daemon/src/lib.rs`: the `#[cfg_attr(not(test), expect(dead_code, ...))]` on
  `mod vault;` is removed: the verbs call the vault code now (the brief names this).
- `crates/ralphy-daemon/src/vault/format.rs`: `write_body` and `change_password` have no caller
  in this slice, so each gets its own `#[cfg_attr(not(test), expect(dead_code, ...))]`; the
  module-wide one is gone.
- `crates/ralphy-daemon/src/dispatch/argv.rs`: the four new verbs join the exhaustive refusal
  arm of `spawn_argv` (the compiler lists the site).
- `crates/ralphy-daemon/src/vault/tests.rs`: `mod keystore;`, so the listed test file
  `vault/tests/keystore.rs` is compiled.
- `assets/wording/daemon.json`: the catalog entries of the vault failures. The plan names
  `crates/ralphy-daemon/assets/wording/daemon.json`, which does not exist; `wording.rs`
  includes the catalog from the repo root.
- `crates/ralphy-daemon/src/routes/ws_command/oneshot/failure.rs`: `failed_reply` calls
  `wording::failure_reply`; the reply builder moved, its output is the same. One builder for one
  reply shape keeps the free-text ratchet at 180.
- `crates/ralphy-daemon/src/routes/audit_layer.rs`: `command_event` records a Native verb when
  it is a vault verb. Native verbs were not recorded; without this arm the ruling would drop
  the audit line of `vault.create`, `vault.open` and `vault.attributes` and turn C2.11 red.

- `crates/xtask/tests/ui_contract/reply_fields.rs`: four rows in `FLAT_REPLIES` (`vault.*` →
  `vault/verbs/open.rs`). The vault replies are flat, as `project.add`; without the rows
  `every_ok_fixture_carries_its_json_in_the_field_the_daemon_uses` panics ("the daemon names
  no reply field for Verb::VaultAttributes"). A list row, not a baseline: each key of each ok
  fixture is still checked against the source that writes it.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json`: a variant fixture the
  ruling allows (`<verb>--<variant>.json`): the reply for a checkout without a vault, which
  stage 3 folds; pinned by `attributes_appends_the_binary_line_once`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.open--wrong-password.json`: a variant fixture
  the ruling allows: the catalog failure of a wrong password, which stage 3 shows; pinned by
  `a_wrong_password_fails_with_a_clear_message`.

Other:

- `routes/ws_command.rs` has 472 lines, one more than the plan's estimate of 471 (the `mod`
  line and a three-line `if let`); the cap is 500.
- The tests were written right after the code, not before it; each one was then seen red under
  its own mutation (the `red:` lines of the commit).

## Decisions

- A Native vault verb writes its audit line: `command_event` has the arm
  `EffectClass::Native if VaultVerb::of(verb).is_some()`. Rejected: write the line from
  `vault_verbs.rs` — a second place that decides what is recorded, next to `command_event`.
  `vault.state` is Observe, so every Native vault verb changes state.

- `vault.create` keeps the new identity in the key store, so a new vault is open at once. The
  person who made it just typed the password; asking for it again at once would add a step and
  no protection. Stage 3's browser check (create, restart, the vault shows open) needs this.
- The caller comes from the audit layer's `Actor` (`Authorization` header present → `Bearer`),
  which both `POST /api/command` and the page socket already carry in `SocketAudit`; no new
  field in `CommandCtx`. `Actor::Unknown` (no header, no device cookie) is the operator: it is
  a request with no `Authorization` header that passed the guard.
- The vault file and `.gitattributes` are written by a sibling temp file and a rename, not
  owner-only: they are files of the operator's working tree.

## STOP and ruling

The first run of `gate --fast` on this commit failed its `ratchets` step:
`failure_cli_text_verbs_match_the_baseline` (30 vs 27, the three Mutate vault verbs) and
`failure_free_text_matches_the_baseline` (183 vs 180, three `"message"`/`"reason"` keys). The
parent ruled (2026-12-10): the three state-changing vault verbs are `EffectClass::Native`, and
every vault refusal is a `DaemonFailure` with a catalog entry, replied as a catalog failure. The
baselines do not change. The stage commit was amended with that change.

- The tests C2.2, C2.6, C2.7, C2.8 and C2.9 now read `failure.code` and `failure.text.cause`
  instead of a free `message`. The cause is lowercase with no final period, as every catalog
  cause; the ADE shows it as a sentence (`WBFail.cause`), so the operator still reads
  "The password does not open this vault." and the other words unchanged.
- The helper in `vault_verbs.rs` is `vault_failure`, not `refused`: the free-text ratchet
  counts every `refused(` call.

### Second STOP and ruling

The next `gate --fast` failed only on `xtask::ui_contract
shared_replies::message_types_without_a_shared_reply_match_the_baseline`: 82 vs 78, for
`vault.state`, `vault.create`, `vault.open` and `vault.attributes`. The parent ruled
(2026-12-10, option a): add the shared reply fixtures of the four verbs and a UI test that
reads each with `fixture("<name>")`, imported from `ui-tests/index.mjs`; no baseline rises.
The stage commit was amended with them. Before the verify run, the whole xtask suite ran once
with `--no-fail-fast`: it showed one more failure,
`reply_fields::every_ok_fixture_carries_its_json_in_the_field_the_daemon_uses`, fixed by the `FLAT_REPLIES` rows (Deviations); then 297/297 passed. The two `--variant` fixtures
(`vault.state--none`, `vault.open--wrong-password`) give stage 3 the empty state and a failure
reply to fold.

## Surprises / notes

- `/api/peer/command` (a peer's relay, a bearer) does not answer vault verbs: a vault verb there
  falls into `observe` (`refused`) or `mutate_argv` (`invalid options`), so nothing runs.
  `ws_command` answers vault verbs before any relay, so a peer never receives one from this
  daemon. A clear refusal there is not in this slice's file list.
- `vault.state` replies `{status, state, gitattributes}` and, when open, `entries` (paths);
  `vault.open` replies `{status, state: "open", entries}`; errors are `{status: "error",
  message, failure}` with a `daemon` domain failure.
