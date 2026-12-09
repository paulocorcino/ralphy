#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-c: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r"^feat\\(ade\\):\\ show\\ each\\ console's\\ state\\ and\\ time\\ in\\ the\\ Consoles\\ view"
REPORT = 'docs/plans/consoles-view-1142-pins-1206-c-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-state.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/consoles-view/wb_consoles_view_state.py',
    'tests/browser/README.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'a working row shows the spinner', 'C1.2': 'a waiting row shows the haloed dot', 'C1.3': 'a done row is dimmed', 'C1.4': 'silent unknown and plain keep their dots', 'C1.5': 'the time follows since'}, timeout=3600)
V.run_proofs('python tests/browser/consoles-view/wb_consoles_view_state.py', expect={'C1.6': 'spinner and halo move', 'C1.7': 'reduced motion stands still'}, timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
