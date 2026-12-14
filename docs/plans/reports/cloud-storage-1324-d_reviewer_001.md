pass-with-pending

## Reviewer verdict
pass-with-notes (reviewer: light, opus). C1.1–C1.7 and C2.1–C2.4 have located assertions that target the values the
checks name. The rotation and the pick delete only what the plan allows: old versions past the 5 newest that are not
heads, and the losing heads; `meta.json` is never listed by the rotation. 8ece0e3cb moves code only.

Findings:
- N1 `history.rs` `past_the_kept` medium: "the rotation never deletes a head" has no test; no scenario puts a head
  below the 5 newest.
- N2 `history.rs` `pick` / `losing_heads` medium: a pick deletes only the losing tip; when the losing side made 2 or
  more versions after the fork, the previous one becomes a head and the conflict shows again right after the pick.
- N3 low/medium: after a pick on daemon A, a peer B keeps the deleted head as `last_version`, and its next send makes
  a new conflict; no test asserts that the picked head becomes the parent of the next send.
- N4 low: the Stage 2 commit's `red:` lines are tests seen failing before the implementation, not production
  mutations.
- N5 low: a pick stops at the first failed delete; safe (it keeps data) and the next pick finishes.

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| history.rs past_the_kept (N1) | medium | must-fix | yes | yes | the only automatic delete needs its rule proven |
| history.rs pick (N2) | medium | open | yes | no | deleting further back is a design choice about data |
| peer last_version (N3) | low | must-fix (test) | yes | yes | the door "picked head becomes last_version" unproven |
| Stage 2 red lines (N4) | low | nice-to-have | no | - | the tests assert the named values |
| pick partial (N5) | low | nice-to-have | no | - | errs toward keeping data |

## Fixes applied
a3e4cd063 (fix subagent, opus), tests only, no production change:
- N1: `the_rotation_never_deletes_a_head` (B's head survives 6 more sends of A; exactly the two non-head versions past
  the 5 newest are deleted). Red: the head filter removed in `past_the_kept` fails only this test.
- N3: `the_picked_head_is_the_parent_of_the_next_send`. Red: the `last_version` write in `pick` made a no-op fails
  only this test.
clippy clean, `vault::cloud` 22/22, `gate --fast` green.

## Resolved by the parent
- N3, peer side: a peer that still names the deleted head as its parent makes a new conflict at its next send. This
  is the design of the plan (a peer learns the pick by installing the picked version, phase E); no data is lost and
  the user sees the conflict. Kept as it is; stated in the PR body.

## Pending
- N2 `crates/ralphy-daemon/src/vault/cloud/history.rs` `pick`: "a pick deletes only the losing tip, so an older
  version of the losing side becomes a head again and the conflict shows again". Human-stakes criterion: loss of
  data (the alternative deletes more of the losing branch automatically). The parent established that today's
  behavior keeps every version and needs one pick per version the losing side made after the fork. Decision asked:
  (a) accept the repeated pick and record it (recommended: it errs toward keeping data), or (b) delete the losing
  branch back to the common ancestor in one pick (an ADR-0103 D13 change: more automatic deletes).
