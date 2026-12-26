#!/usr/bin/env python3
"""Stage 3 of containers-1426-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-hosts.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-view.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-actions.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-logs.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-session-route.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/design-system/container-row.md",
    "docs/ARCHITECTURE.md",
    "tests/browser/containers/",
    "changelog.d/1436.md",
]
UI = {
    "C3.1": "a host with no answer shows the age of its last list",
    "C3.2": "an engine shown elsewhere says where",
    "C3.3": "each action names the daemon of its container",
    "C3.4": "one container name on two hosts is two rows",
    "C3.5": "a peer without containers support asks for an update",
}

sys.exit(
    checks.run(
        subject="feat(ade): the containers of every host (#1436)",
        report="docs/plans/containers-1426-d-stage-3-report.md",
        files=FILES,
        ui=UI,
    )
)
