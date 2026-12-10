#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ log\\ request\\ counts\\ and\\ times\\ per\\ route\\ once\\ a\\ minute'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r1-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/route_counts.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/dispatch/spawn.rs',
    'crates/ralphy-git-read/src/lib.rs',
    'changelog.d/1259.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_minute_line_holds_count_median_and_max_per_route', 'C1.2': 'the_minute_line_holds_the_children_started_in_the_minute', 'C1.3': 'no_line_is_written_for_a_minute_with_no_request', 'C1.4': 'the_line_names_the_route_template_and_no_value'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-git-read --locked', expect={'C1.5': 'every_git_spawn_is_counted'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C1.6', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
