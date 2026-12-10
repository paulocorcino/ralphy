#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ usage\\ and\\ spend\\ share\\ one\\ usage\\ scan\\ off\\ the\\ reactor'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r2-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_usage.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/api_peer.rs',
    'crates/ralphy-daemon/src/tests/usage_scan_flight.rs',
    'crates/ralphy-daemon/src/tests.rs',
    'changelog.d/1260.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'usage_and_spend_scans_at_once_share_one_read', 'C2.2': 'usage_scans_with_different_since_do_not_share', 'C2.3': 'the_usage_scan_runs_off_the_reactor', 'C2.5': 'every_usage_route_scans_through_the_shared_scan'}, timeout=5400)
V.assert_grep_nonzero('## Measurement.*', ['docs/plans/epics-1271-1220-1116-1232-r2-stage-2-report.md'])
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.6', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
