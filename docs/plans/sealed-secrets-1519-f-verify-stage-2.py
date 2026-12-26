#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-cli/src/daemon/",
    "crates/ralphy-daemon/tests/",
    "crates/ralphy-daemon/src/peer/",
    "crates/ralphy-daemon/src/peer.rs",
    "crates/ralphy-daemon/src/dispatch/",
    "crates/ralphy-cli/src/host.rs",
    "crates/ralphy-cli/src/host/pair/",
    "crates/ralphy-cli/src/host/pair.rs",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.3": "a_refusing_peer_is_asked_with_a_backoff",
    },
    "ralphy-cli": {
        "C2.1": "a_refused_token_is_read_again_over_ssh",
        "C2.2": "another_daemon_id_gives_no_token",
    },
}

sys.exit(
    checks.run(
        subject="feat(peer): read the new token of a peer over ssh (#1525)",
        report="docs/plans/sealed-secrets-1519-f-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
