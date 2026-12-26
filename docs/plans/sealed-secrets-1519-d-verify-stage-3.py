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
    "docs/adr/",
    "docs/research/",
    "docs/BUILDING.md",
    "docs/ARCHITECTURE.md",
    "changelog.d/1523.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "a_mac_has_a_binding_of_its_own",
        "C3.2": "the_made_key_never_changes",
        "C3.3": "the_store_of_a_person_is_never_temporary",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): tie the store key to the Mac (#1523)",
        report="docs/plans/sealed-secrets-1519-d-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.MAC, checks.LINUX,),
    )
)
