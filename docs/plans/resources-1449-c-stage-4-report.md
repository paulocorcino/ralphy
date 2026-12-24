# Stage 4 — The header meter and the load summary in the ADE — Post-stage report

**Backlog items:** #1452 (ADE)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-c.md

## Files changed

- `crates/ralphy-daemon/assets/ui/wb-daemon.ts` - (refactor commit `ae13cb711`) the spawn call and the
  run-verb wiring move out (390 lines); `createSpawn`, `wireRunVerbs` are built here, and the door
  returns `subscribeMachine`.
- `crates/ralphy-daemon/assets/ui/wb-daemon-spawn.ts` - (new, refactor commit) `createSpawn`,
  `wireRunVerbs`, `ACTION_TO_VERB`.
- `crates/ralphy-daemon/assets/ui/wb-channels.ts` - `ChannelKind` gains `"machine"`.
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` - `channelSubscription(kind, handlers,
  open = {})` sends `open` as the channel's payload; `onPush(frame, inner)`; new
  `subscribeMachine(level: MachineLevel, onMeter)` reads the `machine.meter` payload through `socketFrame`.
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` - (new) the store `machine`: the wire types
  (`MeterEntry`, `MeterFrame`, `UnknownReason`), the pure helpers (`barLevel`, `reasonText`,
  `meterTitle`, `summaryRows`, ...), `watch()` (one channel per page), `take(frame)`, and the view
  methods the two parts call with their header `g` (`meterShown`, `cpuFill`, `cpuLevel`,
  `toggleSummary`, `summaryShown`, `summaryRows`, ...).
