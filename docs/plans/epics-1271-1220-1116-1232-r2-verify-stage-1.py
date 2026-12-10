#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ single\\-flight\\ helper\\ for\\ shared\\ reads'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r2-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/single_flight.rs',
    'crates/ralphy-daemon/src/lib.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'concurrent_callers_of_one_key_start_one_read', 'C1.2': 'a_failed_read_is_not_kept', 'C1.3': 'a_read_after_the_ttl_starts_a_new_one', 'C1.4': 'forget_ends_the_kept_value_early', 'C1.5': 'a_zero_ttl_keeps_nothing_after_the_read', 'C1.6': 'a_dropped_caller_does_not_cancel_the_shared_read'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
