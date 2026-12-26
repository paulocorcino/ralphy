#!/usr/bin/env python3
"""Stage 3 of sealed-secrets-1519-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/peer.rs",
    "crates/ralphy-daemon/src/peer/",
    "crates/ralphy-daemon/src/auth/token.rs",
    "crates/ralphy-cli/src/console.rs",
    "crates/ralphy-cli/src/daemon/confirm.rs",
    "crates/ralphy-cli/src/daemon/stop.rs",
    "crates/ralphy-cli/src/doctor/probe.rs",
    "crates/ralphy-cli/src/host.rs",
    "crates/ralphy-cli/src/vault/client.rs",
    "crates/ralphy-cli/src/host/pair/remove.rs",
    "crates/ralphy-daemon/src/tests/sealed_files.rs",
    "crates/ralphy-daemon/src/tests.rs",
    "crates/ralphy-daemon/src/lib.rs",
    "docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md",
    "docs/ARCHITECTURE.md",
    "changelog.d/1522.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "a_tunnel_descriptor_holds_no_token",
        "C3.2": "loopback_asks_for_the_token_in_two_cases",
        "C3.3": "a_closed_peer_token_keeps_the_other_peers",
        "C3.4": "only_sealed_names_the_sealed_files",
    },
    "ralphy-cli": {
        "C3.5": "a_removed_host_leaves_no_token",
    },
}

sys.exit(
    checks.run(
        subject="feat(peer): seal the token of a peer, and send no token that is not needed (#1522)",
        report="docs/plans/sealed-secrets-1519-c-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
