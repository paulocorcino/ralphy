#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r5: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ui\\):\\ one\\ read\\ per\\ route\\ for\\ a\\ burst\\ of\\ triggers'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r5-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-projects-store.ts',
    'crates/ralphy-daemon/assets/ui/wb-projects-reads.ts',
    'crates/ralphy-daemon/assets/ui/wb-read-share.ts',
    'crates/ralphy-daemon/assets/ui/wb-connection-store.ts',
    'crates/ralphy-daemon/ui-tests/wb-read-share.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'a burst of five repos triggers sends one read in flight and one after it', 'C1.2': 'sessions dirty reads the sessions and not the attention list', 'C1.3': 'a reopen within two seconds of a tab visible read sends no read'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
