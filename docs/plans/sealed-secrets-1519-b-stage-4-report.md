# Stage 4 — The protection level and a secret that does not open are shown — Post-stage report

**Backlog items:** #1521
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-b.md

## Files changed
Three commits come before the stage commit, each a split that changes no behavior:
`refactor(daemon): split wb-api.ts by the repo rows` (new `wb-api-repos.d.ts`, re-exported from
`wb-api.ts`), the rename that made it a declaration file, and
`refactor(cli): split doctor.rs by the Telegram lines` (new `doctor/telegram.rs`).

The stage commit. Paths under `crates/ralphy-daemon/` unless said:
- `src/sealed/kept.rs` (new): `KEPT`, the level that the daemon read and the secrets that do not
  open, store by store, in memory. `Closed` holds the secret, the reason and the time, never bytes.
  Its `text()` says the secret, the reason and the one action. Tests: `src/sealed/kept/tests.rs`.
- `src/sealed/level.rs` (new): `ProtectionLevel::words`, `detail`, `wire`. The words are those of
  ADR-0109 D7.
- `src/sealed/secret.rs`: `every_in(store)`, the secrets a store can hold; `replacement()`, the one
  action for each secret.
- `src/sealed.rs`: `open_sealed_at` notes each failure and each good open in `KEPT`;
  `seal_owner_only_at` notes a repair; `open_text` notes a value that does not read;
  `keep_standing(store, &FirstSealing)` keeps the level and `closed` of the first sealing, then opens
  each secret once.
- `src/serve.rs`: `seal_store` calls `keep_standing` before it logs.
- `src/attention.rs`: kind `SecretClosed` (not dismissable), `RunsRead.sealed`, one more `chain` in
  `list`. `src/attention/tick.rs` fills `runs.sealed` from `KEPT`.
- `src/attention/sealed.rs` (new): the request, id `secret:<key>`. Tests: `attention/sealed/tests.rs`,
  with the golden reply `ui-tests/fixtures/api-attention--secret-closed.json`.
- `src/attention/telegram.rs`: the two exhaustive arms for the new kind (no Telegram message).
- `src/routes/api_security/store.rs`: `GET /api/security/state` gets `protection_level` and
  `secrets_closed`. Test: `src/tests/security_store.rs`.
- `assets/ui/wb-attention-kinds.ts`: kind `secret-closed`, text "A secret does not open", action
  `none`, no dot.
- `assets/ui/wb-api.ts`: the two reply fields in `GET /api/security/state`.
- `assets/ui/wb-settings-dialog.ts` and `.part.html`: member `protectionLine`, read when the dialog
  opens; one row in the Daemon section, hidden unless the level is Owner-only.
- `ui-tests/wb-settings-dialog.test.mjs` (C4.3) and `ui-tests/wb-attention-machine.test.mjs`.
- `crates/ralphy-cli/src/doctor/sealing.rs` (new, tests in `doctor/sealing/tests.rs`): the level line
  and one line for each secret that does not open. `doctor.rs`: `Tool::Sealing`,
  `MachineFacts.sealing`. `doctor/probe.rs`: runs the new probe.
- `crates/ralphy-cli/src/uninstall/tests.rs`: C4.4.
- `llms.txt`, `crates/ralphy-cli/src/cli.rs` (help of `doctor`), `docs/DESIGN-SYSTEM.md`,
  `docs/ARCHITECTURE.md` (the three `(planned)` marks), `changelog.d/1521.md`.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-b-verify-stage-4.py`. Run by hand before the
commit: `cargo fmt --all --check`, clippy of both crates with `-D warnings`, `oversized`,
`complexity`, `lint-added`, `changelog --check`, `typos`, `tsc`, `oxlint`, `oxfmt`, and the
`xtask` suite (305 passed).

## Acceptance criteria audit
- C4.1 `a_secret_that_does_not_open_asks_once` (`src/attention/sealed/tests.rs`): three failed
  opens are one request, not dismissable, with the secret, the reason and the action.
- C4.2 `doctor_names_the_level_and_the_closed_secret` (`doctor/sealing/tests.rs`).
- C4.3 `the protection line shows only when nothing protects` (`wb-settings-dialog.test.mjs`).
- C4.4 `purge_removes_the_key_and_the_sealed_files` (`uninstall/tests.rs`), with a real store key
  and a real sealed file.
- Extra: a repaired secret ends its request; the start lists each secret that does not open; each
  level has its words; a store with no store key and an unreadable one are said; the reply of the
  state names the level and the failures.

## Deviations from plan
Files outside the list, each a consequence:
- `crates/ralphy-daemon/src/routes/api_security/store.rs`: the plan lists `routes/api_daemon.rs`
  for "the reply", but the only route that the page and doctor read for the store is
  `GET /api/security/state`. A new route would raise the unshared-reply baseline of the UI contract
  ratchet, so the two fields go in this reply. `api_daemon.rs` is not changed.
- `crates/ralphy-daemon/src/serve.rs`: `seal_store` calls `keep_standing` (ruling 4), the one call
  site of the new function.
- `crates/ralphy-daemon/src/tests/security_store.rs`: the test of the state reply.
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--secret-closed.json`: the golden reply of
  the new kind, which the UI contract ratchet asks for.
- `crates/ralphy-cli/src/cli.rs`: the `--help` text of `doctor`.
- `crates/ralphy-cli/src/cli/examples/start.rs`: the example of `doctor` is here, not in
  `examples/machine.rs` as the plan says.
- `crates/ralphy-cli/src/doctor/probe.rs`: it runs the new probe, and `running_daemon_port` is
  visible to the new file.
- `crates/ralphy-cli/src/doctor/tests.rs`: `all_found` has `..MachineFacts::default()` for the new
  field.
- The split of `wb-api.ts` made a third commit: a module with only types was embedded with no
  import at run time, so `wb-api-repos.ts` became the declaration file `wb-api-repos.d.ts`
  (`refactor(daemon): the repo row types are a declaration file`).

## Decisions
- **`unusable` of the state keeps the texts of the loaders.** Ruling 5 asks for one fact. Each
  loader reads through `open_sealed_at`, which also notes the failure in `KEPT`, so `unusable` and
  `secrets_closed` come from the same open. Rejected: rewriting `unusable` from `KEPT`, because the
  stage 2 test `a_factor_that_does_not_open_is_set_and_named` pins its exact texts.
- **`KEPT` is keyed by store.** A test with its own temporary store never shows in another, and
  nothing reads a store that it did not ask for. Rejected: one global list, which would put the
  failures of other tests into the attention list of a test process.
- **The store key that does not open is one entry** (`secret:store-key`), kept until the next start.
- **A later failure or repair** is noted by `open_sealed_at` and `seal_owner_only_at`, so the list
  changes when a secret fails or is replaced with no restart.
- Old Ralphy: an older main daemon that reads the list of a peer with the new kind marks that peer
  as not answering, as for each kind added before. `PEER_PROTOCOL_VERSION` stays 7.

## Surprises / notes
- The ratchets that count message types and fixtures did not move: the new fields are in a reply
  that already existed, and the new kind has its golden file.
- `serve.rs` and `owner_only.rs` did not grow beyond their limits.
- Noticed, not touched: `attention-name` of a row with no repo and no console shows an empty name
  (`nameOf` in `wb-attention.ts` reads `request.repo`, not `request.name`); the machine rows have
  the same blank name.
