# Stage 2 — The Origin and Network tabs and Show values — Post-stage report

**Backlog items:** #1437, #1438
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-e.md

## Files changed

In a commit of its own before this one, with no change of behavior:
`refactor(daemon): split the container detail's facts from its component`.

- `crates/ralphy-daemon/assets/ui/wb-containers-origin.ts` (new): the component of the Origin and Network tabs.
- `crates/ralphy-daemon/assets/ui/wb-containers-network.ts` (new): the published ports, networks and neighbors. Pure.
- `crates/ralphy-daemon/assets/ui/wb-containers-reveal.ts` (new): the call of `engine.container.reveal`.
- `crates/ralphy-daemon/assets/ui/wb-port-action.ts` (new): the rule of Open and Copy address, and the clipboard write.
- `crates/ralphy-daemon/assets/ui/wb-resources-ports.ts`: imports that rule.
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`, `wb-containers-detail.part.html`: the two tabs and their
  markup, Show values, "Open :port".
- `crates/ralphy-daemon/assets/ui/wb-containers-facts.ts`: what Overview writes with and without the values.
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts`, `globals.d.ts`, `wb-api.ts`, `main.ts`: types and wiring.
- `crates/ralphy-daemon/assets/ui/styles/16-containers-detail.css`: the cards and tables of the two tabs.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: the new component module.
- `crates/ralphy-daemon/ui-tests/`: two new test files, the page of the pane, the harness lists and the barrel.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the new types and hash, same peer protocol version.
- `docs/design-system/detail-pane.md`: the origin card, the lost line, the network tables, the shown values.

## Gate results

The verify script runs after the commit; its result is in the return to the parent. Before the commit these were green:
the UI tests (2371), `tsc`, both `oxlint` runs, `oxfmt`, `stylelint`, `html-validate`, `ui-copy`, the xtask tests, clippy of
the daemon, `complexity`, `oversized`, `lint-added`, `typos`, `jscpd`, the format and markdownlint of the design page. No
real engine and no browser was used.

## Acceptance criteria audit

- [x] C2.1 `Origin opens the compose file of a project`
- [x] C2.2 `a container with no source shows what was rebuilt`
- [x] C2.3 `shown values go when the container changes`
- [x] C2.4 `Open shows only on a loopback page of the same daemon`
- [x] C2.5 `Copy address gives the published address`

## Decisions

- **One component for both tabs.** Both show one read of the origin, so `wbContainersOrigin` has both, and
  `wb-containers-network.ts` is a pure module. Two components needed a spread into `component(...)`, which the markup ratchet
  cannot read, or the same members twice.
- **The daemon of the page is the first row of the list**, not a `daemon` of `null`: the list names this daemon by its ID.
- **Open and Copy address** also look at the port inside the container: `14330 -> 1433` is SQL Server, so it has no "Open".
  IPv4 and IPv6 of one published port are one row. The rows are by the port of the host, so "Open :port" is the lowest one.
- **The copied address** follows the rule of the Ports sub-tab: a port for any address, on a loopback page of the same daemon,
  is `localhost:<port>`; a port published on `127.0.0.1` stays `127.0.0.1`.
- **A shown value** also goes when the Containers tab leaves the front (after the 30 s of a hidden page, or at once when the
  tab is closed), on Back and when the container cannot be read.
- **The peer pin keeps version 7:** the types are of a new route and a new verb. An older peer answers the route 404 and the
  verb `unknown verb`, and the page says that it could not read.
- **Not built from the mockups:** "Show in Files", the source and revision of the image, the state dot of a neighbor and the
  port of a neighbor (the reply does not have them), and "Open in editor" of a rebuilt file (ruled out by the stage).

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-containers-facts.ts`: split from `wb-containers-detail.ts`, which was near the size limit.
- `crates/ralphy-daemon/assets/ui/wb-containers-reveal.ts`: new, so that the detail component keeps its size.
- `docs/ui-copy-rules.json`: `Dockerfile` joins the proper nouns, for the button "Open Dockerfile".

Listed files that did not change or were not made:

- `wb-containers-origin.part.html` and its marker in `index.html`: the two tabs are inside the `<aside>` of the pane, which is
  whole in `wb-containers-detail.part.html`, and a part cannot name a part. The markup is in that part (now about 270 lines).

## Surprises / notes

- `changelog.d/1437.md` is left to Stage 3, whose file list has it.
- The tabs are Overview, Logs, Origin, Network; Stage 3 puts Stats after Logs.
- A test of the pane brings the Containers tab to the front with `page.front()` and nests the component with `page.nest()`
  (`ui-tests/wb-containers-page.mjs`).
- Every list of the engine reads the origin again while Origin or Network shows; the read asks the engine for the history
  and the changes.
- The browser check of the two tabs is Stage 3's: no page was opened in this stage.
