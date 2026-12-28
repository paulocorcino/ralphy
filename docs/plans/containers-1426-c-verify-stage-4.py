#!/usr/bin/env python3
"""Stage 4 of containers-1426-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/session/manager/custody.rs",
    "crates/ralphy-daemon/src/session/manager/custody/",
    "crates/ralphy-daemon/src/session/manager/ephemeral.rs",
    "crates/ralphy-daemon/src/session/manager.rs",
    "crates/ralphy-daemon/src/session/manager/",
    "crates/ralphy-daemon/src/session/spec/console.rs",
    "crates/ralphy-daemon/src/session.rs",
    "crates/ralphy-daemon/src/routes/ws_session.rs",
    "crates/ralphy-daemon/src/routes/ws_session/console_launch.rs",
    "crates/ralphy-daemon/src/routes/ws_session/upgrade.rs",
    "crates/ralphy-daemon/src/routes/api_sessions.rs",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/bin/session_test_child.rs",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {
        "C4.1": "the_shell_argv_is_fixed_for_each_engine",
        "C4.2": "bash_is_taken_before_sh",
        "C4.8": "the_cleanup_names_its_token_as_an_argument",
    },
    "ralphy-daemon": {
        "C4.3": "a_shell_with_no_page_ends_after_its_time",
        "C4.4": "the_client_ends_before_the_cleanup",
        "C4.5": "a_shell_left_by_a_dead_daemon_is_cleaned_up",
        "C4.6": "a_failed_cleanup_is_told_to_the_page",
        "C4.7": "an_engine_without_its_program_offers_no_shell",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): a shell in a container that ends with its page (#1435)",
        report="docs/plans/containers-1426-c-stage-4-report.md",
        files=FILES,
        proofs=PROOFS,
        linux=True,
    )
)
