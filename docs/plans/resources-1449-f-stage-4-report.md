# Stage 4 — The Performance sub-tab and the load summary's disks and network — Post-stage report

**Backlog items:** #1455
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-f.md

## Files changed

- `docs/DESIGN-SYSTEM.md`: the entries `### Large chart` and `### Stat row`
  (written first, from `03-performance.png` and `04-performance-24h.png`),
  their row in the component table, and the Resources tab entry now lists
  disks and interfaces and says `Every 1 s`.
- `crates/ralphy-daemon/assets/ui/wb-resources-performance.ts` (new): pure
  functions of the kept `machine.detail` frames: `keep` (5 minutes of
  frames, and the history), `rangesOf`/`rangeShown` (1 h and 24 h only for
  CPU and memory; a fallback to 60 s), `deviceRows` (disk and interface rows
  with sparklines), `headOf`, `largeChart` (60 s / 5 min from the page's
  frames; 1 h = the daemon's hour then the page's frames; 24 h = two series
  Mean and Peak; disks Read/Write and interfaces Received/Sent in KB/s),
  `stats` (CPU, memory, disk, interface), `uptimeText`.
- `crates/ralphy-daemon/assets/ui/wb-resources.ts`: `follow()` holds one
  `detail` channel for the active Resources tab and moves its view with the
  sub-tab; `take`, `readingsOf`, `selected`, `everyText`, `mainShown`,
  `mainTitle`/`mainModel`/`mainUnit`, `ranges`/`setRange`, `stats`,
  `drawChart` (a large chart per holder, made again when its series change).
  `setSubTab` now takes every sub-tab (the buttons of Top consumers and Ports
  stay disabled). `ItemKey` is re-exported from the new module.
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html`: `x-effect="follow()"`,
  the rhythm bound to `everyText()`, `.resources-main` with the head, the
  range buttons `.resources-range`, `.resources-chart` and the stat row
  `.resources-stats`.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css`: the large chart,
  the stat row, and the `.is-text` summary row (no bar).
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts`: `rateParts`,
  `upDownText`, `networkSum`, the summary rows Disk (fullest volume: full %
  and free space) and Network (sum of every interface, sent and received);
  `toggleSummary` opens a `detail` channel on the `summary` view and closes
  it with the summary; `summaries`; `workbench:machine-open` now opens the
  Resources tab of that machine (P9); `openSummary` removed (no caller).
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html`: `:class="row.cls"`.
- `crates/ralphy-daemon/ui-tests/wb-resources-performance.test.mjs` (new): C4.1–C4.8.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports it.

## Gate results

- `node --test crates/ralphy-daemon/ui-tests`: 2210 pass, 0 fail.
- `tsc --noEmit`, `oxlint`, `oxlint --type-aware`, `oxfmt --check`,
  `html-validate`, `stylelint`, `markdownlint` (two docs), `jscpd` against
  `main`, `xtask ui-copy --check`, `xtask oversized --check`: clean.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2186 passed, 2
  skipped, none on a retry.
- `cargo nextest run -p xtask --locked --retries 2`: 301 passed.
- `gate --fast` and the proofs: the verify script's stamp.

Red, one production mutation each, run over the whole UI suite; only the
named test failed:

- red: wb-resources-performance.ts disk chart series `kib(d?.read)` -> `kib(d?.write)` fails selecting an item shows its large chart and numbers
- red: wb-resources-performance.ts `RANGES.filter((r) => isTotal(item) || r.ms <= KEPT_MS)` -> `RANGES.filter(() => true)` fails the range buttons offer 1 h and 24 h only for CPU and memory
- red: wb-resources-performance.ts `day[mean], day[peak]` -> `day[peak], day[mean]` fails the 24 h chart draws the mean and the peak of each minute
- red: wb-resources-performance.ts unknown stat value `DASH` -> `"0"` fails an unknown value shows a dash with its reason as tooltip
- red: wb-machine-store.ts `percent > fullest.percent` -> `<` fails the summary shows the fullest disk and the network
- red: wb-resources.ts `performance: "Every 1 s"` -> `"Every 5 s"` fails each view says how often it updates
- red: wb-daemon-subscriptions.ts `setView` always returns before sending fails the detail subscription follows the sub-tab
- red: wb-machine-store.ts `resourcesTabOf(e.detail.daemon)` -> `resourcesTabOf(null)` fails a machine attention request opens the Resources tab

