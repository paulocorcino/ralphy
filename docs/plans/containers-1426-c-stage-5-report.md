# Stage 5 — Shell opens a tab that the desk does not keep — Post-stage report

**Backlog items:** #1435
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-c.md

## Files changed

A split commit comes first and changes no behavior: `wb-tabs-store.ts` by the close of a tab (`wb-tabs-store-close.ts`).

- `wb-console-ephemeral.ts`: new. `isEphemeral`, the one test, and `createEphemeral`: open a shell, show one that still runs, end it.
- `wb-session-route.ts`: `engine_shell` in the open of a console.
- `wb-console-spawn.ts`, `wb-console-api.ts`, `wb-console.ts`: the window of a shell, and the member `openShell` of `WBConsole`.
- `wb-desk-folds.ts`, `wb-desk-restore.ts`, `wb-desk.ts`, `wb-desk-records.ts`: the desk adopts no shell and records none; the load
  shows it in a tab.
- `wb-console-{place,dormancy,title}.ts`, `wb-stage-{chrome,fence-list}.ts`: a shell is never on the canvas, never sleeps, and has no
  rename, no title menu and no fence.
- `wb-tabs-store{,-close,-view}.ts`: a tab can carry `end`. Its close calls it, and the browser does not store that tab.
- `wb-containers{,-actions,-detail}.ts`, `wb-containers-detail.part.html`: the Shell button.
- `styles/15-containers.css`: the two layout faults that the browser check found.
- `globals*.d.ts`, `wb-types.d.ts`, `wb-shell-types.d.ts`, `wb-window-state.ts`, `wb-containers-wire.d.ts`: the types.
- `src/tests/families.rs`; `ui-tests/`: `wb-console-ephemeral.test.mjs` (new), the actions and the member list.
- `docs/design-system/{tab,detail-pane,container-row}.md`, `changelog.d/1431.md`.
- `tests/browser/containers/`: `detail_scenarios.py` (new), `wb_containers_1426.py`, `README.md`.

## Readers of the session list and writers of a desk record

Readers of `/api/sessions`:

| Reader | A shell there |
| --- | --- |
| `wb-desk-folds.ts` `reconcileDesk` (restore) and `placeholderSession` (through it) | filtered by `isEphemeral` |
| `wb-desk-restore.ts` | `isEphemeral` picks the shells for `showShell` |
| `wb-desk-converge.ts` (a window with no record) | works on `pageWindows`, which has no shell |
| `wb-console-feeds.ts` (dots, revive), `wb-consoles-view-*.ts`, `wb-console-deactivate.ts` | match by `record`; a shell has none, and a plain console has no dot |
| `wb-console-checkout.ts`, `wb-projects-live.ts` | match by project; a shell has `~` |
| `wb-attention.ts` | matches by the request; a shell makes none |
| `sessionRowFor` | asks for the session of one window; it adopts nothing |

Writers of a window record, all through `wb-desk-records.ts`: `createRecord` (from `recordBirth` and the converge) and `setWin` (from
the title, the sleep, the checkout, the fence, the drag, the size, maximize and lock). Both return for a shell. `recordLeft` and the
`remove` of a record are reached only for a window of `pageWindows` or of the desk.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

C5.1 to C5.5: met by the tests the plan names. Each new test was seen red under the mutation that the commit body names.

Browser check: `wb_containers_1426.py`, `66/66 checks passed` on the last code. The layout checks were seen red on the old style.

On a real Docker container and on a real WSL container: the shell ran `sleep 4242 &`, the page was loaded again, the tab closed.
`ps` in the container showed `sh` and `sleep 4242` before, and neither after. See the first note for the one run that failed.

## Screenshots beside their mockups

Faults found and fixed: with a narrow list, a row began to the left of its group; on a phone the Memory column was cut, and Refresh
had a line of its own.

Differences kept:

- `containers-detail.png` (01): no Stats, Origin, Network, Open and menu: later phases. The command shows its program only, and
  every value has the same mask: the daemon never sends them (D17). No "Show values" for the same reason. The state badges are
  neutral; the dot has the color. With the projects column open, the list leaves out Ports and Status.
