#!/usr/bin/env python3
"""Stage 2 of containers-1426-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-objects.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-objects-view.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-objects.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-object-detail.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/design-system/container-row.md",
]
UI = {
    "C2.1": "the header counts the four lists",
    "C2.2": "Unused keeps what no container uses",
    "C2.3": "Measure sizes fills the sizes of each engine",
    "C2.4": "an image shows its layers and what uses it",
    "C2.5": "a network shows each container's address",
}

sys.exit(
    checks.run(
        subject="feat(ade): the Images, Volumes and Networks lists (#1439)",
        report="docs/plans/containers-1426-f-stage-2-report.md",
        files=FILES,
        ui=UI,
    )
)
