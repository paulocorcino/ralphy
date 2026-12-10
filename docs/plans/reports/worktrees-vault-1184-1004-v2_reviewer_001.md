pass-with-fixes

# V2 (#999) reviewer gate, run 001

## Reviewer verdict

Level: light (persisted body fields and the limits of the vault). Verdict: pass-with-notes. All 26 checks (C1.1-C1.8,
C2.1-C2.8, C3.1-C3.9) have a located assertion and a passing stamp. D8 holds: a current value is never dropped
(`make_room` takes only earlier versions; a refused capture changes only `state`). Every vault write goes through
`capture::change` under one lock, with a synced `create_new` temp file and a rename. No content reaches a log, an
error, a reply, an attention item or Telegram. Bearer, peer and forwarded requests are refused for every vault verb.

Findings:

- `vault/capture.rs:227` - medium - `capture_one` reads the entry path from the body with no confinement: a committed
  `../x` or absolute path, or a symlink swapped in, is read into the vault.
- `src/tests/vault_access.rs:6-11`, `src/tests/peer_command.rs:68-73` - medium - the route refusal tests name only
  the four V1 verbs.
- `vault/capture.rs:126-127`, `verbs/entries.rs:99` - medium - a file is read whole before the 2 MB check.
- `vault/capture.rs:81-88` - low - the lock is per process; a `git pull` that replaces the vault between load and
  rename is overwritten.
- `vault/capture.rs:236,273` - low - a read error or a failed rename is logged with no retry.
- `verbs/entries.rs:239-252` - low - a newline in an entry path writes two `.gitignore` patterns.
- `verbs/entries.rs:224-226` - low - only a first `.git` component is refused, case-sensitively.
- `ralphy-git-read/src/lib.rs:56` - low - the path is a glob pathspec; `*?[` can give a false `tracked` warning.
- `verbs/entries.rs:195-204` - low - one git process per entry on every list, add and remove.
- `vault/entries.rs:156-181` - low - the 20 MB limit sums content bytes, not the serialized body the plan's Context
  named; recorded as a Stage 1 decision, not a deviation.
- `vault/capture.rs:395,399` - low - two bare `.ok()?`.
- `wb-vault-entries.ts:35` - low - "Too large" is shown for an entry refused because the vault is full.
- `wb-vault-entries.ts:87` - info - a `.gitignore` line does not untrack a tracked file, so the warning stays.
- `vault/tests/entries.rs:137-140` - info - C1.5 checks three current values, not every one.
- `ralphy-git-read/src/lib.rs` (464), `dispatch/verb.rs` (468) - info - near the 500-line cap.

## Arbiter classification

- capture confinement - medium - must-fix - defect: yes (security: reads outside the checkout).
- route refusal tests - medium - must-fix - mechanical, in scope.
- whole-file read before the limit - medium - must-fix - defect: yes (unbounded memory per nudge).
- external writer race - low - must-fix - defect: yes (data loss on `git pull`); a compare before rename is cheap.
- newline in an entry path - low - must-fix - defect: yes (a second pattern in `.gitignore`).
- `.git` component - low - must-fix - defect: yes (an entry inside git's own folder).
- glob pathspec - low - must-fix - defect: yes (a false warning); mechanical.
- bare `.ok()?` - low - must-fix - AGENTS.md rule.
- "Too large" text - low - must-fix - UI text that states a wrong fact.
- no retry on read error - low - nice-to-have - the next save or start captures it.
- git process per entry - low - nice-to-have - performance; no limit on entry count is in the ADR.
- 20 MB measure - low - nice-to-have - parent ruling: the content-byte sum stands (it is the bound the operator can
  reason about; the file stays within about 1.4x of it). Recorded here as the deviation it is.
- tracked warning after "Add to .gitignore" - info - open for the ADR: untracking needs `git rm --cached`, a write the
  daemon does not make.
- C1.5 breadth - info - nice-to-have.
- near-cap files - info - carried to V3/V4: split first if grown.

## Fixes applied

Split `95db20c5` (full-vault bookkeeping to `vault/capture/full.rs`), fix `1b3c02db fix(daemon): the vault reads
only files inside the checkout`: confinement in one `read_entry`, reads capped at `ENTRY_LIMIT + 1`, control
characters and any `.git` part refused, `GIT_LITERAL_PATHSPECS=1` on `ls-files` (`check-ignore` refuses it and is
already literal), a compare before the rename, logged errors, the over-limit text. The route tests iterate every
vault verb. Left: the file is opened by path after the check, so a link swapped in that instant is followed.
After the fix: `gate --fast` ok, daemon + git-read suites 1531 passed.

## Pending

None in this phase.
