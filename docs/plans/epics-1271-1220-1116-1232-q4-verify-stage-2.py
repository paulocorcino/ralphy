#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-q4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(antigravity\\):\\ the\\ Antigravity\\ quota\\ read\\-out'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q4-stage-2-report.md'
FILES = [
    'crates/ralphy-agent-antigravity/src/quota.rs',
    'crates/ralphy-agent-antigravity/src/quota/tests.rs',
    'crates/ralphy-agent-antigravity/src/lib.rs',
    'crates/ralphy-agent-antigravity/src/bin/agy_test_child.rs',
    'crates/ralphy-agent-antigravity/tests/quota.rs',
    'crates/ralphy-agent-antigravity/tests/fixtures/quota_report_unused.json',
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
V.run_proofs('cargo nextest run -p ralphy-agent-antigravity --locked', expect={'C2.1': 'the_antigravity_reading_keeps_every_group', 'C2.2': 'an_unused_antigravity_limit_has_no_reset_time', 'C2.3': 'the_quota_reset_comes_from_the_exhausted_bucket_of_the_models_group', 'C2.4': 'the_antigravity_quota_read_turns_auto_update_off', 'C2.5': 'the_antigravity_quota_read_runs_in_the_owned_root'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
