#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^perf\\(daemon\\):\\ set\\ up\\ tree\\ watches\\ off\\ the\\ reactor\\ and\\ stop\\ sweeping\\ per\\ poll'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r6-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/ws_tree/conn.rs',
    'crates/ralphy-daemon/src/routes/api_peer.rs',
    'crates/ralphy-daemon/src/tests/reactor_pins.rs',
    'crates/ralphy-daemon/src/tests.rs',
    'changelog.d/1264.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_tree_watch_setup_runs_in_blocking_read', 'C1.3': 'an_idle_peer_watch_subscription_still_expires_on_the_timer'}, timeout=5400)
V.assert_grep_zero('\\.sweep\\(', ['crates/ralphy-daemon/src/routes/api_peer.rs'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
