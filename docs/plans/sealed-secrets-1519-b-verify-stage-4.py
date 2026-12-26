#!/usr/bin/env python3
"""Stage 4 of sealed-secrets-1519-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/attention.rs",
    "crates/ralphy-daemon/src/attention/",
    "crates/ralphy-daemon/src/routes/api_daemon.rs",
    "crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts",
    "crates/ralphy-daemon/assets/ui/wb-api.ts",
    "crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts",
    "crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html",
    "crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs",
    "crates/ralphy-daemon/ui-tests/wb-settings-dialog.test.mjs",
    "crates/ralphy-cli/src/doctor.rs",
    "crates/ralphy-cli/src/doctor/",
    "crates/ralphy-cli/src/uninstall/tests.rs",
    "crates/ralphy-cli/src/cli/examples/machine.rs",
    "llms.txt",
    "docs/DESIGN-SYSTEM.md",
    "docs/ARCHITECTURE.md",
    "changelog.d/1521.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C4.1": "a_secret_that_does_not_open_asks_once",
    },
    "ralphy-cli": {
        "C4.2": "doctor_names_the_level_and_the_closed_secret",
        "C4.4": "purge_removes_the_key_and_the_sealed_files",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): show the protection level and a secret that does not open (#1521)",
        report="docs/plans/sealed-secrets-1519-b-stage-4-report.md",
        files=FILES,
        proofs=PROOFS,
        ui={'C4.3': 'the protection line shows only when nothing protects'},
    )
)
