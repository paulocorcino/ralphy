#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-e. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/serve/peers.rs",
    "crates/ralphy-daemon/src/serve.rs",
    "crates/ralphy-cli/src/main.rs",
    "crates/ralphy-daemon/src/bin/seal_test_child.rs",
    "crates/ralphy-daemon/tests/windows_binary.rs",
    "docs/ARCHITECTURE.md",
    "docs/BUILDING.md",
    "changelog.d/1524.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.1": "the_binary_answers_two_versions",
        "C1.2": "no_path_file_keeps_the_machine_binding",
        "C1.3": "a_missing_windows_binary_is_named",
        "C1.4": "a_wsl_store_moves_up_to_the_windows_account",
        "C1.5": "a_windows_binary_that_hangs_is_stopped",
    },
    "ralphy-cli": {
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): seal a WSL store with the Windows account (#1524)",
        report="docs/plans/sealed-secrets-1519-e-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        platforms=(checks.LINUX,),
    )
)
