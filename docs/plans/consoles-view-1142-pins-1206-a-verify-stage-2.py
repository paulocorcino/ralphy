#!/usr/bin/env python3
"""Stage 2 of consoles-view-1142-pins-1206-a: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^feat\\(ade\\):\\ reveal\\ a\\ console\\ from\\ the\\ Consoles\\ view'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-a-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view-reveal.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'double click reveals the console', 'C2.2': 'reveal shows the Consoles tab first', 'C2.3': "reveal opens the console's own tab", 'C2.4': 'enter reveals the selected row'}, timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
