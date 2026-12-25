# Stage 1 — The peer key in generations, with a sealed passphrase — Post-stage report

**Backlog items:** #1526
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-g.md

## Files changed
- `crates/ralphy-daemon/src/peer/key.rs` - `PeerKey` with its passphrase, `ensure_peer_key`, `current_key`,
  `current_key_path`, `current_public_line`, `is_peer_key`; one process makes a key at a time.
- `crates/ralphy-daemon/src/peer/key/generation.rs` - `Generation`, the file names, the pointer.
- `crates/ralphy-daemon/src/peer/key/header.rs` - `read_header`: pure, says if a key file is encrypted, and its public
  half.
- `crates/ralphy-daemon/src/peer/key/keygen.rs` - the `ssh-keygen` run, `NewKey`.
- `crates/ralphy-daemon/src/peer/key/passphrase.rs` - `Passphrase` (hidden `Debug`), open and mint.
- `crates/ralphy-daemon/src/peer/key/tests.rs` - unit tests.
- `crates/ralphy-daemon/src/peer/askpass/registry.rs` - `Rule::new_key` and `Rule::first_passphrase`.
- `crates/ralphy-daemon/src/sealed/` - `Secret::PeerKeyPassphrase { generation }`: words, listing, first sealing, sweep.
- `crates/ralphy-daemon/src/peer.rs` - `TunnelSpec::uses_peer_key`, `with_key_path`, `mark_peer_key`.
- `crates/ralphy-cli/src/host/pair.rs`, `pair/connect.rs`, `pair/descriptor.rs` - the mark; the generator takes `NewKey`.
- `crates/ralphy-daemon/src/bin/ssh_test_child.rs`, `crates/ralphy-daemon/tests/peer_key.rs` - C1.1 to C1.4.
- `crates/ralphy-daemon/src/peer/tests/peer_key.rs` - C1.5.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C1.1 to C1.5 have the named tests; each was seen red alone (the mutations are in the commit body).

## Decisions
- **Two first prompts for a new key.** `OpenSSH_10.0p2` asks `Enter passphrase for "<path>" (empty for no passphrase):`,
  not the text of the table in ADR-0110 D4 (measured 2026-12-25 with the Git for Windows build; 9.5p2 still asks the
  plain text). `Rule::new_key` lists both exact texts, one answer each, the second with the path that Ralphy built.
  Rejected: only the text of the table; no key could be made with OpenSSH 10. The table in the ADR needs this row.
- **`ssh/peer-key.lock`**, an empty lock file, held while a key is made. Rejected: the store lock; it is not reentrant,
  and `open_or_mint` takes it.
- **A generation whose passphrase file or key file does not exist is not usable, so the next `ralphy host add` makes a
  new one.** This is what the advice for a closed passphrase asks for. A pointer or a passphrase that does not read is
  an error, and nothing is generated.
- **The on-disk word of the new kind** is `peer-key-passphrase`.

## Deviations from plan
Consequences, with the cause of each:
- `crates/ralphy-cli/src/host/pair/descriptor.rs` - the split of `pair.rs` made it; it writes the mark.
- `crates/ralphy-cli/src/host/pair/remove.rs` - reads `identity_file`, which a marked tunnel does not have: it asks `peer::key`.
- `crates/ralphy-cli/src/host/probe.rs` - reads `identity_file`, which a marked tunnel does not have: it asks `peer::key`.
- `crates/ralphy-daemon/src/peer/tunnel.rs` - reads `identity_file`, which a marked tunnel does not have: it asks `peer::key`.
- `crates/ralphy-cli/src/host.rs` - the type of the generator.
- `crates/ralphy-cli/src/host/install.rs` - the type of the generator.
- `crates/ralphy-cli/src/host/install/tests.rs` - the type of the generator.
- `crates/ralphy-daemon/src/peer/askpass.rs` - `serve_with`: `serve` with a rule.
- `crates/ralphy-daemon/src/peer/store.rs` - it reads an old path as the mark; only it knows the store.
- `crates/ralphy-daemon/src/sealed.rs` - `file_names` for the pin, and `read_plain`.
- `crates/ralphy-daemon/src/peer/tests.rs` - names the new test module.
- `crates/ralphy-daemon/src/tests/sealed_files.rs` - the pin also asks for `.passphrase`.
- `crates/ralphy-cli/src/host/pair/tests.rs` - the mark in place of the path.
- `crates/ralphy-cli/src/host/pair/tests/add.rs` - the mark in place of the path.
- `crates/ralphy-cli/src/host/pair/tests/connect_key.rs` - the mark in place of the path.
- `crates/ralphy-cli/src/host/pair/tests/remove.rs` - the mark in place of the path.
- `crates/ralphy-daemon/src/peer/tunnel/tests.rs` - the new field of `TunnelSpec`.
- `crates/ralphy-daemon/src/routes/api_fleet/tests.rs` - the new field of `TunnelSpec`.
- `crates/ralphy-daemon/tests/ws_peer/peer_handshake.rs` - the new field of `TunnelSpec`.
- `crates/ralphy-daemon/tests/peer_tunnel/main.rs` - the new field, and a test of a marked tunnel.
- `sealed/first/tests.rs` counts one secret and one kind more: the new kind.

## Surprises / notes
- Until stage 2, `ssh` still runs with `BatchMode=yes`, so a key made by this commit alone signs in to no host. The two
  stages ship together.
- Stage 2: `peer::key::current_key(store)` gives the path and the open passphrase; `TunnelSpec::with_key_path` gives the
  path for the argv, and reads the pointer at each start of `ssh`, so C2.3 needs the path kept in memory too.
- Stage 2: `ssh_test_child` chooses its role by its file name; it has no `ssh` role yet.
- Stage 2: OpenSSH 10 was not asked for the prompt of `ssh` with an encrypted key; measure it with
  `Enter passphrase for key '<path>':` before the rule is fixed.
- Stage 3: a sweep of the generations that no pointer names must hold `ssh/peer-key.lock`; else it can delete a key that
  `ralphy host add` makes at that moment.
- The Hosts dialog no longer shows the path of the peer key in its key file field: the descriptor has none.
