pass-with-fixes

# V1 (#998) reviewer gate, run 001

## Reviewer verdict

Level: deep. Verdict: pass-with-notes. All 31 checks (C1.1-C3.10) have a located assertion; the stamps were
made on the HEAD tree. Fault injection: 5 of 5 killed (password bound 15 to 14, bearer reaches every verb,
peer route served as local, wrong password never mapped, identity written without owner-only).

Security lens, as found: a bearer is recognized only by an `Authorization` header; a vault verb is answered
before host, registry or peer routing; the password rule and the confirm match are enforced on the server;
the audit keeps only the verb and the repo; errors and log lines carry paths and positions, never values;
the identity is created owner-only before any byte is written; the ADE clears passwords on submit and close;
the checkout is confined by `checkout::confine`.

Findings:

- `vault/verbs/open.rs:48,52` - low - `create` checks `exists()` and then renames over the path: two creates
  race, and a vault that appears in between is replaced.
- `vault/verbs/open.rs:173` - low - the temp name has no per-call counter and no `sync_all` before the rename.
- `vault/verbs/open.rs:146,74-83` - low - `.gitattributes` is read lossily and written by rename: non-UTF-8
  bytes become U+FFFD and a symlink becomes a regular file.
- `routes/api_peer.rs:61-123` - low - vault verbs on `/api/peer/command` are refused only by chance.
- `vault/format.rs:27` - low - a hostile committed vault can ask for scrypt logN 22 (about 4 GiB per open).
- `routes/ws_command.rs` - low - 472 lines, one over the plan's estimate (under the 500 cap).
- `vault/access.rs:21-25` - note - under the `Localhost` policy any local process without an
  `Authorization` header counts as the operator.

## Arbiter classification

- open.rs:48,52 - low - must-fix - defect: yes (a vault can be replaced) - mechanical and in scope: yes.
- open.rs:173 - low - must-fix - defect: yes (data integrity once the vault holds content) - mechanical: yes.
- open.rs:146,74-83 - low - must-fix - defect: yes (bytes of a user file lost) - mechanical: yes.
- api_peer.rs - low - must-fix - defect: yes (an access rule that holds by accident) - mechanical: yes; the
  parent added `api_peer.rs` and its test to the scope.
- format.rs:27 - low - nice-to-have - defect: no (an open needs the operator and a password; 22 is the
  reference limit, ruled in 0e1c95e1).
- ws_command.rs - low - nice-to-have - defect: no.
- access.rs:21-25 - note - open - see Resolved by the parent.

## Fixes applied

Commit `9a4d8e2d fix(daemon): the vault writes never replace a file they did not mean to`:

- `create` ends in `write_new`: write a temp sibling, `sync_all`, hard-link to `.ralphy.vault`, remove the
  temp. A file already at the path is never replaced (`VaultExists`). Test
  `the_final_write_never_replaces_a_file_that_is_there`. Limit: a file system without hard links (FAT, some
  network shares) refuses `create` with `vault-step-failed`.
- `write_replacing` removed; `owner_only::temp_sibling` (pid and counter) shared by both writers; the vault
  temp is `create_new` and synced. The existing `each_write_has_its_own_temporary_file` covers the counter.
- `vault.attributes` works on bytes and appends the line (`OpenOptions::append`), so other bytes and a
  symlink stay. Test `the_attributes_line_is_added_after_every_byte_of_the_file`.
- `/api/peer/command` refuses every vault verb with `vault-on-a-peer` before any dispatch. Test
  `peer_command_refuses_every_vault_verb`.

Before the review, at integration, the parent found and fixed `0e1c95e1 fix(daemon): the vault uses a fixed
scrypt work factor` (age calibrated the factor to the machine, so a vault could refuse to open under load or on
a slower computer).

## Resolved by the parent

- Any local process counts as the operator under the `Localhost` policy. ADR-0092 states the threat model: the
  vault protects the copy that leaves the host, not the same OS account. Under that policy any local process
  can already drive the daemon. No change; V7 adds the CLI verbs for a bearer within the same model.

## Pending

None.
