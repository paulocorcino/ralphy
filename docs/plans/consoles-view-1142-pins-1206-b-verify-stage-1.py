#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-b: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r"^feat\\(daemon\\):\\ the\\ roster\\ serves\\ each\\ adapter's\\ mark"
REPORT = 'docs/plans/consoles-view-1142-pins-1206-b-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/claude.svg',
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/openai.svg',
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/opencode.svg',
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/kimi.svg',
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/githubcopilot.svg',
    'crates/ralphy-daemon/assets/ui/vendor/simple-icons/cursor.svg',
    'crates/ralphy-daemon/assets/ui/vendor/manifest.json',
    'crates/ralphy-daemon/src/roster.rs',
    'crates/ralphy-daemon/src/tests/agents_repos.rs',
    'docs/WORKBENCH-BUILD-GUIDE.md',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(/roster|agents_repos|vendor_manifest|served_shell/)'", expect={'C1.1': 'every_agent_has_a_mark', 'C1.2': 'the_agents_route_serves_each_mark', 'C1.3': 'vendored_files_match_the_manifest'}, timeout=3600)
V.assert_grep_nonzero(r'"simple-icons"', ['crates/ralphy-daemon/assets/ui/vendor/manifest.json'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
