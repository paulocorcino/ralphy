#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-a: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r"^feat\\(ade\\):\\ list\\ the\\ open\\ project's\\ consoles\\ above\\ Files"
REPORT = 'docs/plans/consoles-view-1142-pins-1206-a-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'crates/ralphy-daemon/ui-tests/harness.mjs',
    'docs/DESIGN-SYSTEM.md',
    'docs/design-system/consoles-view.md',
    'changelog.d/1144.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'consoles view lists only the open project', 'C1.2': 'consoles view follows the open project', 'C1.3': 'consoles view names the worktree outside primary', 'C1.4': 'consoles view keeps the open order', 'C1.5': 'consoles view keeps an exited console', 'C1.6': 'consoles view says when the project has none', 'C1.7': 'consoles view keeps the fold'}, timeout=3600)
V.assert_grep_nonzero(r'part: wb-consoles-view\.part\.html', ['crates/ralphy-daemon/assets/ui/index.html'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
