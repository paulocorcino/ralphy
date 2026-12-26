#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-storage-gdrive/src/token.rs",
    "crates/ralphy-storage-gdrive/src/lib.rs",
    "crates/ralphy-storage-gdrive/src/tests.rs",
    "crates/ralphy-storage-gdrive/src/tests/",
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-cli/src/daemon/cloud.rs",
]
PROOFS = {
    "ralphy-storage-gdrive": {
        "C2.1": "the_token_comes_from_the_given_read",
        "C2.2": "a_token_that_does_not_open_is_refused",
        "C2.3": "a_disconnect_removes_the_token",
    },
    "ralphy-daemon": {
    },
    "ralphy-cli": {
    },
}

sys.exit(
    checks.run(
        subject="feat(cloud-storage): seal the Drive token (#1522)",
        report="docs/plans/sealed-secrets-1519-c-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
