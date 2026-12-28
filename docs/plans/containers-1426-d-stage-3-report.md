# Stage 3 — Every host in the Containers tab — Post-stage report

**Backlog items:** #1436
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-d.md

## Files changed

- `crates/ralphy-daemon/assets/ui/wb-containers-hosts.ts` (new): the order of the hosts, the time of the last list of each,
  an engine that another host lists.
- `wb-containers.ts`: reads the joined list (no `local=1`), keeps the ages, one selected row per daemon, engine and ID.
- `wb-containers-view.ts`: the host states and their texts.
- `wb-containers.part.html`, `styles/15-containers.css`: the daemon name, the age of a list, the line of an engine shown
  elsewhere.
- `styles/16-containers-detail.css` (refactor commit): the rules of the detail pane, moved with no change.
- `wb-containers-actions.ts`: an unknown result is shown with no "Could not".
- `wb-containers-logs.ts`, `wb-daemon-subscriptions.ts`: the log open names the daemon, and follows again for another host.
- `wb-containers-wire.d.ts`: `runs_here`, `also_here`, the states `no-answer` and `needs-update`.
- `ui-tests/wb-containers-hosts.test.mjs` (new), `wb-containers.test.mjs`, `wb-containers-page.mjs`, `index.mjs`.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the new hash, same protocol version.
- `tests/browser/containers/hosts_scenarios.py` (new), `wb_containers_1426.py`: scenarios m to o.
- `docs/design-system/container-row.md`, `docs/design-system/detail-pane.md`, `docs/ARCHITECTURE.md`,
  `changelog.d/1436.md`.

## Gate results

The verify script runs after the commit; its result is in the return to the parent. The browser check passed 112/112 with
real Docker and WSL containers. Each new UI test was seen red alone.

## Acceptance criteria audit

- [x] C3.1 `a host with no answer shows the age of its last list`
- [x] C3.2 `an engine shown elsewhere says where`
- [x] C3.3 `each action names the daemon of its container`
- [x] C3.4 `one container name on two hosts is two rows`
- [x] C3.5 `a peer without containers support asks for an update`

## Decisions

- **The age of a list is the time the page last got it**, in the memory of the tab. A host that gave no list since the page
  loaded has no age. Rejected: a time in the reply, which the daemon of the page does not keep.
- **A dirty frame reads the joined list.** The route has no `?daemon=` filter.
- **The rail and the setting hear the switch of this daemon only** (the first row), also when a peer has the view on.

## Differences from mockup 01

- The host header has no connection glyph. The text under it says the state.
- The age reads "Last list 4m ago", from the one function of ages (`ageText`), not "last list 4 min ago".
- The browser check has no WSL host: its peer is a second daemon on Windows, which reaches the same engines. So the check
  shows no engine "shown under" another host; the UI test and the Rust tests of Stage 1 cover it.

## Deviations from plan

- `wb-session-route.ts` and `wb-containers-detail.ts` did not change: they already send the daemon.
- A header shows the daemon name when two hosts have one environment, as the Projects sidebar does.

Consequences, files outside the list:

- `crates/ralphy-daemon/assets/ui/styles/16-containers-detail.css`: the split of `15-containers.css`.
- `crates/ralphy-daemon/assets/ui/index.html`: links the new sheet (in the refactor commit).
- `crates/ralphy-daemon/assets/ui/detached.html`: the same.
- `crates/ralphy-daemon/assets/ui/detached-fence.html`: the same.
- `crates/ralphy-daemon/assets/ui/detached-resources.html`: the same.
- `docs/design-system/detail-pane.md`: names the new sheet.
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: the route `GET /api/containers` with no `local`.
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts`: the log target has `daemon`.
- `crates/ralphy-daemon/assets/ui/wb-fail.ts`: `codeOf`, because the type of a verb reply has no `failure`.

## Surprises / notes

- With the view off on this daemon, the feed of a page still joins the news of the peers (`containers/fleet.rs`), so a
  peer with the view on stays current.
- The browser check now has a `hosts` part that runs alone: `wb_containers_1426.py hosts`.
