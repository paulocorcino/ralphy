# Containers checks

Manual checks of the Containers tab (`wb-containers.ts`). CI does not run
them. Each script starts its own daemon on a scratch `RALPHY_DAEMON_DIR`, on
a free port, and stops it by its process handle.

They read the real engines of this machine. A script makes its own
containers, with the label `ralphy.check=1426` and names that start with
`ralphy-check-`, and removes them by ID. It never changes another container.

| Script | What it does |
| --- | --- |
| `wb_containers_1426.py` | The rail item opens the tab; the containers of the check show under their compose project; an exited one shows its code; the list and its load change by themselves, for Docker and for WSL containers; the filters narrow the list; the switch turns the view off and on. Then the detail pane (`detail_scenarios.py`): Overview, Logs, Stop and Start; Shell in a Docker and in a WSL container, whose processes are gone after its tab closes, and of two shells in one container only those of the closed tab; and the same on a phone. Also a start on a port in use (`More detail`), a container that ends with code 1 after Start (`View logs`), and a shell in an image with no `sh`. Then the Stats, Origin and Network tabs and "Show values" (`tabs_scenarios.py`), with a scratch project, a network, a volume and two images of the check. Then the Images, Volumes and Networks lists (`objects_scenarios.py`): the counts, "Unused", the sizes of the volumes, each pane and the phone width, and Docker holds after the check what it held before. Then the removal and pull dialogs, with nothing confirmed (`dialog_scenarios.py`). Exit 0 = all pass. |
| `wb_containers_owned.py` | A removal that the daemon runs, on a desktop page and a phone page at the same time: both show it, also after a reload; `Stop removing` on one keeps the volume; what was left shows on both until one closes it; a removal with nothing left is one toast. Docker only. Exit 0 = all pass. |
| `wb_containers_apart.py` | The Volumes and Networks lists: groups and the `Unused` filter, and the removal of one of each from its pane, also when a container takes it after the dialog read its plan. Docker only. Exit 0 = all pass. |
| `wb_containers_several.py` | Several rows at one time: 30 containers ticked by a search and the box of their group, Restart and Stop of two, a removal with the named volumes kept, one with them, and unused volumes together. It prints the time of the removal of 30. Docker only. Exit 0 = all pass. |
| `wb_containers_cycle.py` | The whole life of one container, step by step (`cycle_scenarios.py`), on Docker, on WSL containers and on Podman through a daemon in WSL: made, listed, read, stopped, started and restarted, with a real connection to its published port and a shell after each start, then removed. A second container, made with `--rm` (`removed_scenarios.py`), is still there after Restart, and is gone after Stop. Then from the page (`page_scenarios.py`): a pull of a small image that is not there, a container of an image that the check built (the image in use offers no removal; the container goes with its anonymous volume; its named volume is ticked and goes on Docker and on Podman and is left on WSL, and another one whose name starts with its name is there at the end), on Docker a compose project, and the image; the lists of the engine before and after say what left. With `--masked <container>`, a container of yours is read only, to see that its password stays hidden. It prints a table, engine x step. Exit 0 = all pass, 2 = an engine is not here. Its first lines say how to build the daemon for WSL. |

Run from the repo root, with Docker running and the image `alpine:latest`. Where
`wslc` is installed, WSL containers need that image too (`wslc pull alpine:latest`):

```sh
python tests/browser/containers/wb_containers_1426.py
```

With `list`, `detail`, `tabs` or `hosts` after it, the script runs only that part.

```sh
python -B tests/browser/containers/wb_containers_cycle.py all --exe target/debug/ralphy.exe --peer-exe /home/<user>/ralphy-check-cycle/target/debug/ralphy
```

The screenshots go to `.ralphy/screenshots/containers-1426/`. Compare
them with the mockups of `docs/design-system/containers/`:

| Screenshot | Mockup |
| --- | --- |
| `containers-live.png` | `01-containers-overview.png`, the list on the left |
| `containers-detail.png` | `01-containers-overview.png` |
| `containers-logs.png` | `02-containers-logs.png` |
| `phone-list.png` | `09-phone-list.png` |
| `phone-logs.png` | `10-phone-logs.png` |
| `containers-error-detail.png`, `containers-view-logs.png`, `phone-error-detail.png` | No mockup: [more detail](../../../docs/design-system/more-detail.md) |
| `shell-tab.png` | `11-shell-tab.png` |
| `stats.png`, `stats-chart.png`, `phone-stats.png` | `03-containers-stats.png` |
| `origin.png`, `origin-run.png`, `phone-origin.png` | `04-containers-origin.png` |
| `origin-rebuilt.png`, `origin-changes.png` | `12-origin-rebuilt.png` |
| `network.png`, `phone-network.png` | `05-containers-network.png` |
| `images.png`, `image-pane.png`, `phone-images.png` | `06-images.png` |
| `volumes.png`, `volumes-measured.png`, `volume-pane.png`, `phone-volumes.png` | `07-volumes.png` |
| `networks.png`, `network-pane.png`, `phone-networks.png` | `08-networks.png` |
