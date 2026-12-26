#!/usr/bin/env python3
"""Stage 3 of containers-1426-f. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/routes/api_containers.rs",
    "crates/ralphy-daemon/src/routes/api_containers/",
    "crates/ralphy-daemon/src/dispatch/engine.rs",
    "crates/ralphy-daemon/src/dispatch/verb.rs",
    "crates/ralphy-daemon/src/dispatch/verb/all.rs",
    "crates/ralphy-daemon/src/dispatch/argv.rs",
    "crates/ralphy-daemon/src/dispatch/tests/",
    "crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs",
    "crates/ralphy-daemon/src/routes/ws_session.rs",
    "crates/ralphy-daemon/src/routes/ws_session/console_launch.rs",
    "crates/ralphy-daemon/src/routes/ws_session/relay.rs",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {
        "C3.1": "a_removal_plan_lists_exactly_what_goes",
        "C3.2": "a_named_volume_is_never_selected",
        "C3.3": "an_image_in_use_is_refused_with_its_containers",
        "C3.4": "a_compose_project_is_removed_by_its_labels",
        "C3.5": "a_removal_takes_only_what_was_confirmed",
        "C3.6": "a_half_done_removal_says_what_is_gone",
        "C3.9": "the_pull_argv_is_fixed_for_each_engine",
    },
    "ralphy-daemon": {
        "C3.7": "a_bad_image_reference_starts_nothing",
        "C3.8": "each_removal_writes_one_audit_line",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): remove containers and images, and pull an image (#1440, #1441)",
        report="docs/plans/containers-1426-f-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
