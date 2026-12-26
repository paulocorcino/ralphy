#!/usr/bin/env python3
"""Stage 1 of sealed-secrets-1519-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/sealed/",
    "crates/ralphy-daemon/src/sealed.rs",
    "crates/ralphy-telegram/src/config.rs",
    "crates/ralphy-telegram/src/lib.rs",
    "crates/ralphy-daemon/src/telegram_state.rs",
    "crates/ralphy-daemon/src/telegram_state/",
    "crates/ralphy-daemon/src/routes/api_telegram/bot.rs",
    "crates/ralphy-cli/src/telegram/config.rs",
    "crates/ralphy-cli/src/events/config.rs",
    "crates/ralphy-cli/src/run/lifecycle.rs",
    "crates/ralphy-cli/src/issues.rs",
    "crates/ralphy-cli/src/daemon.rs",
    "crates/ralphy-cli/src/daemon/",
]
PROOFS = {
    "ralphy-telegram": {
    },
    "ralphy-daemon": {
        "C1.2": "a_token_in_both_files_leaves_the_settings",
        "C1.4": "a_new_kind_is_sealed_in_a_sealed_store",
    },
    "ralphy-cli": {
        "C1.3": "a_closed_events_token_is_not_an_absent_sink",
        "C1.5": "the_events_file_keeps_its_urls_and_no_token",
    },
}

sys.exit(
    checks.run(
        subject="feat(cli): seal the Telegram token and the events tokens (#1522)",
        report="docs/plans/sealed-secrets-1519-c-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
        greps=(
            ('C1.1', 'std::fs|File::open', ['crates/ralphy-telegram/src/**/*.rs'], False),
        ),
    )
)
