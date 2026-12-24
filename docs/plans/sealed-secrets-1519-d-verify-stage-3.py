#!/usr/bin/env python3
"""Stage 3 of sealed-secrets-1519-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-cli/src/uninstall.rs",
    "crates/ralphy-cli/src/uninstall/",
    "crates/ralphy-daemon/Cargo.toml",
    "Cargo.toml",
    "Cargo.lock",
    "docs/BUILDING.md",
    "docs/ARCHITECTURE.md",
    "changelog.d/1523.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "the_keychain_keeps_the_store_key",
        "C3.2": "a_locked_keychain_is_a_named_reason",
    },
    "ralphy-cli": {
        "C3.3": "purge_forgets_the_store_key_before_the_store",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): keep the store key in the macOS keychain (#1523)",
        report="docs/plans/sealed-secrets-1519-d-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.MAC, checks.LINUX,),
    )
)
