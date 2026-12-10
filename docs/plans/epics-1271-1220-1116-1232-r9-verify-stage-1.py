#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r9: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(core\\):\\ each\\ usage\\ ledger\\ row\\ names\\ its\\ run'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r9-stage-1-report.md'
FILES = [
    'crates/ralphy-core/src/ledger.rs',
    'crates/ralphy-core/src/runner/types.rs',
    'crates/ralphy-core/src/runner.rs',
    'crates/ralphy-core/src/ledger/tests.rs',
    'crates/ralphy-agent-codex/src/tests.rs',
    'crates/ralphy-cli/src/issues/tests.rs',
    'crates/ralphy-cli/src/run/report.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-core --locked', expect={'C1.1': 'a_new_ledger_row_carries_its_run_id', 'C1.2': 'an_old_ledger_row_without_run_id_still_reads', 'C1.3': 'the_run_level_line_carries_the_run_id'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
