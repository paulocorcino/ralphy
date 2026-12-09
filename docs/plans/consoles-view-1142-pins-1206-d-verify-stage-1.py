#!/usr/bin/env python3
"""Stage 1 of consoles-view-1142-pins-1206-d: scope, stage gates and proofs."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

os.chdir(Path(__file__).resolve().parents[2])
SUBJECT = r'^feat\(ade\):\ open\ the\ Consoles\ menu\ from\ the\ Consoles\ view'
REPORT = 'docs/plans/consoles-view-1142-pins-1206-d-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-console-menu.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.part.html',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/wb-attention.ts',
    'crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css',
    'crates/ralphy-daemon/assets/ui/styles/05-workspace.css',
    'crates/ralphy-daemon/ui-tests/wb-console-menu.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-consoles-tab-menus.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-consoles-tab.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-console-tabs-place.test.mjs',
    'crates/ralphy-daemon/ui-tests/harness.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'crates/ralphy-daemon/src/tests/stage_plane.rs',
    'crates/ralphy-daemon/src/tests/console_frame.rs',
    'crates/ralphy-daemon/src/tests/families.rs',
    'crates/ralphy-daemon/src/tests/stage_fence_list.rs',
    'crates/ralphy-daemon/src/tests/stage_fences.rs',
    'docs/design-system/dropdown.md',
    'tests/browser/fence/wb_fence_343.py',
    'tests/browser/agents/wb_agents_version.py',
    'tests/browser/agents/wb_silent_console.py',
    'tests/browser/agents/wb_agents_304.py',
    'tests/browser/agents/wb_agent_state.py',
    'tests/browser/worktree/wb_worktree_405.py',
    'tests/browser/worktree/wb_worktree_408.py',
    'tests/browser/worktree/wb_worktree_409.py',
    'tests/browser/worktree/wb_worktree_411.py',
    'tests/browser/worktree/wb_worktree_412.py',
    'tests/browser/changes/wb_diff_311.py',
    'tests/browser/desk/wb_pan_337.py',
    'tests/browser/desk/wb_frame_338.py',
    'tests/browser/console/wb_console_names_479.py',
    'tests/browser/workbench/wb_toolbar_menu_phone.py',
    'tests/browser/workbench/wb_design_measure.py',
]

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=3600)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'the plus opens the Consoles menu', 'C1.2': 'the Consoles menu stays inside the viewport'}, timeout=3600)
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E \"test(/stage_plane|console_frame|families|stage_fence|served_shell/)\"", expect={'C1.3': ['stage_plane'], 'C1.4': ['console_frame']}, timeout=3600)
V.assert_grep_zero(r'toggleWindowMenu|window-menu|windowList', ['crates/ralphy-daemon/assets/ui', 'tests/browser'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
