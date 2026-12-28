#!/usr/bin/env python3
"""Stage 1 of containers-1426-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/routes/api_containers.rs",
    "crates/ralphy-daemon/src/mux/kinds/containers.rs",
    "crates/ralphy-daemon/src/mux/kinds/containers/",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
]
PROOFS = {
    "ralphy-containers": {
        "C1.1": "a_detail_answer_masks_every_value_outside_the_list",
        "C1.2": "a_detail_answer_is_cut_at_1_mib",
        "C1.3": "a_log_follow_starts_at_the_last_500_lines",
    },
    "ralphy-daemon": {
        "C1.4": "a_log_frame_holds_at_most_64_kib",
        "C1.5": "closing_the_channel_ends_the_log_follow",
        "C1.6": "the_detail_reply_keeps_its_shape",
        "C1.7": "a_malformed_id_is_refused_before_the_engine",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): the detail and the logs of a container (#1431)",
        report="docs/plans/containers-1426-c-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
