#!/usr/bin/env python3
"""Stage 4 of epics-1271-1220-1116-1232-r10: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ui\\):\\ a\\ repo\\ row\\ that\\ is\\ not\\ current\\ shows\\ the\\ time\\ of\\ its\\ read'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r10-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-project.ts',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/ui-tests/wb-project.test.mjs',
    'changelog.d/1267.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C4.1': 'a repo row that is not current shows its last value and the time of its read', 'C4.2': 'a current repo row shows no stale mark'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C4.3', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
