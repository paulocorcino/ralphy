# Resources checks

Manual checks of the Resources tab and its detached popup
(`wb-resources.ts`, `detached-resources.html`). CI does not run them. Each
script starts its own daemon on a scratch `RALPHY_DAEMON_DIR`, on a free
port, and stops it by its process handle.

| Script | What it does |
| --- | --- |
| `wb_resources_popup_1455.py` | Expand opens the tab; Detach opens the popup of the same machine, with its own socket; the popup keeps updating while the main window is used. Exit 0 = all pass. |
| `wb_resources_phone.py` | On a 390 × 844 touch screen: the disks of the load summary, the list, the chart of one item and back, Top consumers and Ports, each inside the width. Exit 0 = all pass. |
| `measure_daemon_cpu_1455.py` | Not a pass or fail check: the daemon's CPU over 60 s with no page, then with Performance open. |

Run from the repo root:

```sh
python tests/browser/resources/wb_resources_popup_1455.py
cargo build --release -p ralphy-cli --bin ralphy
python tests/browser/resources/measure_daemon_cpu_1455.py
```

The popup check writes `.ralphy/screenshots/1455-03-performance.png` and
`1455-07-detached.png`. Compare them with
`docs/design-system/resources/03-performance.png` and `07-detached.png`
before the pull request.
