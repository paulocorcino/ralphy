# Stage 5 — The detached Resources popup and the measured cost — Post-stage report

**Backlog items:** #1455
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-f.md

Two commits: `refactor(daemon): split the shell list and the page constants out`
(no behavior change), then `feat(ade): the Resources tab detaches into a popup
window (#1455)`.

## Files changed

- `crates/ralphy-daemon/src/assets.rs`: `Shell` moved out (refactor commit),
  `mod shell; pub(crate) use shell::Shell;`; the test
  `a_page_is_served_at_its_route_and_never_at_its_file_name` gains `/resources`
  and `/detached-resources.html`.
- `crates/ralphy-daemon/src/assets/shell.rs` (new): `Shell` and its `impl`;
  `Shell::Resources`, route `resources`, file `detached-resources.html`; `ALL`
  has four pages. The CSP (`routes/headers.rs`), `embedded_path` and
  `swept_ui_assets` read `Shell::ALL`, so they follow with no change.
- `crates/ralphy-daemon/src/tests.rs`: the page constants moved to
  `tests/pages.rs` (refactor commit), `mod pages; pub(crate) use pages::*;`;
  `mod resources_popup;`.
- `crates/ralphy-daemon/src/tests/pages.rs` (new): `INDEX_HTML`,
  `DETACHED_HTML`, `DETACHED_FENCE_HTML`, `DETACHED_RESOURCES_HTML`.
- `crates/ralphy-daemon/src/tests/resources_popup.rs` (new): C5.1.
- `crates/ralphy-daemon/src/tests/asset_graph.rs`: the page in
  `every_shell_links_the_whole_cascade`, in the sweep floor (`/resources`), in
  `SHELLS`; `RESOURCES_FLOOR` (Alpine, `wb-daemon`, `wb-messages`,
  `wb-machine-store`, `wb-resources`, `wb-chart`) in `each_popup_loads_its_floor`;
  `detached-resources-main.js` in `popup_entries`.
