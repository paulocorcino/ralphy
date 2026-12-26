#!/usr/bin/env python3
"""Stage 4 of containers-1426-a. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/detached.html",
    "crates/ralphy-daemon/assets/ui/detached-fence.html",
    "crates/ralphy-daemon/assets/ui/detached-resources.html",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-view.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-setting.ts",
    "crates/ralphy-daemon/assets/ui/wb-settings.ts",
    "crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html",
    "crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/DESIGN-SYSTEM.md",
    "docs/design-system/container-row.md",
    "tests/browser/containers/",
    "tests/browser/README.md",
    "changelog.d/1427.md",
]
UI = {
    "C4.1": "containers group by host, engine and compose project",
    "C4.2": "an engine that cannot be read says why",
    "C4.3": "Running and the text filter narrow the list",
    "C4.4": "an exited container shows its code and its time",
    "C4.5": "a view that is off says where to turn it on",
    "C4.6": "the containers switch turns the view off",
}

sys.exit(
    checks.run(
        subject="feat(ade): a Containers tab with the engines of this machine (#1427, #1428)",
        report="docs/plans/containers-1426-a-stage-4-report.md",
        files=FILES,
        ui=UI,
    )
)
