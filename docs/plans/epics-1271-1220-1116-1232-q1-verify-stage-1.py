#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-q1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(core,codex\\):\\ the\\ quota\\ reading\\ and\\ the\\ Codex\\ read\\-out'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q1-stage-1-report.md'
FILES = [
    'crates/ralphy-core/src/quota.rs',
    'crates/ralphy-core/src/quota/tests.rs',
    'crates/ralphy-core/src/lib.rs',
    'crates/ralphy-agent-codex/src/quota.rs',
    'crates/ralphy-agent-codex/src/quota/tests.rs',
    'crates/ralphy-agent-codex/src/lib.rs',
    'crates/ralphy-agent-codex/src/bin/codex_test_child.rs',
    'crates/ralphy-agent-codex/tests/quota.rs',
    'crates/ralphy-agent-codex/tests/fixtures/rate_limits_read.json',
    'crates/ralphy-agent-codex/Cargo.toml',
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
V.run_proofs('cargo nextest run -p ralphy-core -p ralphy-agent-codex --locked', expect={'C1.1': 'codex_windows_are_known_by_their_length', 'C1.2': 'the_codex_read_out_sends_only_the_rate_limit_calls', 'C1.3': 'the_codex_reading_keeps_no_account_id', 'C1.4': 'an_unreadable_codex_reply_fails_without_its_text', 'C1.5': 'a_silent_codex_is_stopped_at_the_read_limit', 'C1.6': 'no_reset_time_for_an_unused_limit_or_a_past_one', 'C1.7': 'a_quota_reading_serializes_to_the_cli_shape'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
