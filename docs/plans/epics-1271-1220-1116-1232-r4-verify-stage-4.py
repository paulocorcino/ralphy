#!/usr/bin/env python3
"""Stage 4 of epics-1271-1220-1116-1232-r4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ one\\ peer\\ tree\\ poller\\ per\\ peer\\ project'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r4-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/ws_tree/peer_poll.rs',
    'crates/ralphy-daemon/src/routes/ws_tree/peer_pollers.rs',
    'crates/ralphy-daemon/src/routes/ws_tree.rs',
    'crates/ralphy-daemon/src/routes/ws_tree/conn.rs',
    'crates/ralphy-daemon/src/routes.rs',
]
GLOBS = ['crates/ralphy-daemon/src/routes/ws_tree/peer_poll/*.rs']


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C4.1': 'two_tabs_watching_one_peer_project_make_one_long_poll', 'C4.2': 'the_shared_peer_poller_stops_after_its_last_watcher'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
