#!/usr/bin/env python3
"""Stage 2 of idle-consoles-789-b: the console gear menu holds Restart and Always on."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-2-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(ade\\): a console gear menu holds Restart and Always on$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'docs/DESIGN-SYSTEM.md',
        'docs/design-system/console-gear-menu.md',
        'crates/ralphy-daemon/assets/ui/wb-stage-chrome.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-gear.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-spawn.ts',
        'crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts',
        'crates/ralphy-daemon/assets/ui/styles/06-consoles.css',
        'crates/ralphy-daemon/ui-tests/wb-stage-chrome.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-console.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs',
        'crates/ralphy-daemon/assets/ui/wb-types.d.ts',
        'crates/ralphy-daemon/assets/ui/wb-window-state.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate('npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates', timeout=3600)
V.run_gate('node --test crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y -p typescript@7.0.2 tsc --noEmit -p crates/ralphy-daemon/assets/ui', timeout=1800)
V.run_gate('npx -y oxlint@1.97.0 --deny-warnings crates/ralphy-daemon/assets/ui crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y oxfmt@0.82.0 --check crates/ralphy-daemon/assets/ui/*.ts', timeout=1800)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
UI_CHROME_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-stage-chrome.test.mjs'
V.run_proof(UI_CHROME_TEST, expect=['the title bar has a gear and no restart button'], check="C2.1", timeout=900)
V.run_proof(UI_CHROME_TEST, expect=["the gear menu lists restart and always on"], check="C2.2", timeout=900)
V.run_proof(UI_CHROME_TEST, expect=["the always on switch writes the record"], check="C2.3", timeout=900)
UI_VIEW_MENU_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs'
V.run_proof(UI_VIEW_MENU_TEST, expect=['restart from the consoles view restarts the console'], check="C2.4", timeout=900)
V.assert_grep_nonzero(r"console-gear-menu\.md", ["docs/DESIGN-SYSTEM.md"])  # C2.5
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
