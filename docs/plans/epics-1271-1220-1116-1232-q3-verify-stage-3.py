#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-q3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ Claude\\ ring\\ and\\ the\\ lock\\ of\\ its\\ read\\-out'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q3-stage-3-report.md'
FILES = [
    'crates/ralphy-cli/src/quota.rs',
    'crates/ralphy-cli/src/quota/tests.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/quota.read--locked.json',
    'crates/ralphy-daemon/src/quota/lock.rs',
    'crates/ralphy-daemon/src/quota/lock/tests.rs',
    'crates/ralphy-daemon/src/quota.rs',
    'crates/ralphy-daemon/src/quota/reading.rs',
    'crates/ralphy-daemon/src/roster.rs',
    'docs/adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md',
    'changelog.d/1119.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C3.1': 'a_locked_claude_read_prints_locked'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.2': 'a_locked_claude_read_out_waits_for_a_new_version', 'C3.3': 'the_claude_lock_survives_a_restart', 'C3.4': 'the_claude_lock_file_is_owner_only', 'C3.5': 'the_roster_marks_the_agents_that_have_a_quota'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='C3.7', timeout=1800)
grep('C3.6', 'statusLine', ['crates/ralphy-agent-claude/src/quota.rs', 'crates/ralphy-daemon/src/quota', 'crates/ralphy-daemon/src/quota.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
