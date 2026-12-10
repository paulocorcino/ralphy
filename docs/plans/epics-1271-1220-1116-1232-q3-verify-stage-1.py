#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-q3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^test\\(claude\\):\\ record\\ one\\ real\\ plan\\ quota\\ reply'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q3-stage-1-report.md'
FILES = [
    'docs/plans/epics-1271-1220-1116-1232-q3-record-claude.py',
    'crates/ralphy-agent-claude/tests/fixtures/usage_reply.json',
    'crates/ralphy-agent-claude/tests/fixtures/usage_reply_five_hour.json',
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
V.run_proofs('python docs/plans/epics-1271-1220-1116-1232-q3-record-claude.py --check crates/ralphy-agent-claude/tests/fixtures/usage_reply.json', expect={'C1.2': 'PASS no turn, token or cost'}, timeout=5400)
grep('C1.1', '\\"local_command\\"\\s*:\\s*\\"usage\\"', ['crates/ralphy-agent-claude/tests/fixtures/usage_reply.json'], want=True)
grep('C1.3', '[A-Za-z]:\\\\\\\\|/home/|/Users/|@[A-Za-z0-9-]+\\.[a-z]{2,}', ['crates/ralphy-agent-claude/tests/fixtures/usage_reply.json'], want=False)
grep('C1.4', 'files the Claude read', ['docs/adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