## Acceptance criteria audit

- [x] C4.1 a click on a disk shows its large chart (Read and Write), its
  name and model, busy %, read and write speed and free space.
- [x] C4.2 CPU and memory offer 60 s, 5 min, 1 h, 24 h; a disk or an
  interface 60 s and 5 min; a disk chosen while 24 h is on shows 60 s.
- [x] C4.3 the 24 h chart has the series Mean and Peak, one point a minute,
  a minute not known is a gap; scale 0 to 100.
- [x] C4.4 a `null` value is `—` with its reason as the title (row and
  cell), never `0`.
- [x] C4.5 the summary opens a `detail` channel `{daemon: null, view:
  "summary"}`, shows `Disk C:` `75 %` `128.0 GB free` and `Network`
  `↑ 8.0 KB/s · ↓ 12.0 KB/s`; closing the summary closes the channel.
- [x] C4.6 Performance says `Every 1 s`; the summary `every 5 s`.
- [x] C4.7 one `detail` channel `{daemon: null, view: "performance"}`; a
  move to another sub-tab sends a `view` frame; closing the tab closes it.
- [x] C4.8 `workbench:machine-open` opens `resources:<key>` with its title.
- [x] C4.9 `### Stat row` in DESIGN-SYSTEM.md.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-machine-wire.d.ts` (new) — cause: the
  500-line cap; the `machine.detail` types put `wb-machine-store.ts` at 501
  lines. Types only, the shapes of Stage 3's frame.
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` — cause: the
  page reaches its socket only through `window.WBDaemon`;
  `subscribeMachineDetail(daemon, view, onDetail)` returns `{ setView, close }`
  with the payload and frame the one-way door fixed. `subscribeMachine` now
  shares a private `machineChannel` with it (one rule).
- `crates/ralphy-daemon/assets/ui/wb-daemon.ts` — cause: the daemon door
  hands `subscribeMachineDetail` to the page, as it does `subscribeMachine`.
- `crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs` — cause: its
  test "machine-open opens the load summary of that machine" pinned the
  behavior P9 replaces; removed, C4.8 replaces it.
- `docs/design-system/machine-meter.md` — cause: it said the summary has no
  disk or network row; now it describes them.

## Decisions

- **The tab's `detail` channel follows the active tab**: open while a
  Resources tab is the active canvas tab, closed when another tab comes to
  the front or the tab closes; a switch between two machines' tabs closes one
  and opens the other. Rejected: one channel per open tab — a hidden tab
  draws nothing, so its 1 s reads would cost with nothing on screen
  (ADR-0107 D8: the reads follow what is on screen).
- **Top consumers and Ports hold the `summary` view until G and H** give
  them their own views (`SUB_TAB_VIEW` in `wb-resources.ts`). Rejected:
  sending `top`/`ports` — the daemon ignores a view frame it does not know
  and would keep reading the performance metrics every second. Rejected
  too: closing the channel — the door keeps one channel across sub-tabs.
- **The free space of a disk** is known only when the frame lists one disk:
  then it is the sum of the volumes' free space. With several disks it is `—`
  with "Known for each volume, not for each disk". The disk names (`Disk 0`,
  `sda`, `disk0`) do not name a volume on any system, so no match is made in
  the ADE.
- **A network sum is unknown when one interface's rate is**, with that
  interface's reason; a partial sum would show less than the truth.
- **The list's CPU and memory stay the store's meter** (Stage 1); the large
  chart and the stat row read the 1 s `detail` frames.
- **Sparklines**: a disk draws its busy %; an interface its received rate as
  a share of the highest in the window (the sparkline scale is 0 to 100).
- The `timed_out` text stays "The read took too long" (the stage block names
  none).

## Surprises / notes

- The test helper `withLocals` of `wb-resources.test.mjs` has no `set` trap,
  so a method run through it (`select(item.key)`) writes to the locals, not
  the component. The new test file's copy forwards writes.
- A disk's busy % on macOS is unknown, so its sparkline is empty there.
- The changelog fragment `changelog.d/1455.md` still names only CPU and
  memory; Stage 5 or the parent may widen it.

## Noticed, not touched

- `changelog.d/1455.md`: the sentence predates disks, network and the large
  chart.
