#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/auth/token.rs",
    "crates/ralphy-daemon/src/auth/boot.rs",
    "crates/ralphy-daemon/src/auth/tests.rs",
    "crates/ralphy-daemon/src/totp.rs",
    "crates/ralphy-daemon/src/password.rs",
    "crates/ralphy-daemon/src/device.rs",
    "crates/ralphy-daemon/src/audit.rs",
    "crates/ralphy-daemon/src/vault/keystore.rs",
    "crates/ralphy-daemon/src/vault/kept.rs",
    "crates/ralphy-daemon/src/vault/tests/keystore.rs",
    "crates/ralphy-daemon/src/routes/api_security/store.rs",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/sealed/",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.1": "token_seed_and_device_key_are_minted_by_one_function",
        "C2.2": "an_empty_token_file_is_refused_and_kept",
        "C2.3": "a_seed_that_does_not_open_keeps_the_login",
        "C2.4": "an_identity_set_aside_still_opens",
        "C2.5": "a_vault_whose_identity_fails_is_closed",
    },
    "ralphy-cli": {
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the daemon's secrets go through the sealing pair (#1521)",
        report="docs/plans/sealed-secrets-1519-b-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
