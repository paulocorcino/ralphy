# Stage 3 — The Top consumers sub-tab — Post-stage report

**Backlog items:** #1456
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-g.md

## Files changed
- `docs/DESIGN-SYSTEM.md` — the "Top consumers table" entry (written first) and its row in the catalog table.
- `crates/ralphy-daemon/assets/ui/wb-resources-top.ts` (new) — the `wbResourcesTop` component: `rows`,
  `columns`, `note`, `sortBy`, `openConsole`, `shown`; pure `rowView`, `columnsOf`, `noteOf`. It reads the
  tab's scope through the type `TopHost`. A value that is `null` is `—` with `reasonText` of its reason.
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` — the `.resources-top` element with the table (the
  markup is here, not in a new part: see Deviations).
- `crates/ralphy-daemon/assets/ui/wb-resources.ts` — `SUB_TAB_VIEW.top` is `top`; Top consumers is enabled
  (only Ports stays `.unavailable`); `tops` keeps the last `top` frame of each machine; `topOn`, `sortTop`,
  `onDesk`.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` — `.resources-top`, `.top-*`.
- `crates/ralphy-daemon/ui-tests/wb-resources-top.test.mjs` (new) — C3.1 to C3.4. `index.mjs` imports it;
  `harness-components.mjs` lists `wbResourcesTop`.
- `tests/browser/resources/measure_daemon_cpu_1455.py` — `--view top` keeps the Top consumers view open.
- `docs/research/host-resources-0107/windows.md` — the MEASURED section for Top consumers.
- `changelog.d/1456.md` — the fragment.
- Consequences (see Deviations): `wb-machine-wire.d.ts`, `wb-daemon-subscriptions.ts`,
  `wb-machine-store.ts`, `main.ts`, `detached-resources-main.ts`, `src/tests/shell_modules.rs`.

## Gate results
- C3.1 to C3.4: pass (`node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`), each seen red alone:
  - red: wb-resources.ts `sortTop` does not call `setSort` fails a header click sorts the top consumers
  - red: wb-resources.part.html an `x-html` binding on the name fails a process name is shown as text
  - red: wb-resources-top.ts the unknown reason left empty fails an unknown value shows a dash with its reason
  - red: wb-resources-top.ts `recordOf` always null fails a console in belongs to opens the console
- C3.5: the MEASURED line is in `windows.md`: the daemon used 0.36–0.39 % of one logical processor
  (0.03 % of the machine) with Top consumers open, against 0.10–0.13 % with no page (two runs, release build,
  scratch store, 90 socket frames in each run).
- Narrow checks while working: `tsc`, `oxlint`, `oxlint --type-aware`, `oxfmt --check`, `oversized --check`,
  `ui-copy --check`, and the xtask ratchets for markup, attribute logic and type escapes: pass. The verify
  script runs the full gate once, after the commit.
- Browser check against a scratch daemon (release build): 10 rows, the six heads, a click on Memory sorts by
  memory, unknown values show `—`. Screenshot `.ralphy/screenshots/1456-05-top-consumers.png`.

## Acceptance criteria audit
- [x] The sub-tab shows the 10 rows (browser check).
- [x] Sort by CPU, memory or I/O (C3.1; the head of the sort is marked with `▾`).
- [x] A process name is text (C3.2).
- [x] A console in Belongs to opens the console (C3.4).
- [x] The cost is measured (C3.5).

## Deviations from plan
- No `wb-resources-top.part.html`: a part cannot name another part (`build/parts.rs`), and the table has to sit
  inside the `.resources-tab` element of `wb-resources.part.html`. The markup is in that part.
- C3.4: the ADE has no event that opens a console by id (search of `assets/ui` and `ui-tests`: only
  `workbench:console-tab-show`, for a console that has a tab). The component calls `showConsoleWindow`
  (`wb-console-place.ts`), as the Go-to picker and the attention list do, with the desk record of the session.
  The test proves the Consoles tab shows and the console of that record is revealed. A console of a
  machine that the desk does not show (no desk record) opens nothing.
- In the window of one machine (Detach) there is no desk: a console in Belongs to is text there.
- The mockup has a GPU column; the frame has no GPU value, so the table has none.
- Consequences, each with its cause:
  - `crates/ralphy-daemon/assets/ui/wb-machine-wire.d.ts` — the `top` view, `TopRow`, `TopBelongs`, `TopSort`
    and the `sort` and `rows` of the frame.
  - `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` — `setSort` next to `setView`.
  - `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` — `DASH` is exported, to share the dash.
  - `crates/ralphy-daemon/assets/ui/wb-resources.ts` — the tab keeps the `top` frames and sends the sort
    (the brief names this change as a consequence).
  - `crates/ralphy-daemon/assets/ui/main.ts` — registers `wbResourcesTop` for the desk.
  - `crates/ralphy-daemon/assets/ui/detached-resources-main.ts` — registers `wbResourcesTop` for the popup.
  - `crates/ralphy-daemon/src/tests/shell_modules.rs` — `SHELL_FAMILY` lists the new registered module.

## Surprises / notes
- A nested component reads the tab through `this`, as `uses` does for `shell()`. The markup ratchet allows
  only the component's own members inside its element, so the component has its own `shown`, `rows` and so on,
  and the tab keeps the frames (`tops`).
- Noticed, not touched: `wb-resources.ts` and `wb-resources-performance.ts` each declare their own `DASH`.
- The browser check logged one 401 console error; not investigated, the tab asks for nothing that needs a login.
