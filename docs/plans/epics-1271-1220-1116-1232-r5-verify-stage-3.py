#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-r5: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ui\\):\\ no\\ idle\\ clock\\ in\\ the\\ consoles\\ view,\\ and\\ the\\ board\\ keeps\\ its\\ last\\ list'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r5-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-state.ts',
    'crates/ralphy-daemon/assets/ui/wb-board.ts',
    'crates/ralphy-daemon/assets/ui/wb-board-reading.ts',
    'crates/ralphy-daemon/assets/ui/wb-board-store.ts',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-board-store.test.mjs',
    'changelog.d/1263.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'no clock runs with the consoles sidebar closed', 'C3.2': 'no clock runs while the tab is hidden', 'C3.3': 'the board keeps its last list marked as reading during a read'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
