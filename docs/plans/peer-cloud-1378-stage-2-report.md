# Stage 2 — The main daemon sends for the peers whose cloud claim it holds — Post-stage report

**Backlog items:** #1379, #1380
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** peer-cloud-1378.md

## Files changed
- `crates/ralphy-daemon/src/telegram_state.rs` — split first (commit `refactor(daemon): split
  telegram_state.rs by the claim of a main daemon`): the claim moved out; it re-exports
  `SharedClaim` and `holder_at`, the two names its callers use (`Claim` and `CLAIM_HOLDS` had
  no caller through this path, and an unused re-export fails clippy).
- `crates/ralphy-daemon/src/main_claim.rs` — new (split): `Claim`, `SharedClaim`,
  `CLAIM_HOLDS`, `holder_at`; then `Claim::try_take(main, at) -> Result<(), String>`.
- `crates/ralphy-daemon/src/main_claim/tests.rs` — new: C2.10.
- `crates/ralphy-daemon/src/lib.rs` — `mod main_claim`.
- `crates/ralphy-daemon/src/routes/shared.rs` — `cloud_claim: SharedClaim`.
- `crates/ralphy-daemon/src/routes.rs` — `cloud_claim` in the shared state; `router_with_pushes`
  now calls `build_router`, which also returns the claim; `#[cfg(test)] router_with_cloud_claim`
  gives a test the peer's claim, to age it.
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` — `POST /api/cloud-storage/main` with
  `CLAIM_BODY_MAX_BYTES` (256); `spawn_cloud_sender` when the build has a provider and the
  daemon an identity.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` — `claim_route` (machine
  bearer 403, bad or own id 400, own connection 409 `{"reason":"own-connection"}`, another
  holder 409 `{"held_by"}`, else 200 `{"held_by"}`); `MainSide::holds`; the bytes route takes
  `main` in the query and the result route `main` in the body, 409 to a main that does not hold
  the claim; the vault list carries `main`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/claim_tests.rs` — new: C2.9,
  C2.11–C2.15.
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` — `VaultList::main` (serde default);
  `PeerVault`, `NotTheVault`, `send_for_peer` (decodes the base64, checks the vault id in the
  header, sends with `Label::new(folder, remote, peer host)` and the peer's `last_version` as
  parent through `send_bytes`, returns the `SendResult` to post) and `outcome_of`.
- `crates/ralphy-daemon/src/vault.rs` — re-exports `send_for_peer`, `PeerVault`, `VaultBytes`,
  `VaultList`, `SEND_DELAY` and `VAULT_LIMIT`.
- `crates/ralphy-daemon/src/peer.rs` — `pub(crate) mod cloud_sender`.
- `crates/ralphy-daemon/src/peer/client.rs` — `send` takes `Bounds` (timeout and body cap);
  `get_vault` reads up to `vault_body_cap()` (the vault limit in base64 + 64 KiB) in 30 s;
  `MAX_PEER_BODY` is unchanged.
- `crates/ralphy-daemon/src/peer/cloud_sender.rs` — new: `VAULT_LIST_EVERY`, `Timing`,
  `CloudSender`, `run`; `Sends` (claim round, list reads, one `PeerWatcher` of the shared
  `PeerPollers`, a stamp per vault, a timer per vault, one send at a time); `send_one`,
  `read_list`, `read_bytes`, `post_result`.
- `crates/ralphy-daemon/src/peer/cloud_sender/claim.rs` — new: `EVERY`, `Claimed {Taken,
  OldPeer, Refused}`, `claim_round` (no claim unless this daemon sends by itself).
- `crates/ralphy-daemon/src/peer/cloud_sender/tests.rs` — new: the harness (peer router on
  `127.0.0.1:0`, sender with `InMemory`, 50 ms delay, 100 ms list and claim periods) and
  C2.1–C2.7.
- `crates/ralphy-daemon/src/peer/cloud_sender/claim_tests.rs` — new: C2.17–C2.19.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main.json` — new fixture.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` — regenerated
  with `main`.
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` — reads `main` and the new
  fixture (C2.16).

## Gate results
- `cargo fmt -p ralphy-daemon`: applied.
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (no function over 10, no
  exception).
- `cargo run -q -p xtask -- oversized --check`: pass. Before the commit it did not see the new
  (untracked) files; the first verify run failed it on three log lines of `cloud_sender.rs` over
  100 characters, which rustfmt does not wrap inside a macro. They are wrapped by hand.
- `cargo nextest run -p xtask --locked`: 298 passed (after the `#[expect]` on the vault body
  cap was replaced by a function: `lint_expects_do_not_grow` counted it).
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 1967 passed, 2 skipped. C2.2 passed
  only on a retry in that run (two versions: under load the 10 ms between its two writes grew
  past the 50 ms delay). The test now waits with `std::thread::sleep`, which blocks its
  current-thread runtime and so the sender too; five runs of the sender and route tests after
  the fix: all passed.
- `node --test crates/ralphy-daemon/ui-tests`: 2060 passed, 0 failed.

## Acceptance criteria audit
- [x] C2.1 — `a_vault_write_in_a_peer_checkout_nudges_its_root`: passed; seen red alone. The
  trigger of the ADR holds: a new `.ralphy.vault` nudges rel `""` within 2 s.
