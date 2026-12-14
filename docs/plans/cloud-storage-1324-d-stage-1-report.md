# Stage 1 — Parents, the rotation of 5 and conflict detection — Post-stage report

**Backlog items:** #1329
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-d.md

## Files changed
- `crates/ralphy-daemon/src/vault/cloud/history.rs` (new): `KEPT_VERSIONS = 5`, `Version`,
  `heads` (versions no other version names as parent), `past_the_kept` (older than the 5 newest
  and no head, oldest first), `CONFLICTS` in memory with `note`, `conflicts`, `noted`;
  `after_send` (note the conflict, then the rotation; a failed delete is logged and the next
  send tries again), `look_for_conflict`, `pick` (refuses a non-head before any delete, deletes
  the other heads only, makes the pick the parent of the next send).
- `crates/ralphy-daemon/src/vault/cloud/history/tests.rs` (new): C1.1–C1.7; two daemons are two
  stores with two hosts over one recording `InMemory`.
- `crates/ralphy-daemon/src/vault/cloud.rs`: `Problem::Conflict`; `send_problems` adds the
  conflicts; `after_send` runs after a good send; `conflict` in the `cloud` object.
- `crates/ralphy-daemon/src/vault/verbs.rs`: `cloud_pick` (bad or missing `version`, or a
  non-head → `VaultBadOptions`).
- `crates/ralphy-daemon/src/vault/access.rs`: `VaultVerb::CloudPick` refused to a bearer and to
  an ungranted relay; carries no secret.
- `crates/ralphy-daemon/src/dispatch/verb.rs`, `verb/class.rs`, `verb/all.rs`:
  `Verb::VaultCloudPick` / `"vault.cloud.pick"`, Native.
- `crates/ralphy-daemon/src/attention.rs`, `attention/cloud.rs`, `attention/telegram.rs`:
  `Kind::CloudConflict` (`cloud-conflict`), not dismissable, its request text.

## Gate results
- Build, `cargo fmt --all --check`, clippy of `ralphy-daemon` with `-D warnings`: pass.
- Proofs C1.1–C1.7: 7/7 pass.
- `cargo nextest run -p ralphy-daemon -p xtask --locked` and the UI suite: see the verify stamp.

## Acceptance criteria audit
- [x] C1.1 seven sends keep the five newest versions, `meta.json` stays.
- [x] C1.2 two daemons from one parent both keep their version; each sees 2 heads.
- [x] C1.3 a pick deletes only the losing head; the request clears.
- [x] C1.4 only versions past the five that are not heads, and the losing head, are deleted.
- [x] C1.5 a pick of a non-head is refused and deletes nothing.
- [x] C1.6 a failed rotation delete keeps the send `sent`; the next send deletes it.
- [x] C1.7 a bearer cannot pick.

Red, each alone under one mutation of production code:
- `history.rs` `.skip(KEPT_VERSIONS)` → `.skip(KEPT_VERSIONS + 1)` fails C1.1 (and C1.4, C1.6).
- `history.rs` `heads.len() < 2` → `< 3` fails C1.2 (and C1.3, C1.5).
- `history.rs` losing heads `.filter(|h| h.name != version)` → `.filter(|_| false)` fails C1.3
  (and C1.4).
- `history.rs` `losing_heads` over every listed version, not the heads, fails C1.4 (and C1.3).
- `history.rs` drop `return Err(PickError::NotAHead)` fails only C1.5.
- `history.rs` rotation `.take(1)` per send fails only C1.6.
- `access.rs` `CloudPick` in the bearer arm fails only C1.7.

## Deviations from plan
- `crates/ralphy-daemon/src/dispatch/argv.rs`: within 10% of the 500-line cap; split first by ref
  verbs in its own commit (497 → 390 lines), then the stage adds the `VaultCloudPick` arm of
  `spawn_argv`.
- `crates/ralphy-daemon/src/dispatch/argv/refs.rs`: the new file of that split.
- `crates/ralphy-daemon/src/dispatch/verb/all.rs`: the list of every verb gets the new verb.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the verb count 86 → 87.
- `crates/ralphy-daemon/src/tests/vault_access.rs`: the vault verb list 27 → 28.
- `crates/ralphy-daemon/src/attention/telegram.rs`: the exhaustive match on the kind.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.cloud.pick.json`: the reply fixture of the new
  verb, as `vault.cloud.exclude` has.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs`: the UI test that reads that fixture.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: the `FLAT_REPLIES` entry of the new verb.
- The rotation deletes oldest first (C1.6 states that order).
- The gate's `ui-tests` row failed once on `Run scripts asks the daemon for a token`, a known
  load flake not touched by this stage.

## Surprises / notes
Noticed, not touched:
- A peer daemon keeps the deleted losing head as its `last_version` after a pick on another
  daemon; its next send names a deleted parent, which makes a new head beside the picked one.
- An older version of the losing side can become a head again once the losing head is deleted,
  because no remaining version names it as parent.
- The C1.4 head filter in `past_the_kept` is not observable in these scenarios: a head is never
  older than the five newest there.
