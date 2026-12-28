#!/usr/bin/env python3
"""Stage 4 of containers-1426-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/assets/ui/wb-containers-removal.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-removal.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-pull.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-pull.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-actions.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-objects.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-object-detail.part.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-objects.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-ephemeral.ts",
    "crates/ralphy-daemon/assets/ui/wb-session-route.ts",
    "crates/ralphy-daemon/assets/ui/index.html",
    "crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/main.ts",
    "crates/ralphy-daemon/assets/ui/styles/15-containers.css",
    "crates/ralphy-daemon/src/tests/shell_modules.rs",
    "crates/ralphy-daemon/ui-tests/",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/DESIGN-SYSTEM.md",
    "docs/design-system/modal.md",
    "docs/ARCHITECTURE.md",
    "tests/browser/containers/",
    "changelog.d/1439.md",
    # Outside the list of the brief; the report says why.
    "crates/ralphy-daemon/assets/ui/globals-files.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-api.ts",
    "crates/ralphy-daemon/assets/ui/wb-console-spawn.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-object-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-removal-view.ts",
    "crates/ralphy-daemon/tests/containers/pull.rs",
    "crates/ralphy-daemon/tests/containers/relayed.rs",
    "assets/wording/daemon.json",
    "docs/design-system/container-row.md",
    "docs/design-system/detail-pane.md",
    "docs/plans/containers-1426-f-verify-stage-4.py",
]
UI = {
    "C4.1": "the removal dialog names what goes",
    "C4.2": "a removal sends only the ticked items",
    "C4.3": "an image in use offers no removal",
    "C4.4": "a project is removed from its row",
    "C4.5": "a mistyped reference is refused in the dialog",
    "C4.6": "the images are read again when a pull ends",
}

sys.exit(
    checks.run(
        subject="feat(ade): remove a container, a project or an image, and pull an image (#1440, #1441)",
        report="docs/plans/containers-1426-f-stage-4-report.md",
        files=FILES,
        ui=UI,
    )
)
