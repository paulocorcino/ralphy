#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-r6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^perf\\(daemon\\):\\ keep\\ the\\ console\\ status\\ file\\ open\\ between\\ reads'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r6-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/session/manager/agent_status.rs',
    'crates/ralphy-daemon/src/agent_state/status_files.rs',
    'crates/ralphy-daemon/src/session/manager/pump.rs',
    'crates/ralphy-daemon/src/session/manager/tests/agent_state.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.1': 'appended_status_lines_are_read_with_the_file_kept_open', 'C3.2': 'a_truncated_status_file_is_read_again_from_the_start', 'C3.3': 'the_status_files_are_removed_at_console_end'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