- [x] C2.2 — `a_peer_vault_change_sends_one_version_labeled_with_the_peer_host`: passed; seen
  red alone
- [x] C2.3 — `another_file_change_in_a_peer_checkout_sends_nothing`: passed; seen red, with
  C2.2 and C2.17 (see Surprises)
- [x] C2.4 — `a_peer_with_its_switch_off_gets_no_send`: passed; seen red alone
- [x] C2.5 — `a_peer_with_its_own_connection_is_not_watched`: passed; seen red alone
- [x] C2.6 — `the_sent_version_is_recorded_on_the_peer_and_is_the_next_parent`: passed; seen
  red alone
- [x] C2.7 — `a_full_quota_is_recorded_on_the_peer_as_a_local_send_records_it`: passed; seen
  red alone
- [x] C2.8 — `VAULT_LIST_EVERY: Duration = Duration::from_mins(5)` in `cloud_sender.rs`
- [x] C2.9 — `the_peer_takes_one_cloud_claim_at_a_time`: passed; seen red alone
- [x] C2.10 — `a_claim_that_was_not_renewed_ends_after_three_minutes`: passed; seen red alone
- [x] C2.11 — `a_peer_with_its_own_connection_refuses_the_cloud_claim`: passed; seen red alone
- [x] C2.12 — `a_cloud_claim_with_a_bad_id_is_refused`: passed; seen red alone
- [x] C2.13 — `a_page_cannot_claim_a_peer_for_cloud_sends`: passed; seen red alone
- [x] C2.14 — `the_vault_bytes_go_only_to_the_holder_of_the_claim`: passed; seen red alone
- [x] C2.15 — `the_vault_list_names_the_holder_of_the_claim`: passed; seen red alone
- [x] C2.16 — `the reply of a cloud claim keeps its fields` (UI suite): passed; seen red alone
  (fixture without `held_by`)
- [x] C2.17 — `only_the_main_that_holds_the_claim_sends`: passed; seen red, with C2.9 (see
  Surprises)
- [x] C2.18 — `another_main_sends_after_the_claim_ends`: passed; seen red alone
- [x] C2.19 — `an_older_peer_that_answers_404_gets_no_send`: passed; seen red alone

## Deviations from plan
- `crates/ralphy-daemon/src/vault/cloud.rs` — its re-export line of `for_main` names the new
  items (`send_for_peer`, `PeerVault`, `VaultBytes`, `VaultList`); no other change.
- `crates/ralphy-daemon/src/routes/api_telegram.rs` — `main_id_is_valid` is `pub(crate)`: the
  cloud claim uses the same rule for "the id of a daemon".
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/tests.rs` — the test module of a
  listed file: its helpers are `pub(super)` for `claim_tests.rs`, `peer_router_with` takes a
  storage provider, the bytes and result requests carry `main` and claim first, and the shapes
  test pins the claim reply (`api-cloud-storage-main`) and the list with `main`.
- `vault.rs` re-exports `send_for_peer` and `PeerVault`, not `send_bytes` and `Label`:
  `send_bytes` takes a `VaultId`, which is private to `vault`; `send_for_peer` reads the id from
  the bytes' header and checks it against the id the peer named. `version.rs` is not touched.
- C2.4 and C2.5 also step a `Sends` by hand and assert that the peer is not watched: the peer
  refuses the bytes as well (403, 409), so a send-count alone could not see the sender's own
  rule go wrong.

## Decisions
- **A main daemon claims its peers only while `sends_by_itself` is true** (connected, or a
  failed `status`): the same rule as the peer's `own_connection`. Rejected: `Connected` only —
  two rules for one fact.
- **The holder check comes before the switch on the bytes route**: a main daemon that does
  not hold the claim gets 409 and learns nothing about the switch.
- **A list read compares stamps too, not only a nudge**: a change the watcher missed (a poll
  in flight, a peer that was down) is sent at the next list read. The stamp is set to the hash
  the send read, so a later read of the same bytes does not send them again.
- **`main` is required** on the bytes query and the result body: both routes are new in this
  pull request, so no main daemon sends without it.

## Surprises / notes
- C2.3 has no mutation that only it catches: every "a nudge with no change sends" mutation also
  fails C2.2 and C2.17, which count versions and see the peer's later nudges. C2.17 is guarded
  twice (the sender watches only after `Taken`, and the peer gives bytes only to the holder), so
  its one-point mutation is the claim route taking over a held claim (`take` for `try_take`),
  which C2.9 also catches.
- `cloud_sender.rs` is 467 lines: Stage 3 adds to it, so it splits first (the HTTP calls
  `read_list`, `read_bytes`, `send_one`, `post_result` are one responsibility).
- The peer's tree poll reaches the peer after about 0.5 s; C2.1 waits 0.8 s before the write.

## Noticed, not touched
- `crates/ralphy-daemon/src/attention/telegram.rs:15` and
  `crates/ralphy-daemon/src/peer/telegram_claim.rs:20` name `telegram_state::Claim` /
  `telegram_state::CLAIM_HOLDS` in comments; the items now live in `main_claim`.
