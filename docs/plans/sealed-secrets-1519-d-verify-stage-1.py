#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/serve/",
    "crates/ralphy-daemon/Cargo.toml",
    "Cargo.toml",
    "Cargo.lock",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.1": "the_binding_needs_the_same_machine",
        "C1.2": "a_machine_with_no_identity_is_refused",
        "C1.3": "only_a_weak_store_key_moves_up",
        "C1.4": "a_stopped_move_is_finished_later",
        "C1.5": "a_failed_check_leaves_the_store_as_it_was",
        "C1.6": "a_move_asks_for_a_new_daemon_token",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): tie the store key to the machine, and move the protection up (#1523)",
        report="docs/plans/sealed-secrets-1519-d-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX, checks.MAC,),
    )
)
