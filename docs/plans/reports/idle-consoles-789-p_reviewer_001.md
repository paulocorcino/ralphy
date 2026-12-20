pass-with-fixes

## Reviewer verdict

pass-with-notes. 13 of 13 checks green at HEAD (C1.1 to C1.8, C2.1 to C2.5), each with a located assertion. Facts
checked in the code: `mint_session_id` returns a v4 UUID (`crates/ralphy-agent-cursor/src/command.rs:16-17`) passed
with `--resume` (`command.rs:139`); `ManagedSession::write` and `resize` (`session/manager.rs:93`, `:114`); the
`Event::PtyWrite(_)` arm (`session/screen.rs:243-249`). The Stage 2 move is byte for byte; the REGISTRATION INVARIANT
sits above the lock held across the slot claim (`attach.rs:53-62`). Scope respected.

Fault injection, each against the C2.2 filter, all failed as they should:

| Fault | Failed? |
|---|---|
| F1 `attach_as` drops the writer registration | yes |
| F2 `watch` does not push its token to `watchers` | yes |
| F3 `attach_as` `claim < held` flipped | yes |
| F4 `attach_as` Busy guard never fires | yes |
| F5 `watch` attaches as a writer | yes |

Findings:
1. Low, `docs/adr/0083-...md:386`: the 2026-12-17 amendment changes a sentence of the 2026-11-15 amendment (PIDs only
   in `process-group` mode), but that sentence is not marked as replaced.
2. Low, `docs/adr/0088-...md:174-177`: no pointer to the new amendment; no conflict.
3. Low, `ADR-0083:694-697` next to ADR-0088 D4 (`:106`): the two rules agree because the root is gone in `job` and
   `cgroup` modes; phase B reads them together.

## Arbiter classification

| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| ADR-0083:386 | low | must-fix | yes | yes | a reader of the old sentence alone sees the old rule that phase B must not build |
| ADR-0088:174 | low | nice-to-have | no | - | no conflict; the plan allowed ADR-0088 edits only for a stale fact |
| ADR-0083:694 | low | nice-to-have | no | - | the rules agree; a note for phase B, which reads both |

## Fixes applied

- ADR-0083:386-387: added "The amendment of 2026-12-17 replaces the sentence about PIDs: the root is kept in every
  mode." markdownlint and typos pass on the file.

## Resolved by the parent

- Five workspace tests fail on this machine (`head_rels_of_a_symlinked_checkout_are_empty`,
  `a_folder_that_links_out_of_the_root_is_not_watched`, `a_plain_watch_through_a_symlinked_folder_gets_no_watch`,
  `a_symlinked_checkout_gets_no_watch`, `a_command_in_a_symlinked_checkout_is_refused`). Each panics where it creates
  a directory symlink (`checkout.rs:408`, `linked.expect("create a directory symlink")`): Windows here has no
  symlink privilege. None is in a file this phase changed. Environment, not code.

## Pending

None.
