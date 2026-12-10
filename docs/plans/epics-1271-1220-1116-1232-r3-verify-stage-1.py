#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ read\\ the\\ git\\ facts\\ of\\ a\\ repo\\ once\\ for\\ every\\ caller'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r3-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/repo_facts.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/single_flight.rs',
    'crates/ralphy-daemon/src/routes/api_read.rs',
    'crates/ralphy-daemon/src/fleet.rs',
    'crates/ralphy-daemon/src/routes/api_fleet.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/tests/repo_facts_reads.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'five_callers_of_repos_and_fleet_start_the_git_of_one', 'C1.2': 'fleet_with_no_peers_starts_no_git', 'C1.3': 'a_repos_read_after_the_ttl_runs_git_again', 'C1.4': 'a_failed_repo_facts_read_is_not_kept', 'C1.5': 'get_if_read_never_starts_a_read'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
