#!/usr/bin/env python3
"""Stage 1 of containers-1426-e. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/registry.rs",
    "crates/ralphy-daemon/src/routes/api_containers.rs",
    "crates/ralphy-daemon/src/routes/api_containers/",
    "crates/ralphy-daemon/src/dispatch/engine.rs",
    "crates/ralphy-daemon/src/dispatch/verb.rs",
    "crates/ralphy-daemon/src/dispatch/verb/all.rs",
    "crates/ralphy-daemon/src/dispatch/argv.rs",
    "crates/ralphy-daemon/src/dispatch/tests/",
    "crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {
        "C1.1": "a_rebuilt_dockerfile_marks_what_is_lost",
        "C1.2": "a_rebuilt_run_command_masks_values",
        "C1.7": "a_container_lists_its_network_neighbors",
        "C1.8": "a_run_line_hides_its_build_arguments",
    },
    "ralphy-daemon": {
        "C1.3": "a_label_path_outside_every_project_is_not_answered",
        "C1.4": "a_compose_file_in_a_project_is_named_by_its_project",
        "C1.5": "a_reveal_is_audited_without_a_value",
        "C1.6": "a_reveal_is_refused_on_a_plain_connection",
        "C1.9": "a_peer_reveals_only_for_a_page",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the origin and the values of a container (#1437, #1438)",
        report="docs/plans/containers-1426-e-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
