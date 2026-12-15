# Stage 3 — A pending change on the peer: pending since, the request after 24 h, and its send — Post-stage report

**Backlog items:** #1382
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** peer-cloud-1378.md

## Files changed
- `crates/ralphy-daemon/src/peer/cloud_sender.rs` — split first (commit `refactor(daemon): split
  peer/cloud_sender.rs by its calls to a peer`, 468 → 343 lines). Then: `Sends::read` calls
  `start_waiting` (line ~231), which starts the delay of each listed vault whose
  `pending_since` is set and that has no timer; `waiting(id, list)` (line ~348) names them;
  the module doc says a waiting change is sent; `mod pending_tests`.
- `crates/ralphy-daemon/src/peer/cloud_sender/pending_tests.rs` — new: C3.7, C3.8.
- `crates/ralphy-daemon/src/vault/cloud/state.rs` — `VaultSpace::pending_since` (serde default,
  skipped when absent; line 42); `VaultSpace::pending` carries it, `picked` has none;
  `record_sent` (line 133) keeps an earlier `pending_since` unless the hash it records is the
  vault file's hash now (`file_hash`, line 158).
- `crates/ralphy-daemon/src/vault/cloud/pending.rs` — new: `PENDING_ALERT_AFTER` (line 20),
  `keep` (line 25: sets `pending_since` while the switch is on, the vault is not excluded and
  its hash is not `sent_hash`; an earlier value stays; the state becomes `pending`),
  `waiting_too_long` (line 58: `Problem::NoSender` for each registered vault checkout whose
  wait is at least 24 h, while the switch is on and the vault is not excluded).
- `crates/ralphy-daemon/src/vault/cloud/pending/tests.rs` — new: C3.1–C3.5, C3.9.
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` — `Scheduler::fire(checkout, now)` (line
  99): with no connection of its own the daemon sends nothing and calls `pending::keep`.
- `crates/ralphy-daemon/src/vault/cloud.rs` — `mod pending`; `Problem::NoSender` (line 30);
  `send_problems(store, registry_path)` (line 50) adds `pending::waiting_too_long`;
  `pending_since` in the `cloud` object of `vault.state` (line 229).
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` — `ListedVault::pending_since` (serde
  default, line 68); `VaultCheckout` and `vault_checkouts` are `pub(super)` for `pending.rs`;
  `outcome_of` matches `Problem::NoSender`.
- `crates/ralphy-daemon/src/attention.rs` — `Kind::CloudNoSender` (line 63), not dismissable.
- `crates/ralphy-daemon/src/attention/cloud.rs` — `NO_SENDER_TEXT`; `Problem::NoSender` →
  `Kind::CloudNoSender`, id `cloud-no-sender:<vault id>`.
- `crates/ralphy-daemon/src/attention/telegram.rs` — the new kind in its two matches: no
  message.
- `crates/ralphy-daemon/src/attention/tick.rs` — `send_problems(store_dir, registry_path)`;
  the count stays 470.
- `crates/ralphy-daemon/src/vault/cloud/tests.rs`, `vault/cloud/history/tests.rs` — the call of
  `send_problems` gains a store and a registry that do not exist (one line each; 489 stays).
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` — regenerated
  (`UPDATE_GOLDEN=1`): `"pending_since": null`.
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` — `pending_since` in
  `VAULT_FIELDS`, null or a string.

## Gate results
- `cargo fmt -p ralphy-daemon`: applied.
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass. `Sends::read` reached 9 with
  the new loop; the loop moved to `start_waiting`, and `read` left the 7–10 list.
- `cargo run -q -p xtask -- oversized --check` (after `git add`): pass.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 1975 passed, 2 skipped, no retry.
- `cargo nextest run -p xtask --locked`: 298 passed.
- `node --test crates/ralphy-daemon/ui-tests`: 2060 passed, 0 failed.

## Acceptance criteria audit
- [x] C3.1 — `a_change_with_no_connection_keeps_pending_since`: passed; red alone (`keep`
  ignores an earlier `pending_since`).
- [x] C3.2 — `a_change_pending_for_a_day_raises_a_request`: passed; red alone
  (`PENDING_ALERT_AFTER` 25 h).
- [x] C3.3 — `a_change_pending_under_a_day_raises_none`: passed; red alone
  (`PENDING_ALERT_AFTER` 23 h).
