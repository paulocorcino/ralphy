#!/usr/bin/env python3
"""Stage 2 of containers-1426-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-logs.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-log-lines.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts",
    "crates/ralphy-daemon/assets/ui/wb-daemon.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/DESIGN-SYSTEM.md",
    "docs/design-system/detail-pane.md",
    "docs/design-system/segmented-control.md",
]
UI = {
    "C2.1": "selecting a container opens its detail",
    "C2.2": "an environment value is a mark of one length",
    "C2.3": "the error filter keeps the lines that report an error",
    "C2.4": "the timestamp switch reads the log again",
    "C2.5": "the log keeps its last 5000 lines",
    "C2.6": "a log channel closes with its tab",
    "C2.7": "Back returns from the detail to the list",
}

sys.exit(
    checks.run(
        subject="feat(ade): a container's Overview and Logs (#1431)",
        report="docs/plans/containers-1426-c-stage-2-report.md",
        files=FILES,
        ui=UI,
    )
)
