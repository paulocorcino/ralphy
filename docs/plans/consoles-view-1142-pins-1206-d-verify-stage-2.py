#!/usr/bin/env python3
"""Stage 2 of consoles-view-1142-pins-1206-d: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^feat\\(ade\\):\\ the\\ console\\ shortcuts\\ work\\ from\\ every\\ sidebar\\ view'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-d-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-console-menu.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/ui-tests/wb-console-menu-keys.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/DESIGN-SYSTEM.md',
    'docs/design-system/kbd.md',
    'docs/design-system/consoles-view.md',
    'changelog.d/1147.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the run shortcut opens the Projects view', 'C2.2': 'a digit from another view opens the menu', 'C2.3': 'the run shortcut never closes the menu', 'C2.4': 'a digit from the Projects view launches'}, timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
