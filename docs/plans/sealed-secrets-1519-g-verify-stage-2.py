#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-g. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/peer/askpass.rs",
    "crates/ralphy-daemon/src/peer/askpass/",
    "crates/ralphy-daemon/src/peer/tunnel.rs",
    "crates/ralphy-daemon/src/peer/tunnel/",
    "crates/ralphy-daemon/src/serve/",
    "crates/ralphy-cli/src/host/ssh.rs",
    "crates/ralphy-cli/src/host/ssh/tests.rs",
    "crates/ralphy-daemon/tests/peer_tunnel/main.rs",
    "crates/ralphy-daemon/tests/peer_tunnel/by_name.rs",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.2": "a_prompt_for_another_key_gets_no_answer",
        "C2.3": "a_reconnect_reads_no_store_file",
        "C2.4": "a_refused_passphrase_is_named",
    },
    "ralphy-cli": {
        "C2.1": "the_operators_key_keeps_batch_mode",
        "C2.5": "tunnel_and_host_flow_share_the_options",
    },
}

sys.exit(
    checks.run(
        subject="feat(peer): ssh gets the passphrase of the peer key from Ralphy (#1526)",
        report="docs/plans/sealed-secrets-1519-g-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX,),
    )
)
