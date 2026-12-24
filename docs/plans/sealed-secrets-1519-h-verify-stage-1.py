#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-h. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/peer/key/",
    "crates/ralphy-daemon/src/peer/key.rs",
    "crates/ralphy-cli/src/host/pair/",
    "crates/ralphy-cli/src/host/pair.rs",
    "crates/ralphy-cli/src/host.rs",
]
PROOFS = {
    "ralphy-daemon": {
    },
    "ralphy-cli": {
        "C1.1": "the_pointer_waits_for_every_host",
        "C1.2": "a_stopped_replacement_is_resumed",
        "C1.3": "an_offline_host_keeps_the_old_key",
        "C1.4": "a_host_added_meanwhile_gets_both_lines",
        "C1.5": "a_forgotten_host_stays_in_the_record",
        "C1.6": "a_removed_host_leaves_the_wait",
    },
}

sys.exit(
    checks.run(
        subject="feat(host): replace the peer key on every host (#1527)",
        report="docs/plans/sealed-secrets-1519-h-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
