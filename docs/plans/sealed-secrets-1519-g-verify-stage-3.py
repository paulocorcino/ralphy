#!/usr/bin/env python3
"""Stage 3 of sealed-secrets-1519-g. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/peer/key.rs",
    "crates/ralphy-daemon/src/peer/key/",
    "crates/ralphy-cli/src/host/pair/",
    "crates/ralphy-cli/src/host/report.rs",
    "crates/ralphy-cli/src/cli/examples/machine.rs",
    "llms.txt",
    "docs/ARCHITECTURE.md",
    "changelog.d/1526.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "encrypting_keeps_the_public_half",
        "C3.2": "a_failed_encryption_keeps_the_old_key",
        "C3.3": "the_plain_key_goes_after_the_pointer",
        "C3.4": "a_key_with_a_passphrase_is_left_alone",
    },
    "ralphy-cli": {
    },
}

sys.exit(
    checks.run(
        subject="feat(peer): the first sealing encrypts the peer key (#1526)",
        report="docs/plans/sealed-secrets-1519-g-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
