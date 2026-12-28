# Stage 4 — The removal and pull dialogs — Post-stage report

**Backlog items:** #1440, #1441
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-f.md

## Files changed

- `assets/ui/wb-containers-removal.{ts,part.html}`, `wb-containers-removal-view.ts`: the removal
  dialog; the view file has the rows, the ticks and the result as pure functions.
- `assets/ui/wb-containers-pull.{ts,part.html}`: the pull dialog and the name rule of an image.
- `wb-console-ephemeral.ts`, `wb-session-route.ts`, `wb-console-spawn.ts`, `wb-console-api.ts`:
  the console of a pull; it starts on `workbench:containers-pull`.
- Panes and rows: the `⋯` menus, "Pull image", "Pull again" and "Remove" on an image.
- `assets/wording/daemon.json`: `containers-not-sent` now says "the request was not sent".
- Tests: 6 UI checks of the brief and 3 more, the table
  `ui-tests/fixtures/containers/image-references.json` (read by the UI test and by
  `a_bad_image_reference_starts_nothing`), `tests/browser/containers/`.
- Docs: the design system (modal, detail pane, container rows), ARCHITECTURE §4, changelog.

## Gate results

- `cargo fmt --check`, clippy (daemon), Linux clippy (cargo-zigbuild), rustdoc with
  `-D warnings`, complexity, oversized, ui-copy, changelog, `lint/gate.py added`: pass.
- `cargo nextest run -p xtask`, `-p ralphy-daemon`: pass. `node --test ui-tests`: 2414 pass.
- tsc, oxlint, oxfmt, stylelint, html-validate, typos, taplo, markdownlint, jscpd: pass.
- `wb_containers_1426.py`: 210/210.
- `wb_containers_cycle.py all`, with `--masked`: 427/427 in two runs in a row, on Docker,
  WSL containers and Podman. The run before had 3 failed checks, all an error of the script:
  the audit log names the target of a removal by its name, not its ID.

Red, each seen alone:

- the 9 UI tests: the mutations are in the commit body.
- `a_bad_image_reference_starts_nothing`, extended with the table: the longest tag of
  `ralphy-containers` set to 129.

## Acceptance criteria audit

- [x] C4.1 `the removal dialog names what goes`
- [x] C4.2 `a removal sends only the ticked items`
- [x] C4.3 `an image in use offers no removal`
- [x] C4.4 `a project is removed from its row`
- [x] C4.5 `a mistyped reference is refused in the dialog`
- [x] C4.6 `the images are read again when a pull ends`

## Deviations from plan

Files outside the list of the brief:

- `crates/ralphy-daemon/assets/ui/globals-files.d.ts` (split of `globals.d.ts`, own commit)
- `crates/ralphy-daemon/assets/ui/wb-console-api.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts`
- `crates/ralphy-daemon/assets/ui/wb-containers.ts`
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`
- `crates/ralphy-daemon/assets/ui/wb-containers-object-detail.ts`
- `crates/ralphy-daemon/assets/ui/wb-containers-removal-view.ts`
- `crates/ralphy-daemon/tests/containers/pull.rs`
- `crates/ralphy-daemon/tests/containers/relayed.rs` (it quoted the old wording)
- `assets/wording/daemon.json`
- `docs/design-system/container-row.md`
- `docs/design-system/detail-pane.md`

Differences from the mockups 13, 14 and 15, kept:

- One row for each object, not one row for a count ("4 containers · api, web, db, worker").
- Shorter texts; the box of named volumes says "Volumes with data".
- The `⋯` button is an icon.
- The pull select shows the host and the engine as the daemon names them.

## Surprises / notes

- `x-show` draws on the next frame, so a browser check must wait for a line before it reads it.
- "used by N objects" counts containers and images that are built on an image.
