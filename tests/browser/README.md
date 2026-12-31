# Browser checks

Playwright scripts that check the ADE in a real browser, against a
daemon with a scratch store (`RALPHY_DAEMON_DIR`). CI does not run them. The
rules are in [docs/TESTING.md](../../docs/TESTING.md) → *Browser checks*.

Run one script from the repo root:

```sh
python tests/browser/changes/wb_changes_315.py   # exit 0 = all pass
```

Each script builds the binaries it needs. `RALPHY_TEST_SKIP_BUILD=1` skips the
build. Screenshots go to `.ralphy/screenshots/`, which git ignores.

## One folder per ADE area

A folder holds the scripts for one part of the ADE. Its name matches the
UI module in `crates/ralphy-daemon/assets/ui/` where one exists.

| Folder | What it checks | UI module |
| --- | --- | --- |
| `agents/` | the console menu's agent roster, the agent state dot | `wb-agents.ts` |
| `board/` | the issue board, the issue drawer, labels, a ready plan | `wb-kanban.ts` |
| `changes/` | Changes, the diff, sync, push | `wb-changes.ts` |
| `cloud/` | Settings → Cloud storage: connect Google Drive | `wb-cloud-storage.ts` |
| `columns/` | consoles as columns and rows | `wb-columns.ts` |
| `console/` | one console: clipboard, paste, names, touch, sessions | `wb-console.ts` |
| `consoles-view/` | the rows of the Consoles view: state, time, motion | `wb-consoles-view.ts` |
| `containers/` | the Containers tab and its switch | `wb-containers.ts` |
| `desk/` | the desk: windows, plane, pan, frame, panes, scrollbars | `wb-client-view.ts`, `wb-split.ts` |
| `fence/` | fences and their detached window | `wb-detach-link.ts` |
| `files/` | the file tree, search, viewers, Monaco, encoding | `wb-file-viewer.ts`, `wb-monaco.ts` |
| `fleet/` | the federated sidebar and fleet surfaces | `wb-fleet.ts` |
| `hosts/` | hosts and peer tunnels | `wb-hosts.ts` |
| `notes/` | notes on the stage | `wb-notes.ts` |
| `projects/` | the Projects list | `wb-project.ts` |
| `release/` | the release badge and What's new | `wb-release.ts` |
| `runs/` | the Runs panel | `wb-runs.ts` |
| `settings/` | the Settings dialog: edits during a save, refusals, lost answers | `wb-settings-dialog.ts` |
| `security/` | security headers, the CSP, the audit log of devices, the Security dialog | `wb-device.ts`, `wb-devices.ts`, `wb-security-dialog.ts` |
| `setup/` | the first-run setup page: the setup link and its steps | `wb-setup.ts` |
| `spend/` | the Spend tab | `wb-spend.ts` |
| `workbench/` | rules for the whole page: shown facts, icons, modals, cost | `app.ts`, `wb-wire.ts`, `wb-icon.ts` |
| `worktree/` | worktrees and the checkout switcher | `wb-console-checkout.ts` |

`first_page.py` holds what a check does before its first click: it names the
daemon, removes the bar about another account, and starts the plain consoles.

A script that imports another script's helpers puts that script's folder on
`sys.path`. The `notes/` scripts use `columns/wb_columns_473.py`, and
`fence/wb_fence_redetach_476.py` uses `notes/wb_note_detach_draft.py`.

## The design system measure

`workbench/wb_design_measure.py` is not a pass or fail check: it measures
the components of the ADE in four modes and writes the numbers and
screenshots to `.ralphy/design-measure/`. Run it before and after a change
to the styles, then compare the two runs with
`workbench/wb_design_measure_diff.py`. See
[docs/DESIGN-SYSTEM.md](../../docs/DESIGN-SYSTEM.md).

## Run every script: the sweep

`python tests/browser/sweep.py` runs every `wb_*.py` script, one at a time,
and writes one line per script to `.ralphy/browser-sweep/results.jsonl` and
its output to `.ralphy/browser-sweep/logs/`. A script already in
`results.jsonl` is not run again, so delete that file to start over. Give
parts of a path to run only the scripts that match them. `--list` prints each
script with `run` or `skipped` and runs nothing.

The sweep skips four tools, because each needs arguments that only a person
can choose: `workbench/wb_perf_487.py` (two real repositories),
`workbench/wb_design_measure_diff.py` (two measure files),
`workbench/wb_closed_dialogs_946.py` (`measure <variant>` or `patch`) and
`files/wb_detached_file.py` (`menu`, `descriptor` or `tab`). Run them by hand.
