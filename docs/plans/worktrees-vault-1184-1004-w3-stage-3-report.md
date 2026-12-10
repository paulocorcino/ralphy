# Stage 3 — The project menu and the Worktrees modal — Post-stage report

**Backlog items:** #1187
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w3.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-settings.ts` — split first, in its own commit
  (`refactor(daemon): split wb-settings.ts by its git sections`): the Branch & Git section moves out,
  and `WB_SETTINGS` spreads `GIT_SECTIONS` at the same place.
- `crates/ralphy-daemon/assets/ui/wb-settings-worktree.ts` — new: `GIT_SECTIONS` (the moved Branch & Git
  section), then the new project section "Agent worktrees" with the toggle `worktree.allow_outside`
  ("Allow agent worktrees outside the project").
- `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.ts` — new: the component `wbWorktreesDialog`. It owns
  the project menu (`openProjectMenu`, `closeMenu`, `menuPlace`, `menuFinished`, `openFromMenu`, opened by
  `workbench:project-menu`) and the modal (`openWorktrees`, `rows`, `listNote`, `removeTree`,
  `cleanFinished`, `gc`). Rows come from the `trees` of the store `checkouts` listing; with no `trees` the
  old list (primary and Checkouts) shows, with a note. `worktree.gc` runs through `WBDaemon.spawn`
  (`runGc`); the `spawned` ack is skipped, `exited`/`error` end it; the JSON report's kept and refused trees
  become the note line.
- `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.part.html` — new: the `.project-dropdown` menu
  (`position: fixed` under the button) with the Worktrees item and its `.chg-badge`, and the modal
  (`.worktrees-modal`): rows with path, kind, origin, state, Remove (`x-if="row.removable"`,
  `:disabled="row.removeOff" :title="row.removeTitle"`), Close and "Clean finished (N)".
- `crates/ralphy-daemon/assets/ui/wb-project-row.part.html` — the `⋯` button `.project-more` (Lucide
  `ellipsis`), `@click.stop="$dispatch('workbench:project-menu', { project: p, anchor: $el })"`.
- `crates/ralphy-daemon/assets/ui/wb-project.ts` — the type `Tree`, the optional `trees` on `Listing`, and
  `finishedCount(listing)` (in `WBProject`).
- `crates/ralphy-daemon/assets/ui/index.html` — `<!-- part: wb-worktrees-dialog.part.html -->` after the
  branch dialog.
- `crates/ralphy-daemon/assets/ui/main.ts` — import and `Alpine.data("wbWorktreesDialog", …)`.
- `crates/ralphy-daemon/assets/ui/globals.d.ts` — the event `workbench:project-menu`, and the `spawned`
  status in `SpawnStatus` (the daemon sends it first on every spawn verb, `ws_command/stream.rs`).
- `crates/ralphy-daemon/assets/ui/styles/04-canvas.css` — `.project-more` (quiet until hover, shown while
  `aria-expanded="true"`), `.project-dropdown { position: fixed }`.
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — `.worktrees-modal` (`min(960px, 96vw)`), the row
  grid, the note line.
- `crates/ralphy-daemon/ui-tests/wb-worktrees-dialog.test.mjs` — new: C3.1–C3.8 and the old-list case.
- `crates/ralphy-daemon/ui-tests/fixtures/worktree.list.json` — new shared reply: the daemon's
  `worktree.list` reply with the CLI's `trees` (primary, two finished Agent worktrees, one with changes).
- `crates/ralphy-daemon/ui-tests/index.mjs`, `crates/ralphy-daemon/ui-tests/harness.mjs`
  (`MODULE_COMPONENTS`), `crates/ralphy-daemon/src/tests/shell_modules.rs` (`SHELL_FAMILY`) — the new
  component.
- `docs/design-system/dropdown.md` — the project menu as a use of the dropdown.
- `docs/ARCHITECTURE.md` — §7 row of working trees: no longer planned; verbs `worktree.list` (`trees`) and
  `worktree.gc`; read again when the project menu or the modal opens.
- `tests/browser/worktree/wb_worktrees_modal_1187.py` — new browser check (14 checks).
- `changelog.d/1187.md` — `kind: feature`, one sentence.

## Gate results
- Proofs while working: `node --test crates/ralphy-daemon/ui-tests` — 1797 pass, 0 fail; the ten tests of
  `wb-worktrees-dialog.test.mjs` pass.
- `tsc`, `oxlint`, `oxlint --type-aware`, `oxfmt --check`: clean.
- `xtask oversized --check`, `xtask complexity --check --base main`: pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `cargo nextest run -p ralphy-daemon --locked --no-fail-fast`: 1485 passed, 1 failed
  (`the_branch_chip_carries_the_change_count_on_the_project_row`, page-wide count of `class="chg-badge"`),
  fixed (see Decisions), then that test passes.
- C3.9 browser check: 14/14, screenshot `.ralphy/screenshots/1187-worktrees-modal-2026-12-10.png`.
- C3.10 `xtask changelog --check`: pass.
- `gate --fast`: in the verify script's stamp.

## Acceptance criteria audit
- [x] C3.1 "the project menu shows Worktrees with the finished count" — red: `menuFinishedShown` `> 0` → `> 2`.
- [x] C3.2 "the worktrees list shows path kind origin and state for each tree" — red: `originWord` swaps Run
  and Console.
- [x] C3.3 "remove on a finished tree runs at once" — red: `row.loss === ""` → `row.loss === "x"`.
- [x] C3.4 "remove on a tree with changes asks first and names what would be lost" — red: the
  `pending-changes` loss text changed.
- [x] C3.5 "a tree of the operator has no remove" — red: `removable` = `kind !== "primary"`.
- [x] C3.6 "remove is off for a tree whose origin is live, with the reason" — red: the `origin-live` entry
  of `OFF_REASONS` removed.
- [x] C3.7 "clean finished removes every finished tree" — red: Clean finished sends `dryRun: true`; also
  red when the `spawned` ack is taken as the end.
- [x] C3.8 "the setting allow agent worktrees outside the project is in the repo settings" — red: the key
  renamed.
- [x] Extra: "a listing with no trees shows the old list of worktrees" — red: the old list's kind word
  changed.
- [x] C3.9 browser check: the menu opens the modal, and a finished tree's Remove empties its row with no
  confirm; its folder and branch are gone.
- [x] C3.10 changelog check.

## Decisions
- **The menu belongs to the modal's component.** The row's `⋯` button sends `workbench:project-menu` with
  the project and the button (`$dispatch`), and `wbWorktreesDialog` shows one `position: fixed` dropdown
  under it. Rejected: an `x-data` component per row — the ratchet `every_markup_binding_names_a_member_or_a_use`
  clears the loop names at an `x-data`, so the row's `p` cannot be read inside it; and two components in one
  module — the same ratchet reads only the first `component(…)` call of a module. Rejected: menu state in
  `shell()` — `app.ts` is outside the stage. So `wb-project.ts` holds the finished count (`finishedCount`)
  and the type, and the open state is the component's.
- **The menu's badge is `class="chg-badge finished-count"`.** `page_wiring::the_branch_chip_carries_the_change_count_on_the_project_row`
  counts the literal `class="chg-badge"` once on the whole page, to keep one change count per row. The
  menu's badge is another fact (finished trees) in another place (the menu), so it keeps the component's
  look with a second class, and the row still has its one change count.
- **`worktree.list` got a shared reply file** (`ui-tests/fixtures/worktree.list.json`), so the tests read
  the CLI's `trees` shape; `UNSHARED_BASELINE` goes 78 → 77.
- **Peer protocol stays 6.** `Tree` joins `PEER_REPLY_TYPES`; `trees` is optional (an older peer sends none,
  and the modal shows the old list with a note), and `spawned` is a status every daemon already sent. The
  pin's hash is set for version 6, with the reason in its comment.
- **Kinds and states in words:** Primary, Worktree (a Checkout), Agent worktree, Yours (a tree of the
  operator); Finished, Uncommitted changes, Commits no branch holds, Locked by a running process, Its console
  or run is still working. Remove exists only on an Agent worktree and is off for `origin-live` and
  `locked-live`, with the reason in its title.
- **The settings split** moves the Branch & Git section (the plan's "worktree section" did not exist); the
  new file holds the git sections, and the Agent worktrees section is added there.

## Deviations from plan
Consequences:
- `crates/ralphy-daemon/src/tests/console_clicks.rs` — `every_settable_key_the_panel_offers_is_a_key_the_cli_accepts`
  reads `wb-settings-worktree.ts` too (split commit), so the moved and new keys stay checked.
- `crates/ralphy-daemon/assets/ui/wb-hosts-dialog.ts` — two `oxlint-disable-next-line
  typescript/no-unnecessary-condition` lines became unused once `SpawnStatus` names `spawned`; the type-aware
  lint fails an unused disable, so they are removed.
- `crates/ralphy-daemon/ui-tests/fixtures/worktree.list.json` — the shared reply the tests read.
- `crates/xtask/tests/ui_contract/shared_replies.rs` — `UNSHARED_BASELINE` 78 → 77 for that reply file.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` — `Tree` in `PEER_REPLY_TYPES`, the pin's hash for
  version 6.

## Surprises / notes
- Every spawn verb answers `spawned` (with the pid) before its output (`routes/ws_command/stream.rs`), and
  `SpawnStatus` did not name it. The first browser run read it as the end of `worktree.gc`.
- Noticed, not touched: `runHostVerb` in `crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts:27-40`
  resolves on any status that is not `output` or `exited`, so the `spawned` ack ends it with a failure
  before the host command runs (the peer update would flash a failure at once). It breaks the spawn reply
  contract the daemon writes; `wb-hosts-dialog.ts` handles the same frames correctly.
- The daemon's collector runs once at start; the browser check makes its Agent worktree after a 5 s wait so
  that run does not remove it first.
