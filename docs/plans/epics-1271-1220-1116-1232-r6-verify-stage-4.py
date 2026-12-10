#!/usr/bin/env python3
"""Stage 4 of epics-1271-1220-1116-1232-r6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^perf\\(daemon\\):\\ skip\\ run\\ folders\\ whose\\ final\\ snapshot\\ the\\ tick\\ holds'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r6-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/src/attention/finals.rs',
    'crates/ralphy-daemon/src/attention/tick.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C4.1': 'a_folder_whose_final_is_held_is_not_stated_again', 'C4.2': 'a_removed_folder_with_a_held_final_ends_its_request'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
