#!/usr/bin/env python3
"""Stage 3 of containers-1426-e. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-chart.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-stats.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-load.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-stats.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "docs/DESIGN-SYSTEM.md",
    "docs/design-system/container-row.md",
    "tests/browser/containers/",
    "changelog.d/1437.md",
]
UI = {
    "C3.1": "a container keeps five minutes of load",
    "C3.2": "network and disk show a rate",
    "C3.3": "a stopped container adds no point",
    "C3.4": "a time chart takes a second scale on the right",
    "C3.5": "a hidden Stats tab draws nothing",
    "C3.6": "a row draws its CPU as a line",
}

sys.exit(
    checks.run(
        subject="feat(ade): a container's Stats and a CPU line per row (#1433)",
        report="docs/plans/containers-1426-e-stage-3-report.md",
        files=FILES,
        ui=UI,
    )
)
