#!/usr/bin/env python3
"""Stage 3 of sealed-secrets-1519-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/vault/format.rs",
    "crates/ralphy-daemon/src/vault/verbs/password.rs",
    "crates/ralphy-daemon/src/vault/verbs/open.rs",
    "crates/ralphy-daemon/src/vault/keystore.rs",
    "crates/ralphy-daemon/src/vault/tests/",
    "crates/ralphy-daemon/src/vault/tests.rs",
    "docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md",
    "changelog.d/1525.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "a_typed_password_replaces_the_identity",
        "C3.2": "a_replaced_identity_is_not_replaced_again",
        "C3.3": "a_stopped_replacement_still_opens",
        "C3.4": "every_header_version_opens",
        "C3.5": "a_second_host_takes_the_new_identity",
    },
}

sys.exit(
    checks.run(
        subject="feat(vault): replace the vault identity once, with the typed password (#1525)",
        report="docs/plans/sealed-secrets-1519-f-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
