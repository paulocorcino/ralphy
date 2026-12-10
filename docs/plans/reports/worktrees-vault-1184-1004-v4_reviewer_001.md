pass-with-fixes

# V4 (#1001) reviewer gate, run 001

## Reviewer verdict

Level: light (persisted secret fields and their verbs). Verdict: pass-with-notes. All 14 checks (C1.1-C1.7,
C2.1-C2.7) have a located assertion. No hidden value reaches a log, an audit record, an error, Telegram, the browser
console, `localStorage`, or the DOM before Show. Copy writes from the operator's click and keeps the value off the
page. All 13 vault verbs are refused to a bearer and on `/api/peer/command`; `vault.reveal` and `vault.secret.save`
are refused where a secret may not travel (parent ruling 6a2f50bf).

Findings:

- `vault/secrets.rs:180` + `verbs/secrets.rs:113-116` - medium - a save changes a hidden field to text with no value;
  the kept hidden value then shows in clear in `vault.secrets`, which any connection may read.
- `wb-vault-secrets.ts:238-240` + the name input - medium - Drop and rename change only the form; the fields stay in
  the vault and the operator is not told.
- `wb-vault-secrets.ts:117-128` - low - the form compares variable names with case; the daemon without case.
- `wb-vault-secrets.ts:229-230,258-262` - low - a new secret with an existing name merges into it.
- `wb-vault-secrets.ts:210-218` - low - a reveal in flight when the modal closes writes the value after `hideAll`.
- `wb-vault-secrets.ts:226` - low - a failed clipboard write is swallowed.
- `vault/tests/secrets.rs` - low - no test of the 20 MB refusal for a secret, of a hidden value kept by a save
  without `value`, or of `VaultSecretInClear` at the route.
- `ui-tests/wb-vault-secrets.test.mjs:181-190` - low - the close test runs the handler by hand.
- `src/tests/vault_access.rs:241-259` - low - C1.6 repeats the every-verb bearer test.
- `vault/secrets.rs:154-156` - info - names are stored untrimmed and compared with case.
- `vault/secrets.rs:181` - info - a save without `env` clears the variable name; a trap for the V7 CLI `set`.
- `wb-vault-dialog.part.html` `:readonly="!form.isNew"` - info - a negated read; the gate allows it.

## Arbiter classification

- hidden to text - medium - must-fix - defect: yes (D14: a hidden value in clear on any connection).
- Drop and rename - medium - must-fix - defect: yes (the operator believes a field is gone that is kept).
- variable name case - low - must-fix - one rule in two places with different behavior.
- new secret merges - low - must-fix - defect: yes (silent change of an existing secret).
- reveal in flight - low - must-fix - defect: yes (a value stays in page state after close).
- clipboard failure - low - must-fix - the operator gets no answer.
- missing Rust tests - low - must-fix - mechanical.
- close test by hand - low - nice-to-have - the browser check covers the event end to end.
- C1.6 repeats - low - nice-to-have - the MARKER assertion is its own claim.
- untrimmed names - info - nice-to-have.
- `env` cleared by omission - info - carried to V7: the CLI `set` sends the field's `env`.
- negated read - info - nice-to-have.

## Fixes applied

Commit `ac776fff fix(vault): a hidden value never turns visible by a change of kind`: hidden to text needs a new value
(`vault-kind-needs-value`) and a change of kind drops earlier values; field names of existing fields are read-only,
dropped fields are removed after the save, Drop is off on the last row; names compared without case; a taken secret
name is refused; a late reveal is ignored; a failed copy says so; three Rust tests. Also: the form sends the value
when a text field becomes hidden. After the fix: daemon suite 1541 passed, browser check 8/8, gate re-run below.

## Pending

None in this phase. The `env` omission rule is carried to the V7 plan.
