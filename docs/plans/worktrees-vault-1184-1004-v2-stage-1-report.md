# Stage 1 — The vault model: entries, versions and limits — Post-stage report

**Backlog items:** #999
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v2.md

## Files changed
- `crates/ralphy-daemon/src/vault/entries.rs` — new, no I/O. Constants `ENTRY_LIMIT` (2 MiB),
  `VAULT_LIMIT` (20 MiB), `EARLIER_VERSIONS` (10); `Snapshot { content, executable, time }`;
  `Captured::{Unchanged, Recorded { dropped }}`; `EntryError::{TooLarge, VaultFull, NoEntry}`
  (thiserror, no path or content in the text); `add`, `capture`, `mark_missing`, `remove`; private
  `check_fits`, `make_room`, `oldest_earlier`, `current_total`, `total`.
- `crates/ralphy-daemon/src/vault.rs` — `mod entries;` with
  `#[cfg_attr(not(test), expect(dead_code, ...))]` until Stage 2 calls it (the precedent of
  `format::write_body`).
- `crates/ralphy-daemon/src/vault/tests/entries.rs` — new: the eight tests of C1.1–C1.8.
- `crates/ralphy-daemon/src/vault/tests.rs` — `mod entries;`.

## Gate results
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297/297 pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass.
- `cargo fmt -p ralphy-daemon -- --check`: pass.
- `gate --fast` and the daemon suite: run by the verify script after the commit. The first run
  failed `lint-added` on six `clippy::indexing_slicing` sites (a debt rule that new lines must
  meet); they became `find`/`find_mut`/`get_mut` lookups, and the stage commit was amended.

## Acceptance criteria audit
- C1.1 `a_version_is_recorded_only_when_the_hash_changes` — pass (red: the `Unchanged` early return removed).
- C1.2 `ten_earlier_versions_are_kept_per_entry` — pass (red: `EARLIER_VERSIONS + 2`).
- C1.3 `a_file_over_2_mb_is_refused` — pass (red: `add` limit `ENTRY_LIMIT + 1`).
- C1.4 `an_entry_that_grows_over_2_mb_keeps_its_last_good_version` — pass (red: `check_fits` limit `ENTRY_LIMIT + 1`).
- C1.5 `a_vault_past_20_mb_drops_the_oldest_earlier_versions_first` — pass (red: `max_by_key`).
- C1.6 `current_values_past_20_mb_refuse_the_capture_and_mark_the_entry` — pass (red: `VAULT_LIMIT + MIB`).
- C1.7 `a_missing_file_marks_its_entry_missing_on_disk` — pass (red: `Missing` → `Current`).
- C1.8 `remove_takes_the_entry_out_of_the_body` — pass (red: `retain(|_| true)`).
Every mutation failed only its own test (scripted run over the eight entries tests).

## Deviations from plan
None. No file outside the stage's list changed.

## Decisions
- **MB is MiB** (`1024 * 1024`). Rejected: `1_000_000` — no property of the ADR prefers it, and
  binary units match how a file size is read on every platform tool here; the constant is one
  place to change before the first release ships a vault.
- **A full vault marks the entry `over-limit`.** `EntryState` (persisted, `body.rs`) has no
  "vault full" state; adding one changes the persisted schema outside this stage's files.
  `over-limit` reads "over the limit" (D8 uses the words for both limits); the attention item
  `vault-full` of Stage 2 tells the two cases apart.
- **The vault size is the sum of the kept content bytes**: every entry version's `size` plus the
  UTF-8 length of every field value. Rejected: the encrypted file length — it depends on JSON,
  base64 and age overhead, so a limit on it cannot tell the operator which file is too big.
- **Field values count and drop with entry versions.** D8 drops "the oldest earlier versions of
  the whole vault"; `make_room` takes the oldest earlier version or value by its parsed RFC 3339
  time (`jiff::Timestamp`); an unreadable time counts as the oldest.
- **The dropped count is only the drops to fit 20 MB**, not the per-entry trim to 10 earlier
  versions: the modal reports a loss the operator did not expect, not the normal retention.
- **`add` of a path the vault has is a capture** of that entry, so Stage 2's `vault.add` is safe
  to repeat.

## Surprises / notes
- `lint-added` enforces `clippy::indexing_slicing` on new lines, though plain clippy does not:
  Stage 2 should avoid `[]` indexing in new code.
- For Stage 2: `capture` sets `state` back to `current` and updates `executable` on every
  capture that fits, even an unchanged hash. A refused capture (`TooLarge`, `VaultFull`) mutates
  only the entry's `state`. `add` refuses (`TooLarge`, `VaultFull`) without adding an entry.
- `Snapshot.time` is a caller-supplied RFC 3339 string; the model never reads the clock.
