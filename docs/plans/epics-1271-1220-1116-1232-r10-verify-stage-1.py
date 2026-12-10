#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r10: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^test\\(git\\-read\\):\\ the\\ dirty\\ read\\ on\\ stale\\ stat\\ data,\\ untracked\\ and\\ changed\\ files'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r10-stage-1-report.md'
FILES = [
    'crates/ralphy-git-read/src/lib.rs',
    'crates/ralphy-git-read/src/dirty_read_tests.rs',
    'crates/ralphy-git-read/src/dirty.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-git-read --locked', expect={'C1.1': 'a_stat_only_change_is_not_dirty', 'C1.2': 'an_untracked_file_makes_the_repo_dirty', 'C1.3': 'a_content_change_makes_the_repo_dirty'}, timeout=5400)
V.assert_grep_nonzero('^## Spike result', ['docs/plans/epics-1271-1220-1116-1232-r10-stage-1-report.md'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
