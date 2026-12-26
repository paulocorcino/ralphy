#!/usr/bin/env python3
"""Stage 3 of containers-1426-b. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/containers.rs",
    "crates/ralphy-daemon/src/containers/",
    "crates/xtask/tests/ratchets/skipped_tests.rs",
    "docs/research/containers-spike-0105.md",
    "docs/research/containers-spike-0105/B2-1426-busy.log",
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
    "tests/browser/containers/",
]
PROOFS = {
    "ralphy-containers": {
        "C3.1": "the_wslc_tunnel_argv_is_fixed",
        "C3.2": "an_unhealthy_tunnel_is_engine_api_not_reachable",
        "C3.3": "a_wslc_failure_is_read_by_its_code",
        "C3.4": "the_sweep_ends_the_tunnels_of_another_daemon_only",
        "C3.5": "a_dead_stream_ends_with_an_error",
    },
    "ralphy-daemon": {},
    "xtask": {},
}
GREPS = (
    ("C3.6", r"RESULT load-budget docker percent=(0\.\d+|1(\.0+)?)$", ["docs/research/containers-spike-0105/B2-1426-busy.log"], True),
    ("C3.7", r"RESULT load-budget wslc percent=(0\.\d+|1(\.0+)?)$", ["docs/research/containers-spike-0105/B2-1426-busy.log"], True),
)

sys.exit(
    checks.run(
        subject="feat(containers): read WSL containers through the engine tunnel (#1432)",
        report="docs/plans/containers-1426-b-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
        greps=GREPS,
    )
)
