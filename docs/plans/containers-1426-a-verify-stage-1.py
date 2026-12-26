#!/usr/bin/env python3
"""Stage 1 of containers-1426-a. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "docs/research/containers-spike-0105.md",
    "docs/research/containers-spike-0105/M-1426-results.log",
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
]
GREPS = (
    ("C1.1", r"RESULT tunnel-sweep wslc left=0", ["docs/research/containers-spike-0105/M-1426-results.log"], True),
    ("C1.2", r"RESULT idle-timer wslc closed=yes", ["docs/research/containers-spike-0105/M-1426-results.log"], True),
    ("C1.3", r"RESULT shell-cleanup docker left=0", ["docs/research/containers-spike-0105/M-1426-results.log"], True),
    ("C1.4", r"RESULT shell-cleanup wslc left=0", ["docs/research/containers-spike-0105/M-1426-results.log"], True),
    ("C1.5", r"the CLI\s+fallback of D2 covers", ["docs/adr/0105-the-ade-shows-the-containers-of-each-host.md"], False),
)

sys.exit(
    checks.run(
        subject="docs(containers): measure the tunnels, the idle timer and the shell cleanup (#1432, #1435)",
        report="docs/plans/containers-1426-a-stage-1-report.md",
        files=FILES,
        greps=GREPS,
    )
)
