#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-q3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(claude\\):\\ the\\ Claude\\ quota\\ read\\-out\\ and\\ its\\ lock\\ rules'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q3-stage-2-report.md'
FILES = [
    'crates/ralphy-core/src/quota.rs',
    'crates/ralphy-agent-claude/src/quota.rs',
    'crates/ralphy-agent-claude/src/quota/tests.rs',
    'crates/ralphy-agent-claude/src/lib.rs',
    'crates/ralphy-agent-claude/src/bin/claude_test_child.rs',
    'crates/ralphy-agent-claude/tests/quota.rs',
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
V.run_proofs('cargo nextest run -p ralphy-core -p ralphy-agent-claude --locked', expect={'C2.1': 'the_claude_read_out_runs_with_the_exact_arguments', 'C2.2': 'every_unsafe_claude_reply_locks_the_read_out', 'C2.3': 'the_claude_reading_keeps_only_the_limit_lines', 'C2.4': 'the_claude_reading_keeps_every_weekly_limit', 'C2.5': 'the_recorded_claude_reply_parses'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
