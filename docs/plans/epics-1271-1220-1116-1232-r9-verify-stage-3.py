#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-r9: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ spend\\ groups\\ rows\\ by\\ run,\\ and\\ the\\ runs\\ panel\\ shows\\ tokens'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r9-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/spend/deliveries.rs',
    'crates/ralphy-daemon/src/spend/rows.rs',
    'crates/ralphy-daemon/src/spend/deliveries/tests.rs',
    'crates/ralphy-daemon/assets/ui/wb-runs-tokens.ts',
    'crates/ralphy-daemon/assets/ui/wb-runs-panel.ts',
    'crates/ralphy-daemon/ui-tests/wb-runs-panel.test.mjs',
    'changelog.d/1269.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.1': 'deliveries_count_one_run_per_run_id', 'C3.2': 'rows_without_run_id_keep_the_old_grouping'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.3': 'the runs panel shows the tokens of the current run'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
