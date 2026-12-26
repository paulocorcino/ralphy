#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/lib.rs",
    "crates/ralphy-daemon/Cargo.toml",
    "Cargo.toml",
    "Cargo.lock",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.1": "a_sealed_secret_opens_again",
        "C1.2": "a_file_of_another_secret_does_not_open",
        "C1.3": "a_changed_byte_does_not_open",
        "C1.4": "another_store_key_is_a_named_error",
        "C1.5": "two_mints_end_with_one_secret",
        "C1.6": "dpapi_protects_and_opens_the_store_key",
        "C1.7": "no_mechanism_keeps_the_key_owner_only",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the sealing module and its store key (#1521)",
        report="docs/plans/sealed-secrets-1519-b-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX,),
    )
)
