#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ change\\ push\\ makes\\ the\\ next\\ repo\\ read\\ fresh'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r3-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/repo_facts.rs',
    'crates/ralphy-daemon/src/routes/ws_tree/conn.rs',
    'crates/ralphy-daemon/src/routes/presence.rs',
    'docs/ARCHITECTURE.md',
    'changelog.d/1261.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'a_head_dirty_nudge_makes_the_next_repos_read_fresh', 'C2.2': 'a_registry_change_makes_the_next_repos_read_fresh'}, timeout=5400)
V.assert_grep_nonzero('repo_facts::forget_repo|forget_repo\\(', ['crates/ralphy-daemon/src/routes/ws_tree/conn.rs'])
V.assert_grep_nonzero('^\\| Projects, peers.*5 s', ['docs/ARCHITECTURE.md'])
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.5', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
