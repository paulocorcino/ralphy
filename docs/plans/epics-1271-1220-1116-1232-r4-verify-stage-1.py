#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ share\\ one\\ request\\ per\\ peer\\ among\\ every\\ reader'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r4-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/peer/join.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/api_sessions.rs',
    'crates/ralphy-daemon/src/routes/api_telegram.rs',
    'crates/ralphy-daemon/src/routes/api_attention.rs',
    'crates/ralphy-daemon/src/attention/tick.rs',
    'crates/ralphy-daemon/src/attention/telegram/notifier.rs',
    'crates/ralphy-daemon/src/tests/peer_join_shared.rs',
    'crates/ralphy-daemon/src/tests.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'concurrent_session_reads_make_one_request_per_peer', 'C1.2': 'a_peer_join_answer_is_kept_for_one_second', 'C1.3': 'the_notifier_asks_each_peer_four_times_a_minute'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
