#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-r8: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ui\\):\\ a\\ console\\ shows\\ its\\ exit\\ code,\\ model\\ and\\ current\\ tool'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r8-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-console-frames.ts',
    'crates/ralphy-daemon/assets/ui/wb-console-ended.ts',
    'crates/ralphy-daemon/assets/ui/wb-console-session.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts',
    'crates/ralphy-daemon/assets/ui/globals-sessions.d.ts',
    'crates/ralphy-daemon/ui-tests/wb-console-ended.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'changelog.d/1268.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'an ended console shows its exit code', 'C3.2': 'a closed console says it was closed', 'C3.3': 'a console row shows the model and the current tool'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
