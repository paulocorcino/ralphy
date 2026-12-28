# Containers checks

Manual checks of the Containers tab (`wb-containers.ts`). CI does not run
them. Each script starts its own daemon on a scratch `RALPHY_DAEMON_DIR`, on
a free port, and stops it by its process handle.

They read the real engines of this machine. A script makes its own
containers, with the label `ralphy.check=1426` and names that start with
`ralphy-check-`, and removes them by ID. It never changes another container.

| Script | What it does |
| --- | --- |
| `wb_containers_1426.py` | The rail item opens the tab; the containers of the check show under their compose project; an exited one shows its code; the list and its load change by themselves, for Docker and for WSL containers; the filters narrow the list; the switch turns the view off and on. Exit 0 = all pass. |

Run from the repo root, with Docker running and the image `alpine:latest`. Where
`wslc` is installed, WSL containers need that image too (`wslc pull alpine:latest`):

```sh
python tests/browser/containers/wb_containers_1426.py
```

The screenshots go to `.ralphy/screenshots/containers-1426/`. Compare
`containers-live.png` with `docs/design-system/containers/01-containers-overview.png`,
the list on the left.
