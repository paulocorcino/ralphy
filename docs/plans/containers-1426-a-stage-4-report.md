# Stage 4 — The Containers tab and its setting — Post-stage report

**Backlog items:** #1427, #1428
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-a.md

## Files changed

- `wb-containers.ts` (new): the component of the tab. It reads the route when the tab comes to the front.
- `wb-containers-view.ts` (new): hosts, engines, compose projects, rows, filters and the state texts.
- `wb-containers-rail.ts` (new): the rail button.
- `wb-containers-setting.ts` (new): the switch.
- `wb-containers-wire.d.ts`, `wb-containers.part.html`, `styles/15-containers.css` (new).
- `index.html` (rail button, part, stylesheet); `detached*.html` (stylesheet).
- `wb-settings.ts` (the Containers section), `wb-settings-dialog.part.html` (the switch, the section event).
- `wb-tabs-panes.ts`, `wb-api.ts`, `globals.d.ts`, `main.ts`.
- `src/tests/shell_modules.rs`, `ui-tests/` (three test files, harness, index).
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the reply types, new hash at version 7.
- `docs/DESIGN-SYSTEM.md`, `docs/design-system/container-row.md`.
- `tests/browser/containers/`, `tests/browser/README.md`, `changelog.d/1427.md`.

## Gate results

- tsc, oxlint, oxfmt, stylelint, html-validate, ui-copy, oversized, lint-added, typos, jscpd: pass.
- xtask tests: 309/309. Daemon source pins: 280/280. UI tests: all pass.
- Browser check: 13/13 on Docker Desktop. The full gate runs in the verify script after the commit.

## Acceptance criteria audit

- [x] C4.1 to C4.6: one UI test each, seen red alone (mutations in the commit body).

## Browser check against mockup 01

Differences kept:

- No CPU, memory, "Live" mark or right pane: they come in phases B and C.
- No Images, Volumes and Networks switcher: they are not in this phase.
- Engine rows show version, running count, CPUs and memory, as #1428 asks, not the product name.
- A refresh button is in the bar, because nothing pushes changes until phase B.
- An ended container shows the words of the engine (`3 seconds ago`), not `3 d`.
- A stopped or unread engine shows one line with no plug icon.

The Podman of the WSL distro was not looked at: this daemon reads its own machine only.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-containers-rail.ts`: outside the file list. The markup ratchet
  allows one component in each module, and the rail title needs its own component. Its test is
  `ui-tests/wb-containers-rail.test.mjs`.
- "Time through `wb-time.ts`": the list of an engine has no end time, only the status words. The end
  is shown in those words; `wb-time.ts` writes the created time in the title of the status.
- The settings dialog shows the last section used. The button sends a new event,
  `workbench:settings-section`, before `workbench:settings-open`.
- `wb-containers-view.ts` reads `not-on-this-system` from a table, not with `===`: the ratchet of
  error literals scans the daemon and CLI Rust only, and this value is made by `ralphy-containers`.
  The type `EngineReason` checks the word.
- `ui-tests/wb-containers.test.mjs` already held two golden tests of Stage 3; they are kept.

## Surprises / notes

- Phase D: the tab asks `?local=1` only. A peer row will use `groupFor` by daemon id.
- The switch reads its state from `GET /api/containers?local=1`, so opening the section reads the
  engines when the view is on. No cheaper route says the state.
- The rail title says "off" only after the tab or the switch read the state: the page reads no engine
  at load.
