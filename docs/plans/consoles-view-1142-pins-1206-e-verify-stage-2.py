#!/usr/bin/env python3
"""Stage 2 of consoles-view-1142-pins-1206-e: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^feat\\(ade\\):\\ a\\ context\\ menu\\ on\\ the\\ rows\\ of\\ the\\ Consoles\\ view'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-e-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/wb-context-menu-touch.ts',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/DESIGN-SYSTEM.md',
    'docs/design-system/consoles-view.md',
    'changelog.d/1148.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the row menu lists four actions', 'C2.2': 'a long press opens the row menu', 'C2.3': 'restart and close ask first', 'C2.4': 'an action on a gone console does nothing'}, timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
