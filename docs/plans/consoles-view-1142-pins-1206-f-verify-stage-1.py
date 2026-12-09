#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-f: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^chore\\(lint\\):\\ raise\\ oxlint,\\ typos,\\ html\\-validate\\ and\\ stylelint'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-f-stage-1-report.md'
FILES = [
    '.github/workflows/ci.yml',
    'crates/xtask/src/gate/steps.rs',
    'crates/xtask/tests/ratchets/tool_pins.rs',
    'docs/lint/gate.py',
    'docs/lint/lint-transition.md',
    'docs/lint/pins.txt',
    'docs/plans/consoles-view-1142-pins-1206-f-tool-research.md',
    '_typos.toml',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate', timeout=3600)
V.run_proofs("cargo nextest run -p xtask --locked -E 'test(/tool_pins|gate_mirrors|locked/)'", expect={'C1.1': 'tool_pins'}, timeout=3600)
V.assert_grep_nonzero(r'TYPOS_VERSION: "1\.53\.0"', ['.github/workflows/ci.yml'])
V.assert_grep_nonzero(r'html-validate@11\.27\.0', ['crates/xtask/src/gate/steps.rs'])
V.assert_grep_nonzero(r'stylelint@18\.2\.0', ['crates/xtask/src/gate/steps.rs'])
V.assert_grep_nonzero(r'[0-9a-f]{64}', ['docs/plans/consoles-view-1142-pins-1206-f-tool-research.md'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