- `crates/ralphy-daemon/src/tests/module_graph.rs`: `ALPINE_ENTRIES` (desk and
  popup); `each_page_starts_from_one_entry_module` covers the fourth page and
  checks each Alpine entry (imports Alpine, starts it once, registers exactly
  its page's `x-data` names); the popup entry's order in
  `each_entry_module_creates_the_instances_before_it_wires_the_page`.
- `crates/ralphy-daemon/assets/ui/detached-resources.html` (new): favicon, the
  stylesheet cascade, a fill style, the part `wb-resources.part.html`, one
  module tag. No inline script.
- `crates/ralphy-daemon/assets/ui/detached-resources-main.ts` (new): messages,
  `createDaemon` (the popup's own socket), the store `machine`,
  `wbResources(liveChartDeps, popupMachine(location.search))`, `Alpine.start()`.
- `crates/ralphy-daemon/assets/ui/wb-resources.ts`: `popupMachine(search)`;
  `wbResources(chartDeps, popup)`: with a `popup` key, `machineKey()` is that
  key and never reads `$store.tabs`; `follow()` asks the store for its meter
  (`watch()`, idempotent); `detachShown()` (false in the popup) and `detach()`
  (`window.open("resources?daemon=<key>", "_blank", "popup,width=1100,height=720")`;
  the tab stays).
- `crates/xtask/src/asset_pins/collect.rs`: `BUILT_PAGES` gains
  `DETACHED_RESOURCES_HTML`.
- `crates/xtask/src/asset_pins/collect/tests.rs`: the expected page list.
- `crates/ralphy-daemon/ui-tests/wb-resources-popup.test.mjs` (new): C5.3, C5.4.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports it.
- `tests/browser/resources/` (new): `wb_resources_popup_1455.py`,
  `measure_daemon_cpu_1455.py`, `README.md`.
- `docs/research/host-resources-0107/windows.md`: the section "The daemon's
  own CPU with Performance open".

## Gate results

- `node --test crates/ralphy-daemon/ui-tests`: 2212 pass, 0 fail.
- `tsc --noEmit`, `oxlint`, `oxlint --type-aware`, `oxfmt --check`,
  `html-validate`, `markdownlint`, `jscpd` against `main` (22 clones, as
  expected), `typos`, `xtask ui-copy --check`, `xtask changelog --check`,
  `xtask oversized --check`, `xtask complexity --check --base main`,
  `cargo fmt --check`, `cargo clippy -p ralphy-daemon -p xtask --all-targets`:
  clean.
- `cargo nextest run -p ralphy-daemon -p xtask --locked --retries 2`: 2488
  passed, 2 skipped, none on a retry.
- `gate --fast` and the proofs: the verify script's stamp.

Red, one production mutation each:

- red: assets/shell.rs `Shell::Resources => "resources"` -> `"resources-page"` fails the_resources_popup_route_serves_its_page (and the two tests this stage extended with the route: a_page_is_served_at_its_route_and_never_at_its_file_name, the_sweep_set_covers_every_asset_we_wrote)
- red: wb-resources.ts `` `resources?daemon=` `` -> `` `resources?machine=` `` fails Detach opens the popup of the same machine
- red: wb-resources.ts drop `if (popup !== null) return popup;` fails the popup subscribes on its own socket

## Acceptance criteria audit

- [x] C5.1 `GET /resources` is 200 with the popup page; `GET /detached-resources.html` is 404.
- [x] C5.2 the popup page loads its floor of modules.
- [x] C5.3 Detach opens `resources?daemon=<id>` in a popup; the main tab stays open and active.
- [x] C5.4 the popup opens its own `detail` channel (and the meter) on its own socket, with no tab store.
- [x] C5.5 the popup's entry creates messages and its daemon door before the store, the component and `Alpine.start()`.
- [x] C5.6 the research file holds the measured CPU with Performance open.
- [x] Manual: `wb_resources_popup_1455.py` ran once against a scratch daemon: 13/13
  pass (the popup keeps receiving frames, 14 in 5 s, while the main window
  switches tabs). Screenshots `.ralphy/screenshots/1455-03-performance.png` and
  `1455-07-detached.png` (not committed) for the operator to compare.
- [x] Measured (release build, scratch daemon, its PID, 60 s each, two runs):
  no page 0.00–0.08 % of one logical processor; Performance open 0.18–0.39 %
  of one logical processor (0.015–0.033 % of the machine).

## Decisions

- **Two pages start Alpine.** `each_page_starts_from_one_entry_module` said
  only `main.ts` starts Alpine. The plan's popup starts Alpine with
  `wbResources`, so the rule is now a list, `ALPINE_ENTRIES` (desk, popup);
  each entry is checked as `main.ts` was, and every other module still may
  not call `Alpine.start/data/directive`. Rejected: a popup with no Alpine
  that drives the markup by hand — the part is Alpine bindings.
- **The URL key is the daemon key.** `resources?daemon=local` for this
  machine, the peer id for a peer; a missing or empty `daemon` reads as
  `local`. Rejected: putting the machine's name in the URL — a name is
  content (the plan: "an id is not content").
- **Each Detach opens a new window** (`_blank`). Rejected: one named window
  per machine — `window.open` on an open name reloads that popup and drops
  its kept frames.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` — the Detach button
  was `disabled`; it gets `x-show="detachShown()" @click="detach()"`, the
  binding of the Detach behavior the stage adds (consequence of
  `wb-resources.ts`).
- `changelog.d/1455.md` is not in this stage's file list, so it is unchanged:
  its sentence still names only CPU and memory. The parent decides.

## Surprises / notes

- A scratch daemon with no `daemon.toml` shows the first-run setup page over
  the desk; the browser check writes a `daemon.toml` (as the fleet checks do).
- On a named scratch daemon the desk logs one `401` for `/api/setup` at load;
  it is not from this stage, and the check ignores `401` on the desk only.
- Noticed, not touched: `tests/browser/README.md` has a table of folders and
  does not list `resources/`. The popup's window title is
  `Ralphy · Resources`; the mockup `07-detached.png` shows the machine's name
  there, which the popup cannot read without the projects store. In the
  screenshots the 60 s chart of a fresh daemon labels its x axis in 200 ms
  steps and does not fill its width until it has a minute of data (Stage 4's
  chart).
- A CPU measurement that waits with `time.sleep` in a Playwright script read
  less than one that waits with `page.wait_for_timeout`, and could not show
  that frames reached the page; the script uses the second.
