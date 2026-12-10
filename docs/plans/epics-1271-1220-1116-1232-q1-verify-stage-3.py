#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-q1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ quota\\ state,\\ its\\ schedule\\ and\\ its\\ fold'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q1-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/quota.rs',
    'crates/ralphy-daemon/src/quota/schedule.rs',
    'crates/ralphy-daemon/src/quota/fold.rs',
    'crates/ralphy-daemon/src/quota/reading.rs',
    'crates/ralphy-daemon/src/quota/runner.rs',
    'crates/ralphy-daemon/src/quota/tests.rs',
    'crates/ralphy-daemon/src/lib.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.1': 'the_quota_schedule_reads_only_when_due', 'C3.2': 'a_second_read_of_an_agent_waits_for_the_first', 'C3.3': 'the_wait_after_a_failed_read_grows', 'C3.4': 'a_reading_older_than_45_minutes_is_not_shown', 'C3.5': 'a_window_past_its_reset_is_dropped', 'C3.6': 'the_ring_shows_the_highest_weekly_limit', 'C3.7': 'the_five_hour_mark_follows_only_the_ring_group', 'C3.8': 'a_failed_read_keeps_the_last_reading', 'C3.9': 'the_log_of_a_failed_read_names_the_reason_only', 'C3.10': 'the_quota_child_runs_in_the_empty_store_folder'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
