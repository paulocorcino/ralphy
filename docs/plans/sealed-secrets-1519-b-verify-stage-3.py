#!/usr/bin/env python3
"""Stage 3 of sealed-secrets-1519-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-daemon/src/serve.rs",
    "crates/ralphy-daemon/src/serve/",
    "crates/ralphy-daemon/src/telegram_state/legacy.rs",
    "crates/ralphy-daemon/src/vault/relay.rs",
    "crates/ralphy-daemon/tests/first_sealing.rs",
]
PROOFS = {
    "ralphy-daemon": {
        "C3.1": "every_secret_is_sealed_with_its_value",
        "C3.2": "a_stop_after_any_step_is_resumed",
        "C3.3": "a_plain_file_is_refused_after_sealing",
        "C3.4": "the_old_telegram_config_is_deleted",
        "C3.5": "the_issued_grants_end_once",
        "C3.6": "the_session_survives_the_first_sealing",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the first sealing at the first start (#1521)",
        report="docs/plans/sealed-secrets-1519-b-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
