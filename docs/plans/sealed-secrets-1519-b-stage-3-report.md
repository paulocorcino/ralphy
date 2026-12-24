# Stage 3 — The first sealing at daemon start — Post-stage report

**Backlog items:** #1521
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-b.md

## Files changed
All paths are under `crates/ralphy-daemon/`.
- `src/sealed/first.rs` (new): `run`, the resumable first sealing; `FirstSealing`, what it left; `Step`,
  the two one-time steps.
- `src/sealed/record.rs`: reads and writes `done` and `pending`; `with_sealed`, `with_done`, `write`.
- `src/sealed/secret.rs`: `ONE_PER_STORE` and `vault_identities`, the list that the first sealing walks.
- `src/sealed/blob.rs`: `can_be_plain`. A file that is not text, or that ends inside the start of a
  sealed file, is `Reason::Damaged` and never a plain value.
- `src/sealed/store_key.rs`: `make` opens the key file in memory before it writes it.
- `src/sealed/mechanism.rs`: a mechanism for tests only that protects and does not open.
- `src/sealed.rs`: the entry point `first_sealing(store)`; `open_or_make_store_key` for a caller that
  holds the lock.
- `src/serve.rs`: `seal_then_read_token` runs the first sealing before `token_at_boot`, and logs what
  it left. The commit before this one moved the stop of the daemon to `src/serve/stop.rs`.
- `src/telegram_state/legacy.rs`: `delete_legacy_config`, which copies first and then deletes, only for
  the operator's own store.
- `src/vault/relay.rs`: `end_every_checkout`.
- Tests: `src/sealed/first/tests.rs` (new), `src/sealed/tests.rs`, `tests/first_sealing.rs` (new).

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-b-verify-stage-3.py`.

## Acceptance criteria audit
The six proofs ran red first, against a `first_sealing` that made the store key and did nothing else.
Then each new test was seen red under one mutation; the mutations are in the commit body.
- C3.1 `every_secret_is_sealed_with_its_value` (`src/sealed/first/tests.rs`)
- C3.2 `a_stop_after_any_step_is_resumed` (same file): the run is cut after each of its 23 writes
- C3.3 `a_plain_file_is_refused_after_sealing` (same file), also after the next start
- C3.4 `the_old_telegram_config_is_deleted` (same file); a scratch store leaves the file
- C3.5 `the_issued_grants_end_once` (same file), also for a checkout whose folder is away
- C3.6 `the_session_survives_the_first_sealing` (`tests/first_sealing.rs`): a daemon on port 0, stopped
  through its route and started a second time
- Extra: a damaged sealed file is never sealed again; a store key that does not open changes nothing; a
  second daemon finds the work done; a sealed file is not written again; a mechanism that does not open
  is not chosen.

## Decisions
- **Words of the one-time steps in `sealing.json`:** `old-telegram-config` and `issued-grants`, in
  `done`. Rejected: no word for a step that has nothing to do on this store, because a later start could
  not tell it from a step that failed.
- **A kind with no file is recorded as sealed too.** Rejected: only the kinds that have a file, because a
  plain file put there later would be accepted and sealed, which ADR-0109 D6 forbids.
- **A failure stops only its own kind.** The other kinds are sealed and the steps run; the next start
  tries the kind again.
- **`pending` is written empty.** The plan of phase F reads a missing mark as pending.

## Deviations from plan
- `crates/ralphy-daemon/src/vault.rs`: the re-export of `end_every_checkout`; `relay` is private to
  `vault`.
- Ruling 5: stage 1 already proved each mechanism in memory (`protect_and_check`). This stage adds the
  test for it, and the same proof for the whole key file.
- The grants files are listed, not the checkouts: `end_checkout` resolves the folder of the checkout, so
  it would fail for one on a disk that is away, and its grants would hold again when the disk is back.

## Surprises / notes
- For stage 4: `first_sealing` returns `FirstSealing { level, closed, undone }`, and `seal_store` in
  `serve.rs` only logs it. Nothing keeps it in memory yet. `closed` names only the kinds that this run
  tried: a sealed file of a kind that is recorded already is not opened at start.
- For phase C: the run holds `StoreLock` to its end, and the lock is not reentrant. A step from the
  composition root that calls `seal_owner_only` on the same store waits forever; it needs the lock given
  to it, or to run after the lock is dropped.
- For phase C: `serve.rs::telegram_config` still copies the old Telegram config when the step failed.
- `serve` was at the limit of 100 lines, so the sealing and the first read of the token are one function.
- Noticed, not touched: a process killed inside `write_owner_only` leaves `<file>.tmp-<pid>-<n>`, and one
  from an older version can hold a secret in clear. No step looks for these files (`owner_only.rs`).