- [x] C3.4 — `a_result_for_an_older_hash_keeps_the_change_pending`: passed; red alone
  (`record_sent` always clears).
- [x] C3.5 — `a_recorded_send_clears_the_pending_change_and_its_request`: passed; red with
  C3.8 (see Surprises).
- [x] C3.6 — `PENDING_ALERT_AFTER: Duration = Duration::from_hours(24)` in `pending.rs`.
- [x] C3.7 — `a_vault_created_on_a_peer_after_start_is_sent`: passed; red alone (`watch_list`
  adds no new folder).
- [x] C3.8 — `a_main_that_comes_back_sends_the_pending_change`: passed; red alone (no
  `start_waiting`).
- [x] C3.9 — `an_install_clears_the_pending_change`: passed; red alone (`install.rs` records
  with an empty checkout).

## Deviations from plan
- `crates/ralphy-daemon/src/peer/cloud_sender/calls.rs` — new, in the split commit before the
  stage commit (parent ruling): `read_list`, `read_bytes`, `send_one`, `post_result`, the three
  route paths and `ResultPost` moved there unchanged.
- `crates/ralphy-daemon/src/vault/cloud/schedule/tests.rs` — the test module of a listed file:
  `a_daemon_with_no_connection_sends_nothing_after_a_change` asserted that the state file stays
  empty; the plan's own fact says "records nothing (Stage 3 adds `pending_since` there)". The
  test still asserts that nothing is sent, and now that the one record has no `sent_at` and
  has `pending_since`.
- `crates/ralphy-daemon/src/vault/cloud/for_main/tests.rs` — a third caller of `send_problems`
  (the symbol grep found it): it passes its store and registry.
- `crates/ralphy-daemon/src/vault/cloud/version/tests.rs` — a fourth caller of `send_problems`:
  it passes its store and a registry path.
- `send_problems` takes `(store, registry_path)`, not `(store)`: see Decisions.
- `attention/tick.rs` changes four lines, not one: `store_dir` is
  `registry_path.parent().unwrap_or(registry_path)`, so the call of `send_problems` and the
  vault checks use one store path; before, the vault checks were skipped for a registry path
  with no parent, which a daemon never has. The count stays 470.

## Decisions
- **The checkout of a `cloud-no-sender` request is found through the registry**:
  `send_problems(store, registry_path)` reads the waiting vault ids from the state file and
  finds their checkouts with `for_main::vault_checkouts` (the same scan as the vault list), so
  the request survives a restart and names its checkout. The scan runs only when a vault
  waited 24 h. Rejected: a checkout path in `cloud-vaults.json` — a new persisted field the
  one-way door does not list; an in-memory map from the scheduler — a restart loses it, and the
  request must survive one; deriving `repos.toml` from the store path — a second copy of a file
  name that `registry.rs` owns.
- **A kept change sets the vault's state to `pending`** (`VaultSpace::pending(before)` with
  `pending_since`), so the vault list and `vault.state` show `pending` while the change waits;
  a recorded result sets `sent` or `failed` as before.
- **A main daemon retries a waiting change at each list read** while it has no timer for it: a
  failed or quota-full send leaves `pending_since` set, so the next read (every 5 minutes)
  starts the delay again.

## Surprises / notes
- C3.5 has no mutation only it catches: the clear of a recorded result goes through
  `record_result` → `record_sent`, which C3.8 also reaches through the peer's result route.
  Mutation `for_main.rs record_sent(store, Path::new(""), …)` fails C3.5 and C3.8; `record_sent`
  never clearing fails C3.5, C3.8 and C3.9.
- C3.7 first asserted the sender's own `watched` set; a mutation that skipped the real watch
  left it green. It now asserts `sends.watcher.holds(...)`.
- `pending::keep` is called only by the scheduler of a daemon that has a storage provider and
  no connection. A peer built with no provider never keeps a change; C3.8 writes
  `pending_since` into the peer's state file.
- A daemon that gets its own connection keeps an old `pending_since` until a send of its own
  records the file's hash; while its sends fail, it may show `cloud-send-failed` and
  `cloud-no-sender` together.

## Noticed, not touched
- `send_if_allowed` (`vault/cloud.rs`) checks `sends_by_itself` again after `Scheduler::fire`
  did: two `status()` calls per send on a connected daemon.
