# Stage 1 — The verb registry moves to its own module, and the attention kinds to theirs — Post-stage report

**Backlog items:** prefactor for #1187, #998–#1003, #1045
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-p0.md

## Files changed
- `crates/ralphy-daemon/src/dispatch.rs` - `Verb` and `EffectClass` moved out; `pub use verb::{EffectClass, Verb}` keeps the paths.
- `crates/ralphy-daemon/src/dispatch/verb.rs` - new: the verb registry, moved unchanged.
- `crates/xtask/tests/ui_contract/shared_replies.rs`, `reply_fields.rs`, `crates/xtask/tests/ratchets/failure_cli_text_verbs.rs` - read `dispatch/verb.rs`.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts` - imports the kind tables.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - new: `AttentionKind`, `AttentionAction`, `kindText`, `actionOf`, `dotOf`.
- `changelog.d/verb-registry-room.md` - internal fragment.

## Gate results
Named proofs pass; UI suite 1786 pass. The verify script runs `gate --fast`.

## Acceptance criteria audit
C1.1 to C1.8 pass by the named proofs.

## Deviations from plan
- `crates/xtask/src/asset_pins.rs` is unchanged: the moved code holds no pin.
- `BranchMode` moved to `verb.rs` too (re-exported), so C1.2 holds: `dispatch.rs` had a second `fn from_query(`.
- `shell_modules.rs` is unchanged: its list names only modules `main.ts` registers a component from, so `wb-attention-kinds.ts` must not be in it.
- `AttentionAction` moved too, because `actionOf` returns it.

## Surprises / notes
None.
