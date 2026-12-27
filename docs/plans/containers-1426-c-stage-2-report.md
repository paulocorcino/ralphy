# Stage 2 — The detail pane: Overview, Logs and the phone layout — Post-stage report

**Backlog items:** #1431
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-c.md

## Files changed

In `crates/ralphy-daemon/assets/ui/`:

- `wb-containers-detail.ts`, `wb-containers-detail.part.html`: new. `wbContainersDetail`: header, tabs, Overview.
- `wb-containers-logs.ts`: new. `wbContainersLogs`: the `logs` channel, the lines as text nodes, Follow and Time.
- `wb-containers-log-lines.ts`: new, pure. The ring of 5,000 lines and `reportsError`.
- `wb-containers.ts`: the selection, `rowClass`, and the events to the pane.
- `wb-containers.part.html`: a row is a button; the section hears `workbench:containers-deselect`.
- `wb-containers-view.ts`: `EngineView.id`; `stateText` is exported.
- `wb-containers-wire.d.ts`: the detail reply and the log frames.
- `wb-daemon-subscriptions.ts`, `wb-daemon.ts`: `subscribeContainerLogs`.
- `wb-api.ts`: `GET /api/containers/detail?id`.
- `globals.d.ts`: the types of the five `workbench:containers-*` events.
- `index.html`, `main.ts`, `styles/15-containers.css`: the wrapper and the marker, the components, the layout.

Elsewhere:

- `crates/ralphy-daemon/src/tests/shell_modules.rs`: two modules.
- `crates/ralphy-daemon/ui-tests/`: `wb-containers-detail.test.mjs`, `wb-containers-logs.test.mjs`, barrel, harness list.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the detail types and the new hash, at version 7.
- `docs/DESIGN-SYSTEM.md`, `docs/design-system/{detail-pane,container-row,segmented-control}.md`.

## Gate results

Before the commit, all passed: tsc, oxlint (also type-aware), oxfmt, stylelint, html-validate, typos, jscpd, fmt, taplo,
clippy (daemon, xtask), complexity, oversized, ui-copy, lint-added, the xtask tests. The verify script runs after this commit;
its stamp holds the result.

## Acceptance criteria audit

C2.1 to C2.7: met by the UI tests the plan names. Each new test was seen red alone among the containers UI tests.

Not checked in a browser: the grid, the `display: contents` of the list's element, and the phone layout. Stage 5 does it.

## Decisions

- **The pane is a component beside the list, not inside it.** A part cannot name a part, and a component reads only its own
  members (ADR-0073 D4, and the `markup_bindings` ratchet). So the two talk with events (D5): `containers-select`, `-listed`,
  `-holding`, `-deselect`, and `-tail` from the pane to the Logs tab. Rejected: an Alpine store (a new module for one reader);
  the pane's markup in the list's part (the plan asks for its own part).
- **`select` carries `holding`**, because a pane that Alpine starts after the list's first effect did not hear the first one.
- **A log channel is not opened again after the daemon closes it**, or the whole log would come twice. It opens again when a
  container whose log ended runs again.
- **A list that is read again reads the detail again.** The detail has no frame of its own.
- **The words of "Errors"** are `error`, `fatal`, `panic` and `exception`, anywhere in the line, and every line of stderr.
  Only a line with a word or from stderr gets the danger color.

## Deviations from plan

- `wb-containers.part.html` holds no marker of the pane: `index.html` names both parts inside a new `.containers-view`.
- `crates/ralphy-daemon/assets/ui/wb-containers-view.ts`: consequence. The pane needs the engine's ID and the texts of an engine that cannot be read.
- `docs/design-system/container-row.md`: consequence. The row is now a button with a selected state.
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` and `index.mjs`: the harness lists the plan names.
- The query of the narrow list is now on the list's width, not the window's (`@container containers-list`).
- One test more than the checks: `the pane asks for a log only on Logs while the tab is in front`, and two for the end of a
  log and for Follow.

## Surprises / notes

- The mockup's text filter and copy button of Logs are not built: neither the issue nor the plan asks for them. The same for the
  image size and "built … ago".
- Stage 3 puts its action buttons in the header of `wb-containers-detail.part.html`. An action there calls a member of
  `wbContainersDetail` only.
- `docs/ARCHITECTURE.md` §7 still calls the detail route and the log frames planned (Stage 1's note); it is not in this stage.
