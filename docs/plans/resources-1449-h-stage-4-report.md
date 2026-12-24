# Stage 4 — The Ports sub-tab — Post-stage report

**Backlog items:** #1457
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-h.md

## Files changed
- `docs/DESIGN-SYSTEM.md`: the "Ports table" entry (before its code); the Resources tab text no longer says a
  sub-tab is disabled until built (Ports is built now).
- `crates/ralphy-daemon/assets/ui/wb-resources-ports.ts` (new): `wbResourcesPorts`, `portAction(pageHost,
  isPageDaemon, port)`, `rowView`, `matching` (search by port), `noteOf`, `copyAddress`.
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html`: the Ports table markup (bindings only); the sub-tab
  buttons lose the `unavailable` binding.
- `crates/ralphy-daemon/assets/ui/main.ts`: registers `wbResourcesPorts`.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css`: the Ports rows.
- `crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs` (new): C4.1–C4.5.
- `crates/ralphy-daemon/ui-tests/index.mjs`, `harness-components.mjs`: import and list.
- `changelog.d/1457.md` (new): feature, topic `machine-load`.

## Gate results
- Narrow checks while working (operator ruling): the five new tests pass; `wb-resources*.test.mjs` and
  `shared-replies.test.mjs`: 49 pass; `tsc` (typescript 7.0.2), `oxlint --deny-warnings`, `oxfmt --check`:
  clean; `changelog --check`: 0.
- Verify script (full `gate --fast` + proofs): run after the commit; its stamp is the parent's to read.
- Browser check on a scratch daemon (`tests/browser/resources/wb_ports_1457.py`): 8/8; screenshot
  `.ralphy/screenshots/1457-06-ports.png` compared with `06-ports.png` (same columns, tags and one action per
  row; the sample has no console or container, so no icon).

## Acceptance criteria audit
- [x] C4.1 `a local page offers Open for a port of its own daemon`
- [x] C4.2 `a remote page offers Copy address and no Open` (tunnel host, and a peer's machine)
- [x] C4.3 `the search keeps matching ports`
- [x] C4.4 `a process name is text`
- [x] C4.5 `an unknown pid shows a dash with its reason`

Red, one production mutation each, only that test failed:
- red: wb-resources-ports.ts href `http://127.0.0.1:` fails a local page offers Open for a port of its own daemon
- red: wb-resources-ports.ts `portAction` ignores the loopback host fails a remote page offers Copy address and no Open
- red: wb-resources-ports.ts `matching` returns every row fails the search keeps matching ports
- red: wb-resources-ports.ts name strips tags fails a process name is text
- red: wb-resources-ports.ts unknown cell drops the reason fails an unknown pid shows a dash with its reason

## Decisions
- **"Copy address" copies `address:port`; an any-address socket (`0.0.0.0`, `::`) copies `localhost:<port>`,
  and an IPv6 address is bracketed.** Rejected: the raw `0.0.0.0:<port>`, which no client can dial.
- **`DetailFrame` is a union by `view`** (`PortsFrame | NotPortsFrame`), so `rows` is typed `PortRow[]` for
  `ports` and `TopRow[]` for the others without a cast. Rejected: one `rows` of both types, which breaks the
  Top table's types.
- **One note rule for both tables** (`tableNote` in `wb-resources-top.ts`) and one `showMachineConsole`, so the
  Ports table does not copy the Top table (jscpd).

## Deviations from plan
Consequences (no design choice):
- `crates/ralphy-daemon/assets/ui/wb-resources.ts`: the Ports sub-tab is enabled and sends view `ports`;
  keeps the last `ports` frame of each machine; `portsOn()`.
- `crates/ralphy-daemon/assets/ui/wb-resources-top.ts`: exports `belongsCell`, `tableNote`, `showMachineConsole`
  (the Top table calls them); types take `NotPortsFrame`.
- `crates/ralphy-daemon/assets/ui/wb-machine-wire.d.ts`: view `ports`, `PortRow`, `PortsFrame`, `NotPortsFrame`.
- `crates/ralphy-daemon/assets/ui/detached-resources-main.ts`: registers `wbResourcesPorts` for the popup.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `SHELL_FAMILY` lists the new module (the source pin).
- `tests/browser/resources/wb_ports_1457.py` (new): the manual browser check the stage block asks for.

## Surprises / notes
- A debug build of `ralphy-cli` embeds the assets: rebuild before the browser check.
- The same port appears once for each address (for example `135` on IPv4 and IPv6), as the daemon sends it.

## Noticed, not touched
- None.
