# Stage 3 — The login keychain on macOS — Post-stage report

**Backlog items:** #1523
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-d.md

## Files changed
- `crates/ralphy-daemon/src/sealed/mechanism/keychain.rs` (new) - `protect`, `unprotect`, `forget`, the status codes in
  words (`reason_of`) and `is_temporary`; compiled on every platform.
- `crates/ralphy-daemon/src/sealed/mechanism/keychain/login.rs` (new, macOS only) - the native calls: no dialog, one call
  at a time, the item in `~/Library/Keychains/login.keychain-db`, the access list for any program.
- `crates/ralphy-daemon/src/sealed/mechanism/keychain/fake.rs`, `keychain/tests.rs`,
  `crates/ralphy-daemon/src/sealed/first/tests/move_up/keychain.rs` (new) - a keychain in memory for one thread, and the
  tests.
- `crates/ralphy-daemon/src/sealed/mechanism.rs` - `Mechanism::Keychain` (word `keychain`, level System, first and only
  one of `ORDER` on macOS), `order_for(store)`, `forget`; `protect` and `unprotect` get the id of the key.
- `crates/ralphy-daemon/src/sealed/store_key.rs` - a new key that no file holds deletes its item when it is dropped
  (`Kept`); `drop_next` and `take_back` delete the item, then the file; `forget` for the purge.
- `crates/ralphy-daemon/src/sealed/move_up.rs`, `first.rs`, `sealed.rs` - they call these; `forget_store_key` is public.
- `crates/ralphy-cli/src/uninstall/purge.rs` with its tests (split in its own commit) - the purge forgets the store key,
  then deletes the store; a failure is one warning line. `crates/ralphy-cli/src/uninstall.rs` - the `--purge` help.
- `crates/ralphy-daemon/Cargo.toml`, `Cargo.lock` - `security-framework` 3.7 and `core-foundation` 0.10, macOS only.
- `docs/BUILDING.md`, `docs/ARCHITECTURE.md` (row 201), `changelog.d/1523.md`.

## Gate results
fmt, clippy of both crates (`--all-targets`, `-D warnings`), clippy for `x86_64-apple-darwin`, `cargo deny check`,
`cargo machete`, `typos`, `oversized`, `complexity`, `lint-added`, `ast-grep` and the changelog check pass before the
commit. The verify script runs its gates after the commit.

## Acceptance criteria audit
- C3.1 `the_keychain_keeps_the_store_key`: on this computer it runs with the keychain in memory. **The native calls are
  only compiled here, never run.** The real round trip is proven by the macOS suite of `release.yml` in the end-to-end
  step: there the same test uses the login keychain, with the service `ralphy store key (test)`, and deletes its items.
- C3.2 `a_locked_keychain_is_a_named_reason`: the codes and the advice, on every platform.
- C3.3 `purge_forgets_the_store_key_before_the_store`: the order, and that the purge goes on after a refusal.
- An update with no prompt, a locked keychain and the purge on a real Mac are the check by hand in `docs/BUILDING.md`.

## Decisions
- **A store in a temporary folder does not use the keychain** (`mechanism::order_for`, `keychain::is_temporary`: the
  temporary folder of the process, and `/tmp`). The system deletes such a store, and its item would stay for good. This
  is also what keeps every test and every test daemon out of the login keychain of the person: unit tests, integration
  tests and child processes all make their stores there. Rejected: `cfg(test)` alone, which does not reach the
  integration tests, the tests of `ralphy-cli` or a child; an environment variable, which would be a way to lower the
  protection. **ADR-0109 D4 item 2 does not say this rule yet: the parent decides on one sentence there.**
- `core-foundation` is a direct dependency: the access list goes into the item through it. `security-framework` depends
  on it, so it adds no crate.
- The item is deleted before its file. A stop between the two leaves a file that does not open, which the next start
  deletes; the other order would leave an item that nothing names.
- When a stopped move cannot delete its item (a locked keychain), its file stays, and the next start tries again.

## Deviations from plan
- `docs/ARCHITECTURE.md` row 227 needed no change: it names no mechanism.
- `crates/ralphy-daemon/src/tests/sealed_files.rs` (in the split commit): the test names the file that lists what a store
  holds, which moved to `uninstall/purge.rs`.
- C3.1 runs more on Windows than the plan asked (the whole round trip on the keychain in memory).

## Surprises / notes
- The spike read -25293 for a locked keychain and for a refused program, so the reason names both.
- `Security` keeps its own copy of the store key while an item is added or read; Ralphy can erase only its own copy.
- The item is named by the id of the key, as the plan fixed. A copy of a store on the same Mac uses the same item, so
  `ralphy uninstall --purge` on the copy closes the first store too.

## Noticed, not touched
None.
