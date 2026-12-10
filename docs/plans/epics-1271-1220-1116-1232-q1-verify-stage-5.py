#!/usr/bin/env python3
"""Stage 5 of epics-1271-1220-1116-1232-q1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ plan\\ quota\\ ring\\ in\\ the\\ Consoles\\ menu'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q1-stage-5-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-quota.ts',
    'crates/ralphy-daemon/assets/ui/wb-console-menu.ts',
    'crates/ralphy-daemon/assets/ui/wb-agents.ts',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/styles/05-workspace.css',
    'crates/ralphy-daemon/ui-tests/wb-quota.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/agents/wb_quota_ring_1117.py',
    'changelog.d/1117.md',
]


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        p = TREE / rel
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test crates/ralphy-daemon/ui-tests', expect={'C5.1': 'a row with no quota keeps an empty ring slot', 'C5.2': 'the ring shows the used percent or a dash', 'C5.3': 'a full five-hour window marks the ring', 'C5.4': 'the details list each limit with its reset and the age', 'C5.5': 'the quota poll runs only while visible with a project open'}, timeout=5400)
V.run_proofs('python tests/browser/agents/wb_quota_ring_1117.py', expect={'C5.6': 'PASS the ring opens the details, not a console'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='C5.7', timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
