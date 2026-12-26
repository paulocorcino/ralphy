#!/usr/bin/env python3
"""Stage 1 of containers-1426-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/ralphy-daemon/src/mux/kinds.rs",
    "crates/ralphy-daemon/src/mux/kinds/containers.rs",
    "crates/ralphy-daemon/src/routes/presence.rs",
    "crates/ralphy-daemon/src/mux/socket/tests.rs",
    "crates/ralphy-daemon/src/mux/socket/read/tests.rs",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/fixtures/",
    "docs/ARCHITECTURE.md",
]
PROOFS = {
    "ralphy-containers": {
        "C1.6": "cpu_percent_comes_from_two_samples",
        "C1.7": "a_load_sample_reads_at_most_50_containers",
    },
    "ralphy-daemon": {
        "C1.1": "events_within_the_window_make_one_dirty_frame",
        "C1.2": "with_no_page_the_engine_gets_no_call",
        "C1.3": "two_pages_share_one_reader",
        "C1.4": "a_reconnected_stream_marks_the_list_dirty",
        "C1.5": "a_silent_engine_is_reconnected",
        "C1.8": "a_limited_engine_is_read_again_and_never_sampled",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): a containers channel with events and load samples (#1429, #1430)",
        report="docs/plans/containers-1426-b-stage-1-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
