#!/usr/bin/env python3
"""Stage 2 of consoles-view-1142-pins-1206-b: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r"^feat\\(ade\\):\\ show\\ each\\ console's\\ adapter\\ mark"
REPORT = 'docs/plans/consoles-view-1142-pins-1206-b-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-agents.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-mark.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view-mark.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/design-system/consoles-view.md',
    'changelog.d/1145.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'a row shows its adapter logo', 'C2.2': 'a row shows the monogram', 'C2.3': 'a row without a mark shows the terminal icon', 'C2.4': 'the mark svg is sanitized'}, timeout=3600)
V.assert_grep_zero(r'(?i)[\x22\x27\x60](claude|codex|opencode|kimi|copilot|cursor|antigravity)[\x22\x27\x60]', ['crates/ralphy-daemon/assets/ui/wb-consoles-view.ts', 'crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts', 'crates/ralphy-daemon/assets/ui/wb-consoles-view-mark.ts'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
