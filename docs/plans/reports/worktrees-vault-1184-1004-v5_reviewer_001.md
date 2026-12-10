pass-with-fixes

# V5 (#1002) reviewer gate, run 001

## Reviewer verdict

Level: light (security: a verb that re-encrypts the identity). Verdict: pass-with-notes. All 12 checks (C1.1-C1.7,
C2.1-C2.5) have a located assertion. No bearer, peer, or forwarded plain-http request reaches `vault.check` or
`vault.password`. A password change cannot lock the operator out: the kept identity is checked against the body
first, the file is replaced through a synced temp file and a rename, and the identity in the key store never
changes. The minimum length is checked in the daemon. No password, identity or content reaches a log, a reply, an
attention item or Telegram. `last_check` is written owner-only and atomically.

Findings:

- `crates/ralphy-daemon/src/attention.rs:118-130` + `wb-attention.ts:366-371` - medium - a peer's
  `vault-password-check` item reaches the local page; it cannot be dismissed and its action is refused there.
- `crates/ralphy-daemon/src/vault/verbs/password.rs` (`change`) - low - a failure to keep the check time after the
  file was replaced replies an error although the password changed.
- `src/tests/vault_access.rs:6-11`, `src/tests/peer_command.rs:~70` - low - the route refusal tests list only the
  four V1 verbs.
- commit `947e0aa5` - low - the C2.1 mutation fails all four new UI tests; one test has no `red:` line.
- `crates/ralphy-daemon/src/attention/tick.rs:188` - low - `canonicalize(..).ok()` drops the error.
- `vault/password.rs` `checked_add(..).ok()?` - info - cannot overflow in practice.
- `wb-vault-dialog.part.html` `x-show="mode === 'check'"` - info - allowed by the ratchet; same pattern exists.
- `vault/verbs/password.rs` - info - no old password for a change (D7); a stolen remote session could re-lock the
  vault, within what an operator session can do.
- `vault/verbs/password.rs` - info - the file is read and replaced with no lock; V2-V4 add body writes.

## Arbiter classification

- peer vault item - medium - must-fix - defect: yes (an item the page can never clear); in scope.
- error reply after a changed password - low - must-fix - defect: yes (the reply states a false fact).
- route refusal tests - low - must-fix - mechanical extension of existing tests.
- `canonicalize(..).ok()` - low - must-fix - AGENTS.md: no bare `.ok()`.
- C2.1 `red:` alone - low - nice-to-have - all four tests are new in one commit; no older test hides a regression.
- `checked_add` overflow - info - nice-to-have.
- `x-show` comparison - info - nice-to-have - allowed by `attribute_logic.rs`.
- no old password - info - by design (ADR-0092 D7).
- no lock between a password change and a body write - info - open for the program: V2 (entries) is based on V1,
  not V5, so the two meet at merge. Noted in the program summary for the phase that merges second.

## Fixes applied

Commit `a37cf7df fix(daemon): a peer's vault reminder stays on that computer`. The `change` reply fix has no test (it
needs a contrived key-store fault). After the fix: `gate --fast` ok, daemon suite 1510 passed.

## Pending

None in this phase. The body-write lock is carried to the program summary.
