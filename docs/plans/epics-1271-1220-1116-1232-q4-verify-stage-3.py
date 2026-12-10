#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-q4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(copilot\\):\\ the\\ Copilot\\ quota\\ read\\-out\\ and\\ the\\ Antigravity\\ and\\ Copilot\\ rings'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q4-stage-3-report.md'
FILES = [
    'crates/ralphy-agent-copilot/src/quota.rs',
    'crates/ralphy-agent-copilot/src/quota/tests.rs',
    'crates/ralphy-agent-copilot/src/lib.rs',
    'crates/ralphy-agent-copilot/src/bin/copilot_test_child.rs',
    'crates/ralphy-agent-copilot/tests/quota.rs',
    'crates/ralphy-cli/src/quota.rs',
    'crates/ralphy-cli/src/quota/tests.rs',
    'crates/ralphy-daemon/src/roster.rs',
    'changelog.d/1120.md',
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
V.run_proofs('cargo nextest run -p ralphy-agent-copilot --locked', expect={'C3.1': 'copilot_keeps_only_entries_with_a_limit', 'C3.2': 'copilot_with_no_limited_entry_has_no_quota', 'C3.3': 'copilot_reset_at_the_call_time_is_dropped', 'C3.4': 'the_copilot_read_out_sends_only_the_quota_call', 'C3.5': 'the_recorded_copilot_reply_parses'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C3.6': 'quota_read_covers_antigravity_and_copilot'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.7': 'the_roster_marks_the_agents_that_have_a_quota'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='C3.8', timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
