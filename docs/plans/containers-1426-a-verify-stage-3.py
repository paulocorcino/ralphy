#!/usr/bin/env python3
"""Stage 3 of containers-1426-a. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/routes.rs",
    "crates/ralphy-daemon/src/routes/dependencies.rs",
    "crates/ralphy-daemon/src/routes/api_containers.rs",
    "crates/ralphy-daemon/src/routes/shared.rs",
    "crates/ralphy-daemon/src/lib.rs",
    "crates/ralphy-daemon/src/serve.rs",
    "crates/ralphy-daemon/src/dispatch/verb.rs",
    "crates/ralphy-daemon/src/dispatch/verb/all.rs",
    "crates/ralphy-daemon/src/dispatch/verb/class.rs",
    "crates/ralphy-daemon/src/dispatch/argv.rs",
    "crates/ralphy-daemon/src/dispatch/tests.rs",
    "crates/ralphy-daemon/src/dispatch/tests/",
    "crates/ralphy-daemon/src/routes/ws_command.rs",
    "crates/ralphy-daemon/src/routes/ws_command/preview_verb.rs",
    "crates/ralphy-daemon/src/routes/ws_command/containers_verbs.rs",
    "crates/ralphy-daemon/src/bin/daemon_engine_test_child.rs",
    "crates/ralphy-daemon/Cargo.toml",
    "Cargo.lock",
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
    "docs/ARCHITECTURE.md",
]
PROOFS = {
    "ralphy-containers": {
        "C3.1": "a_hung_endpoint_ends_the_search_at_its_limit",
        "C3.2": "two_endpoints_of_one_engine_are_one_engine",
        "C3.3": "a_remote_endpoint_is_not_supported_and_never_called",
        "C3.4": "each_failure_has_its_own_engine_state",
        "C3.5": "a_podman_engine_with_cgroupfs_is_limited",
    },
    "ralphy-daemon": {
        "C3.6": "a_search_is_reused_for_60_seconds",
        "C3.7": "the_local_route_answers_engines_and_containers",
        "C3.8": "a_daemon_with_the_view_off_reads_nothing",
        "C3.9": "a_bearer_reads_only_the_local_list",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the containers of this machine as a route (#1427, #1428)",
        report="docs/plans/containers-1426-a-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
