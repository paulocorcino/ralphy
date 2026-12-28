#!/usr/bin/env python3
"""Stage 2 of containers-1426-a. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "Cargo.toml",
    "Cargo.lock",
    "deny.toml",
    "crates/ralphy-containers/",
    "crates/xtask/tests/crate_dependencies.rs",
    "crates/xtask/tests/ratchets/engine_programs.rs",
    "crates/xtask/tests/ratchets/main.rs",
    "docs/ARCHITECTURE.md",
    "docs/TESTING.md",
]
PROOFS = {
    "ralphy-containers": {
        "C2.1": "every_engine_is_negotiated_before_its_first_call",
        "C2.2": "a_list_answer_holds_no_value_outside_the_field_list",
        "C2.3": "the_list_stops_at_2000_and_counts_the_rest",
        "C2.4": "a_call_ends_at_its_time_limit",
        "C2.5": "a_dead_tunnel_is_replaced_at_the_next_call",
        "C2.6": "an_idle_tunnel_is_closed_by_the_pool_timer",
    },
    "xtask": {
        "C2.7": "only_the_containers_crate_depends_on_bollard",
        "C2.8": "engine_programs_are_named_by_the_containers_crate_only",
    },
}

sys.exit(
    checks.run(
        subject="feat(containers): a crate that reads a container engine (#1427)",
        report="docs/plans/containers-1426-a-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
        linux=True,
    )
)
