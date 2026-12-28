#!/usr/bin/env python3
"""Stage 2 of containers-1426-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-channels.ts",
    "crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts",
    "crates/ralphy-daemon/assets/ui/wb-daemon.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-view.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/ui-tests/",
    "docs/design-system/container-row.md",
    "changelog.d/1429.md",
]
UI = {
    "C2.1": "the tab opens one containers channel and closes it when it hides",
    "C2.2": "a dirty frame reads the list again",
    "C2.3": "a row shows the CPU and memory of the last frame",
    "C2.4": "the host header shows the load of the machine, not a sum",
    "C2.5": "a WSL host says its load is the virtual machine's",
    "C2.6": "a channel that opens again reads the list",
}

sys.exit(
    checks.run(
        subject="feat(ade): the Containers list follows its engines and shows load (#1429, #1430)",
        report="docs/plans/containers-1426-b-stage-2-report.md",
        files=FILES,
        ui=UI,
    )
)
