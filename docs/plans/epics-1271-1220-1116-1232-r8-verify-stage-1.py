#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r8: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ console\\ end\\ keeps\\ its\\ exit\\ code\\ and\\ cause'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r8-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/audit.rs',
    'crates/ralphy-daemon/src/audit/kinds.rs',
    'crates/ralphy-daemon/src/audit/logins.rs',
    'crates/ralphy-daemon/src/session.rs',
    'crates/ralphy-daemon/src/session/manager/pump.rs',
    'crates/ralphy-daemon/src/routes/ws_session/outbound.rs',
    'crates/ralphy-daemon/src/bin/session_test_child.rs',
    'crates/ralphy-daemon/src/session/manager/tests/end.rs',
    'crates/ralphy-daemon/src/session/manager/tests.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_console_whose_child_exits_with_3_ends_with_code_3_and_cause_exited', 'C1.2': 'a_closed_console_ends_with_cause_closed', 'C1.3': 'the_audit_log_has_a_console_end_line_for_each_launch'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
