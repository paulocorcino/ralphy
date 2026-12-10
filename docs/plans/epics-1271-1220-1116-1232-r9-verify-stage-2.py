#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r9: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ the\\ run\\ snapshot\\ carries\\ the\\ tokens\\ of\\ each\\ phase'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r9-stage-2-report.md'
FILES = [
    'crates/ralphy-run-snapshot/src/document.rs',
    'crates/ralphy-run-snapshot/src/read.rs',
    'crates/ralphy-cli/src/runstate/snapshot.rs',
    'crates/ralphy-cli/src/runstate/snapshot/tests.rs',
    'crates/ralphy-cli/src/runstate/state.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'the_snapshot_carries_the_tokens_of_each_phase'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-run-snapshot --locked', expect={'C2.2': 'a_snapshot_without_tokens_still_reads'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