- `crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html` - (new) the meter button, last item of
  `.env-group`; `x-init="$store.machine.watch()"`.
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html` - (new) the summary, after `.env-group`
  inside `.env-block`.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - (new) `machine-meter-*`, `machine-summary-*`.
- `crates/ralphy-daemon/assets/ui/index.html` - the stylesheet link after `13-notes.css`, and the two
  part markers.
- `crates/ralphy-daemon/assets/ui/main.ts` - `Alpine.store("machine", machineStore({ messages }))`.
- `crates/ralphy-daemon/assets/ui/wb-fleet.ts` - `fleetGroups`: `if (self) ensure("local", ...)`.
- `crates/ralphy-daemon/ui-tests/wb-machine-meter.test.mjs` - (new) C4.1 to C4.6.
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new file.
- `crates/ralphy-daemon/ui-tests/wb-fleet.test.mjs` - the control that pinned "alone, this daemon gets no
  group" is removed; C4.6 now holds the decided rule.
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `wb-machine-store.ts` in `SHELL_FAMILY`.
- `docs/DESIGN-SYSTEM.md` - the row "Machine meter and load summary" (the table is padded again for
  the wider class cell).
- `docs/design-system/machine-meter.md` - (new) the meter, levels, tooltip, summary and reason texts.

## Gate results

- UI suite: 2184 passed, 0 failed. tsc, oxlint, oxlint type-aware, oxfmt: pass.
- `cargo nextest run -p xtask --locked --retries 2`: 301 passed (`markup_bindings` included).
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2154 passed (5 leaky), 2 skipped, no retry.
- `oversized --check`: pass. `gate --fast` runs in the verify script after the commit.

## Acceptance criteria audit

- C4.1 a meter frame sets the two bars and the tooltip: pass ("height: 37%", "height: 38%",
  "CPU 37 % · Memory 6.0 of 16.0 GB").
- C4.2 a high value colors its bar: pass (85 → `is-warn`, 96 → `is-high`).
- C4.3 a click on the meter opens and closes the load summary: pass; the test also checks in the
  assembled `index.html` that the summary is a sibling after `.env-group`, inside `.env-block`.
- C4.4 an unknown value shows a dash with its reason: pass. The check spells the reason
  "not-allowed"; the wire word is `not_allowed` (`machine/wire.rs`), and the test sends that word. It is
  the same check.
- C4.5 one meter channel per page sends its level: pass (two headers, one `channel.open` of kind
  `machine` with `level: "meter"`).
- C4.6 the local header shows with no project and no peer: pass.

## Decisions

- **The meter and the summary are no Alpine component; the store `machine` carries their view
  methods, and the parts call `$store.machine.<method>(g)`.** Rejected: the planned component
  `wbMachineMeter` in `wb-machine-meter.ts`. Both parts sit inside the `x-for` over the headers and
  need its `g`, and the ratchet `markup_bindings::every_markup_binding_names_a_member_or_a_use`
  clears the `x-for` names at each `x-data`: every `g` inside the component failed it (12
  findings). `x-data="wbMachineMeter(g)"` is not read as the component either, so its members then
  fail the second rule of the same ratchet. Changing the ratchet is outside the stage. The pattern
  the parts use is the one `index.html` already uses for the header (`$store.projects.osOf(g)`).
  So `wb-machine-meter.ts`, its `MODULE_COMPONENTS` entry, its `Alpine.data` line, and the `machine`
  type in `globals.d.ts` and `wb-alpine.ts` are not made. The first header's `x-init` opens the one
  channel (`watch()` does nothing after the first call).
- **The open state of each summary is in the store, by daemon id** (`opened`), not in a component:
  the meter and the summary are two elements that must share it.
- **The machine frame is read twice:** `channelSubscription` passes the inner bytes with the decoded
  `PushFrame`, and `subscribeMachine` reads them again through `socketFrame` as a `MeterFrame`.
  Rejected: adding `daemons` to the global `PushPayload` type; it is not a push of channel 0.

## Deviations from plan

- The stage has two commits: `refactor(ade): split wb-daemon.ts by the spawn channel` (`ae13cb711`) and
  the feature commit.
- Files of the list not changed: `wb-machine-meter.ts`, `harness-components.mjs`, `globals.d.ts` (see
  Decisions).
Consequences outside the file list (no design choice):
- `crates/ralphy-daemon/src/tests/run_board.rs` - (refactor commit) the #331 source pin reads
  `wb-daemon-spawn.ts`, where the code moved.
- `crates/ralphy-daemon/ui-tests/harness.mjs` - `machine: machineStore` in `STORES`, the mirror of the
  new `Alpine.store` line of `main.ts`.
- `crates/ralphy-daemon/ui-tests/wb-fleet.test.mjs` - the test that pinned the old local-header rule
  (the plan names it in Order of operations step 4).
- `crates/ralphy-daemon/assets/ui/detached.html` - the `14-resources.css` link:
  `asset_graph::every_shell_links_the_whole_cascade` asks every page to link every stylesheet part in
  order.
- `crates/ralphy-daemon/assets/ui/detached-fence.html` - the same link, for the same ratchet.

## Surprises / notes

- Red runs (each mutation reverted, whole UI suite):
  - `wb-machine-store.ts` `gigabytes` with `toFixed(0)` fails only C4.1.
  - `HIGH_AT = 97` fails only C4.2.
  - `toggleSummary` that always opens fails only C4.3.
  - `reasonText` "not known" for `not_allowed` fails only C4.4.
- The first verify run was red on the gate row `ui-copy` (the reason texts started lowercase, and "GB"
  after "of" read as a title-case word) and on the scope row (the two detached pages were one
  `Deviations` bullet). The reason texts now start with a capital, the tooltip reads
  `Memory — · Not allowed by the system`, and `gigabytesText` gives `16.0 GB` in the shape
  `wb-files-upload.ts` uses for MB. Fixed in a second commit with the same subject.
  - `watch()` with no guard fails only C4.5.
  - `wb-fleet.ts` back to `self && peerList.length > 0` fails only C4.6.
- With no project and no peer, the local header now shows "No projects" under it while the middle of
  the panel shows the "Add a project" notice. Noticed, not touched: `WBFleet.emptyNote` could leave
  the note out for a lone local group.
- The meter has `margin-left: auto`; a peer header that also shows its state glyph (phase D) splits
  the free space between the two. Phase D places the meter next to the glyph.
- Manual browser check of `## End-to-end verification` is not done in this stage.
