#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-q2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ plan\\ quota\\ of\\ a\\ peer\\ project\\ comes\\ from\\ that\\ peer'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q2-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_quota.rs',
    'crates/ralphy-daemon/src/routes/api_quota/peer.rs',
    'crates/ralphy-daemon/tests/quota_peer.rs',
    'docs/ARCHITECTURE.md',
    'docs/adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'a_peer_project_shows_the_peer_reading', 'C2.2': 'a_silent_peer_gives_no_reading', 'C2.3': 'a_peer_without_the_quota_route_gives_no_reading', 'C2.4': 'only_the_peer_that_holds_the_project_is_asked', 'C2.5': 'a_local_quota_request_is_interest_on_that_daemon'}, timeout=5400)
grep('C2.6', 'PEER_PROTOCOL_VERSION', ['docs/adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
