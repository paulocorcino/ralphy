#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-g. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/peer/key.rs",
    "crates/ralphy-daemon/src/peer/key/",
    "crates/ralphy-daemon/src/peer/askpass/",
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/peer.rs",
    "crates/ralphy-daemon/src/peer/tests/",
    "crates/ralphy-cli/src/host/pair.rs",
    "crates/ralphy-cli/src/host/pair/connect.rs",
    "crates/ralphy-daemon/src/bin/ssh_test_child.rs",
    "crates/ralphy-daemon/tests/peer_key.rs",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.1": "ssh_keygen_gets_no_passphrase_argument",
        "C1.2": "a_failed_keygen_leaves_the_pointer",
        "C1.3": "a_passphrase_is_never_replaced",
        "C1.4": "a_generated_key_needs_its_passphrase",
        "C1.5": "an_old_descriptor_uses_the_peer_key",
    },
    "ralphy-cli": {
    },
}

sys.exit(
    checks.run(
        subject="feat(peer): the peer key has generations and a sealed passphrase (#1526)",
        report="docs/plans/sealed-secrets-1519-g-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX,),
    )
)
