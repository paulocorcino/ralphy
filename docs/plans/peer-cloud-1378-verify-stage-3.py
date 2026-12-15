#!/usr/bin/env python3
"""Stage 3 of peer-cloud-1378: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ peer\\ keeps\\ a\\ pending\\ change\\ until\\ a\\ main\\ daemon\\ sends\\ it'
REPORT = 'docs/plans/peer-cloud-1378-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud/state.rs',
    'crates/ralphy-daemon/src/vault/cloud/schedule.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main.rs',
    'crates/ralphy-daemon/src/vault/cloud/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud/history/tests.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/cloud.rs',
    'crates/ralphy-daemon/src/attention/telegram.rs',
    'crates/ralphy-daemon/src/attention/tick.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json',
    'crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs',
    'crates/ralphy-daemon/src/peer/cloud_sender.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/pending_tests.rs',
]
GLOBS = []


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        for p in (sorted(TREE.glob(rel)) if any(c in rel for c in '*?[') else [TREE / rel]):
            for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
                if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                    hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C3.1': 'a_change_with_no_connection_keeps_pending_since', 'C3.2': 'a_change_pending_for_a_day_raises_a_request', 'C3.3': 'a_change_pending_under_a_day_raises_none', 'C3.4': 'a_result_for_an_older_hash_keeps_the_change_pending', 'C3.5': 'a_recorded_send_clears_the_pending_change_and_its_request', 'C3.7': 'a_vault_created_on_a_peer_after_start_is_sent', 'C3.8': 'a_main_that_comes_back_sends_the_pending_change', 'C3.9': 'an_install_clears_the_pending_change'}, timeout=5400)
grep('C3.6', 'PENDING_ALERT_AFTER: Duration = Duration::from_hours\\(24\\)', ['crates/ralphy-daemon/src/vault/cloud/pending.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
