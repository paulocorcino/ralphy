# Stage 2 — The list lives: updates, CPU and memory, the machine meter — Post-stage report

**Backlog items:** #1429, #1430
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-b.md

## Files changed

- `wb-channels.ts`: the kind `containers`.
- `wb-daemon-subscriptions.ts`, `wb-daemon.ts`: `subscribeContainers` and its export. A channel subscription now tells its
  owner when the daemon or the socket ends the channel (`onClosed`).
- `wb-containers-wire.d.ts`: the frames `containers.dirty` and `containers.load`.
- `wb-containers.ts`: the channel while the tab is in front, one read at a time, the load by daemon, the host load and the Live mark.
- `wb-containers-view.ts`: the CPU and memory cells of a row and `hostLoadText`. `hostsView` takes the sidebar groups and the
  loads in one object.
- `wb-containers.part.html`, `styles/15-containers.css`: the two columns, the host load, the Live mark. A narrow tab hides the
  ports and the status.
- `ui-tests/wb-containers-live.test.mjs`, `index.mjs`: one test for each check.
- `docs/design-system/container-row.md`, `changelog.d/1429.md`.

## Gate results

The verify script runs once, after this commit; its stamp holds the result. Before the commit: the UI tests (2316 pass),
`tsc`, `oxlint`, `oxfmt`, `stylelint`, `html-validate`, `typos`, `jscpd`, `oversized`, `ui-copy` and `lint-added` passed.

## Acceptance criteria audit

C2.1 to C2.6 are met by the tests the plan names. Each was seen red under one mutation that fails no other UI test; the
commit body names them.

## Decisions

- **A hidden page keeps the channel for 30 s.** The plan says to use the rule of the Resources tab for a page that is hidden
  for a moment, but that tab has no such rule: its `detail` channel follows the active tab only. ADR-0105 D14 reads the load
  only while the view is visible, so the channel closes after 30 s hidden. The next time the page is shown, it opens again and
  the list is read. Rejected: closing at once (every look at another app would end the watch and search again); never closing
  (the daemon would sample for a page that nobody sees).
- **The load is kept only while the channel is open,** so a tab that comes back shows `—` until the first frame, not old
  numbers.
- **The CPU bar has no warning color.** A percent of one core is not a share of the machine.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-machine-load.ts`: consequence. The memory text of a row (`212 MB`) is the one the Top
  consumers table already had; it moved here as `memorySize`, so there is one rule.
- `crates/ralphy-daemon/assets/ui/wb-resources-top.ts`: consequence. It reads `memorySize` from there.
- `globals.d.ts` is not changed: `WBDaemon` takes its type from `wb-daemon.ts`.
- `ui-tests/wb-containers.test.mjs`: one call follows the new argument of `hostsView`. No assertion changed.

## Surprises / notes

- For the browser check of Stage 3, the differences from mockup 01 that are kept: the CPU is `3.2 %` with a space, as the
  rest of the page writes it; the bar of a busy container is not amber; the host load is one plain text with memory to one
  decimal (`Mem 3.1/31.9 GB`); the Live mark counts the hosts of the reply, which is 1 in this phase.
- A narrow tab follows mockup 09: name, CPU and memory only.
