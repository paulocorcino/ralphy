#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-r10: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ read\\ an\\ expensive\\ repo\\ off\\ the\\ request\\ path'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r10-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/repo_facts.rs',
    'crates/ralphy-daemon/src/routes/api_read.rs',
    'crates/ralphy-cli/src/doctor/projects.rs',
    'crates/ralphy-cli/src/doctor/probe.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.1': 'an_expensive_repo_is_not_read_on_the_request_path', 'C3.2': 'an_expensive_repo_is_read_again_by_the_slow_refresh'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C3.3': 'doctor_shows_the_read_cost_of_each_repo'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
