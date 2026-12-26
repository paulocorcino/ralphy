#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/routes/guard.rs",
    "crates/ralphy-daemon/src/routes/guard/",
    "crates/ralphy-daemon/src/auth/session.rs",
    "crates/ralphy-daemon/src/auth/boot.rs",
    "crates/ralphy-daemon/src/auth.rs",
    "crates/ralphy-daemon/src/routes/api_security/store.rs",
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/serve/peers.rs",
    "crates/ralphy-daemon/tests/token_replacement.rs",
    "docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.1": "the_first_request_keeps_its_session",
        "C1.2": "parallel_requests_replace_the_token_once",
        "C1.3": "another_login_signs_in_again",
        "C1.4": "a_failed_save_keeps_the_old_token",
        "C1.5": "the_new_token_is_announced_at_once",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): replace the daemon token after the first sealing (#1525)",
        report="docs/plans/sealed-secrets-1519-f-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
