#!/usr/bin/env python3
"""Stage 5 of containers-1426-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers-actions.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/wb-console-ephemeral.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-api.ts",
    "crates/ralphy-daemon/assets/ui/wb-session-route.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-spawn.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-spawn-records.ts",
    "crates/ralphy-daemon/assets/ui/wb-desk-restore.ts",
    "crates/ralphy-daemon/assets/ui/wb-desk-folds.ts",
    "crates/ralphy-daemon/assets/ui/wb-tabs-store.ts",
    "crates/ralphy-daemon/assets/ui/wb-tabs-store-close.ts",
    "crates/ralphy-daemon/assets/ui/globals-sessions.d.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/src/tests/families.rs",
    "crates/ralphy-daemon/ui-tests/",
    "docs/design-system/tab.md",
    "tests/browser/containers/",
    "changelog.d/1431.md",
]
UI = {
    "C5.1": "Shell opens a tab with no desk record",
    "C5.2": "a reload keeps the shell out of the desk",
    "C5.3": "closing the shell tab ends its session",
    "C5.4": "Shell says which program is missing",
    "C5.5": "an ended shell offers no start again",
}

sys.exit(
    checks.run(
        subject="feat(ade): open a shell in a container (#1435)",
        report="docs/plans/containers-1426-c-stage-5-report.md",
        files=FILES,
        ui=UI,
    )
)
