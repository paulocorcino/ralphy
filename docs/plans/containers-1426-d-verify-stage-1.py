#!/usr/bin/env python3
"""Stage 1 of containers-1426-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
    "crates/ralphy-daemon/src/peer/subscription.rs",
    "crates/ralphy-daemon/src/peer/subscription/",
    "crates/ralphy-daemon/src/machine/fleet.rs",
    "crates/ralphy-daemon/src/machine.rs",
    "crates/ralphy-daemon/src/routes/shared.rs",
    "crates/ralphy-daemon/src/routes.rs",
    "crates/ralphy-daemon/src/peer/client.rs",
    "crates/ralphy-daemon/src/peer/client/",
    "crates/ralphy-daemon/src/routes/api_containers.rs",
    "crates/ralphy-daemon/src/routes/api_containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/mux/kinds/containers.rs",
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {},
    "ralphy-daemon": {
        "C1.1": "a_silent_peer_is_named_and_the_rest_is_listed",
        "C1.2": "an_engine_two_daemons_reach_is_listed_under_its_owner",
        "C1.3": "a_detail_read_is_answered_by_its_peer",
        "C1.4": "a_peer_is_read_only_while_a_page_holds_it",
        "C1.5": "a_peer_without_the_route_says_so",
        "C1.6": "two_kinds_have_their_own_channel_to_a_peer",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): read the containers of every peer (#1436)",
        report="docs/plans/containers-1426-d-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
