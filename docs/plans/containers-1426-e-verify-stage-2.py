#!/usr/bin/env python3
"""Stage 2 of containers-1426-e. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers-origin.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-network.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-origin.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-port-action.ts",
    "crates/ralphy-daemon/assets/ui/wb-resources-ports.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/design-system/detail-pane.md",
]
UI = {
    "C2.1": "Origin opens the compose file of a project",
    "C2.2": "a container with no source shows what was rebuilt",
    "C2.3": "shown values go when the container changes",
    "C2.4": "Open shows only on a loopback page of the same daemon",
    "C2.5": "Copy address gives the published address",
}

sys.exit(
    checks.run(
        subject="feat(ade): a container's Origin and Network (#1437, #1438)",
        report="docs/plans/containers-1426-e-stage-2-report.md",
        files=FILES,
        ui=UI,
    )
)
