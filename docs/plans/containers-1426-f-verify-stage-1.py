#!/usr/bin/env python3
"""Stage 1 of containers-1426-f. Run it from the root of the tree, after the commit."""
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
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {
        "C1.1": "an_image_names_what_uses_it",
        "C1.2": "a_volume_has_no_size_until_it_is_measured",
        "C1.4": "object_labels_and_options_are_marked",
        "C1.5": "a_network_gives_each_containers_address",
    },
    "ralphy-daemon": {
        "C1.3": "measuring_volume_sizes_is_audited_once",
        "C1.6": "each_kind_is_joined_with_the_peers",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the images, volumes and networks of an engine (#1439)",
        report="docs/plans/containers-1426-f-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
