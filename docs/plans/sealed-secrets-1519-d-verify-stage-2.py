#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/bin/creds_test_child.rs",
    "crates/ralphy-daemon/tests/systemd_creds.rs",
    "crates/ralphy-daemon/Cargo.toml",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.1": "the_store_key_travels_only_on_stdin",
        "C2.2": "a_program_that_hangs_is_stopped",
        "C2.3": "a_missing_program_is_never_a_lower_level",
        "C2.4": "systemd_without_a_tpm_is_tied_to_the_machine",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): protect the store key with systemd-creds (#1523)",
        report="docs/plans/sealed-secrets-1519-d-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX,),
    )
)