- `containers-logs.png` (02): no text filter and no copy button: not in the items of this phase. A line has its date too: it is the
  log form of `date-time.md`. The count is of the lines kept, not "Last 500 lines".
- `phone-list.png` (09): the engine facts use two lines, because they have more than the mockup's.
- `phone-logs.png` (10): the same as 02.
- `shell-tab.png` (11): the bar is that of each console, with `<container> (shell)`; the host, the engine and the command line are not
  in it. It keeps the maximize button. The terminal has no frame, as in each console tab.

## Decisions

- **The tab carries `end`.** The store `tabs` stays free of consoles: it calls the function and skips the tab when it stores.
- **A shell that another page drives keeps running when a watcher closes its tab,** as each console does.
- **A tab closed before the daemon announced the session** keeps its hidden window until the announcement, and then ends it.
- **A shell never sleeps in the page.** The daemon ends a shell after 15 minutes with no page, so a hidden tab must keep its socket.
- **After a reload the tab is there but not in front,** because the browser stores no tab of a shell.
- **A close that the daemon refuses is told in a toast.**
- **The button reads `shell` of the engine from the last list,** sent with the event `containers-listed`.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/styles/15-containers.css`: the two layout faults above.
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts`: consequence. The type of `shell`.
- `crates/ralphy-daemon/assets/ui/wb-containers.ts`: consequence. It sends the engines with `containers-listed`.
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`: consequence. The members of the button.
- `crates/ralphy-daemon/assets/ui/wb-console.ts`: consequence. The wiring, and `pageWindows` without the shells.
- `crates/ralphy-daemon/assets/ui/wb-desk.ts`: consequence. It passes `showShell` to the restore.
- `crates/ralphy-daemon/assets/ui/wb-desk-records.ts`: the guard is here, in the two writers, and not in each caller. So
  `wb-console-spawn-records.ts` did not change.
- `crates/ralphy-daemon/assets/ui/wb-console-place.ts`: consequence. A shell is never on the canvas.
- `crates/ralphy-daemon/assets/ui/wb-console-dormancy.ts`: consequence. A shell never sleeps.
- `crates/ralphy-daemon/assets/ui/wb-console-title.ts`: consequence. No rename.
- `crates/ralphy-daemon/assets/ui/wb-stage-chrome.ts`: consequence. No title menu.
- `crates/ralphy-daemon/assets/ui/wb-stage-fence-list.ts`: consequence. A fence does not count a shell.
- `crates/ralphy-daemon/assets/ui/wb-window-state.ts`: consequence. The field `_ephemeral`.
- `crates/ralphy-daemon/assets/ui/wb-types.d.ts`: consequence. The same field.
- `crates/ralphy-daemon/assets/ui/wb-shell-types.d.ts`: consequence. `end` of a tab.
- `crates/ralphy-daemon/assets/ui/wb-tabs-store-view.ts`: consequence. The browser stores no tab of a shell.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: the ratchet asked for it. `ShellOffer` joins the peer reply types at protocol 7:
  `shell` is a new optional field, and an engine without it has no Shell button (tested).
- `docs/design-system/detail-pane.md`: the Shell button.
- `docs/design-system/container-row.md`: the row on a phone.

## Surprises / notes

- **One close of WSL containers left the shell running, and the cause is not known.** In the first full run of the browser check, `sh`
  and `sleep 4242` still ran about 30 s after the tab closed. The log of the daemon was not kept in that run. It did not happen
  again in 69 later closes on WSL containers, with the page loaded again, with 4 to 35 s of rest before the close, and directly after a
  build. Read in the code, not seen: the cleanup is tried once, and after an error of the engine only the next start of the daemon
  tries again (`session/manager/ephemeral.rs`, `clean_up`). The browser check now keeps the log of the daemon and prints its
  warnings when a check fails, and it checks the reply of the close.
- In a container whose first process does not collect its children (`sleep 600`), the ended `sleep 4242` stays as a dead entry (`Z`).
  It uses no CPU and no memory, and no shell can remove it. The check does not count such an entry.
- A script that ran `wslc exec` with the inherited input lost its connection to Playwright once. The check gives it no input.
