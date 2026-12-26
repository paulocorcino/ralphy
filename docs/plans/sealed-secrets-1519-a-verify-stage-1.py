#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-a. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/peer/askpass.rs",
    "crates/ralphy-daemon/src/peer/askpass/",
    "crates/ralphy-daemon/src/peer/key.rs",
    "crates/ralphy-daemon/src/peer/key/",
    "crates/ralphy-daemon/src/peer.rs",
    "crates/ralphy-cli/src/host/password.rs",
    "crates/ralphy-cli/src/host/password/tests.rs",
    "crates/ralphy-cli/src/host.rs",
    "crates/ralphy-cli/src/host/pair.rs",
    "crates/ralphy-cli/src/main.rs",
    "changelog.d/1520.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C1.2": "a_prompt_outside_the_list_gets_no_answer",
        "C1.3": "a_spent_nonce_answers_nothing",
        "C1.4": "a_late_nonce_answers_nothing",
        "C1.5": "an_idle_connection_does_not_block_another",
    },
    "ralphy-cli": {
        "C1.1": "a_password_is_answered_once_per_ssh",
    },
}

sys.exit(
    checks.run(
        subject="refactor(peer): one owner for askpass and for ssh-keygen (#1520)",
        report="docs/plans/sealed-secrets-1519-a-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        greps=(
            ('C1.6', 'RALPHY_ASKPASS', ['crates/ralphy-cli/src/**/*.rs'], False),
        ),
        platforms=(checks.LINUX,),
    )
)
