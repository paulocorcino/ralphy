# Stage 2 — The Images, Volumes and Networks lists — Post-stage report

**Backlog items:** #1439
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-f.md

## Files changed

The daemon and the engine crate:

- `crates/ralphy-containers/src/counts.rs` (new): the four counts of the containers read. A count
  is waited no longer than `Limits::counts_after` (250 ms) after the container list is done.
- `crates/ralphy-containers/src/aliases.rs` (new): the network aliases of containers, from their
  inspects (at most 64, 8 at a time). The network detail and the Network tab use this one rule.
- `answer.rs`, `lib.rs`, `limits.rs`, `objects.rs`, `objects/detail.rs`, `origin.rs`, `shown.rs`,
  `shown/objects.rs`, `shown/objects/detail.rs`, `shown/origin.rs`, `shown/origin/network.rs`: use
  of the two modules.
- `tests/engine/counts.rs`, `tests/engine/aliases.rs` (new), `tests/engine/main.rs`,
  `tests/engine/origin.rs`; `ralphy-daemon/tests/containers/{main,objects}.rs`: their tests.

The ADE (`crates/ralphy-daemon/assets/ui/`):

- `wb-containers-objects.ts`, `-objects-view.ts`, `-objects.part.html` (new): the three lists.
- `wb-containers-object-detail.ts`, `-object-pane.ts`, `-object-detail.part.html` (new): the pane.
- `wb-containers-sizes.ts` (new): "Measure sizes" of one engine.
- `wb-containers.ts`, `.part.html`: the header with the four lists, `All` and `Unused`.
- `wb-containers-wire.d.ts`, `wb-api.ts`, `globals.d.ts`, `main.ts`, `index.html`,
  `styles/15-containers.css`, `styles/16-containers-detail.css`, `wb-containers-facts.ts`,
  `wb-containers-origin.ts`, `wb-containers-view.ts`.

Tests, checks and documents:

- `ui-tests/`: `wb-containers-objects.test.mjs`, `wb-containers-object-detail.test.mjs` (new),
  `wb-containers-page.mjs`, `harness-components.mjs`, `index.mjs`, the golden replies.
- `src/tests/shell_modules.rs`, `crates/xtask/tests/ratchets/peer_reply_pin.rs`.
- `tests/browser/containers/objects_scenarios.py` (new), `wb_containers_1426.py`, `README.md`,
  `detail_scenarios.py`, `hosts_scenarios.py`, `tabs_scenarios.py`.
- `docs/adr/0105-*.md` (D17: the mount point), `docs/design-system/container-row.md`.

## Gate results

- `cargo nextest run -p ralphy-containers -p ralphy-daemon -p xtask`: 3044 tests, 3042 passed. The
  2 failures were in `xtask` `ui_contract` (a fixture that no test named, and a string compared in
  the page); both fixed, then `-p xtask`: 309 of 309.
- clippy, clippy for Linux, rustdoc with `-D warnings`, fmt: pass.
- `oversized`, `complexity --base main`, `ui-copy`, `lint/gate.py added`: pass.
- tsc, oxlint (also type-aware), oxfmt, stylelint, html-validate, jscpd, typos, taplo,
  markdownlint: pass.
- `node --test ui-tests`: 2398 of 2398.
- Browser check `wb_containers_1426.py`, all scenarios: 196 of 196. Docker and WSL containers hold after it what they
  held before.

## Acceptance criteria audit

- [x] C2.1 `the header counts the four lists`
- [x] C2.2 `Unused keeps what no container uses`
- [x] C2.3 `Measure sizes fills the sizes of each engine`
- [x] C2.4 `an image shows its layers and what uses it`
- [x] C2.5 `a network shows each container's address`

## Deviations from plan

Files outside the list of the stage:

- `wb-containers-object-detail.ts`, `-object-pane.ts`, `-sizes.ts`: the list and the pane are two
  Alpine components, because a binding outside a component cannot read its members, and one file
  would be over 500 lines.
- `wb-containers-view.ts`, `-origin.ts`, `-facts.ts`: names exported for the lists and the pane.
- `styles/16-containers-detail.css`: the pane of an object shares the styles of the detail pane.
- `crates/ralphy-containers/`, `docs/adr/0105-*.md` and the daemon tests: the plan names them.
- `tests/browser/containers/`: the browser check of the lists. The older scenarios now name the
  pane of a container for its Close button, and the `Running` and `All` control by its own class,
  because the page has a second pane and a second `All`.

Choices that the brief did not fix:

- Volumes and networks are in name order. An engine gives them in no order, and the rows moved at
  each read. Images keep the order of the engine.
- The pane of an image has no rebuilt Dockerfile and no "Context" or "Source" rows. It has no
  Pull or Remove button: Stages 3 and 4.
- No changelog fragment: the plan gives it to Stage 4.

## Surprises / notes

- **The containers read is slower by about 110 ms on this machine.** `GET /api/containers?local=1`,
  30 warm reads, Docker 28.1.1 and WSL containers, two runs: median 20 and 21 ms before, 139 and
  126 ms after; maximum 35 ms before, 187 ms after. All four counts were there in 30 of 30 reads.
  The cost is the image list of Docker (`/images/json`, about 95 ms here); volumes and networks
  take 2 to 3 ms. A slow engine holds the read at most 250 ms longer. A kept image count that the
  events make stale would remove the cost; it is not built.
- The aliases of a neighbor cost one inspect for each neighbor on the Network tab.
- A measured size of an empty volume shows `0 KB`, as the memory formatter writes it.

## After the report

The parent ruled out the cost in the containers read. The containers read has no counts again.
`GET /api/containers?kind=counts` answers them, and the page asks for them after it shows the
containers (`wb-containers-counts.ts`, ADR-0105 D21). `counts_after` is gone. On a phone each
container of a network is a card in the pane.
