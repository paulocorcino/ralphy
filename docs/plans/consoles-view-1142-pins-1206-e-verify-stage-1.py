#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-e: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^feat\(ade\):\ select\ a\ console\ from\ the\ list\ and\ flash\ its\ window'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-e-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-gestures.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/styles/06-consoles.css',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view-gestures.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'crates/ralphy-daemon/assets/ui/wb-stage-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-console-api.ts',
    'tests/browser/consoles-view/wb_consoles_view_gestures.py',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'a click flashes a window in view', 'C1.2': 'a click never moves the canvas', 'C1.3': 'a tap closes the sidebar and reveals'}, timeout=3600)
V.run_proofs('python tests/browser/consoles-view/wb_consoles_view_gestures.py', expect={'C1.4': 'flash in view', 'C1.5': 'double click slides'}, timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
