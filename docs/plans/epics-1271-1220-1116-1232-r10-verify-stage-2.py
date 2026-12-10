#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r10: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ repo\\ list\\ answers\\ inside\\ a\\ time\\ budget'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r10-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/repo_facts.rs',
    'crates/ralphy-daemon/src/routes/api_read.rs',
    'crates/ralphy-daemon/src/fleet.rs',
    'crates/ralphy-daemon/src/peer.rs',
    'crates/ralphy-daemon/src/routes/presence.rs',
    'crates/ralphy-daemon/src/tests/repo_budget.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'a_slow_repo_comes_back_not_current_with_read_at', 'C2.2': 'a_repos_dirty_push_follows_the_slow_read', 'C2.3': 'one_slow_repo_keeps_its_peer_answered_in_the_fleet', 'C2.4': 'an_old_peer_repo_row_without_the_new_fields_still_parses'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
