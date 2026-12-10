#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-q2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ quota\\ reading\\ survives\\ a\\ restart\\ and\\ can\\ be\\ turned\\ off'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q2-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/quota/store.rs',
    'crates/ralphy-daemon/src/quota/store/tests.rs',
    'crates/ralphy-daemon/src/quota/setting.rs',
    'crates/ralphy-daemon/src/quota/setting/tests.rs',
    'crates/ralphy-daemon/src/quota.rs',
    'crates/ralphy-daemon/src/routes/api_quota.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_stored_quota_file_holds_only_the_pinned_fields', 'C1.2': 'a_stored_reading_survives_a_restart_with_its_time', 'C1.3': 'an_unreadable_quota_file_is_ignored', 'C1.4': 'the_quota_file_is_owner_only', 'C1.5': 'with_plan_quota_off_no_read_out_runs', 'C1.6': 'with_plan_quota_off_the_reply_shows_no_ring', 'C1.7': 'the_plan_quota_setting_is_read_again_each_tick'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
