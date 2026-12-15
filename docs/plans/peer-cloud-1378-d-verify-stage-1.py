#!/usr/bin/env python3
"""Stage 1 of peer-cloud-1378-d: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ peer\\ keeps\\ a\\ pending\\ change\\ and\\ asks\\ for\\ attention\\ after\\ a\\ day'
REPORT = 'docs/plans/peer-cloud-1378-d-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud/state.rs',
    'crates/ralphy-daemon/src/vault/cloud/schedule.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main.rs',
    'crates/ralphy-daemon/src/vault/cloud/install.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/cloud.rs',
    'crates/ralphy-daemon/src/attention/tick.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json',
    'crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs',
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
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'a_change_with_no_connection_keeps_pending_since', 'C1.2': 'a_change_pending_for_a_day_raises_a_request', 'C1.3': 'a_change_pending_under_a_day_raises_none', 'C1.4': 'a_result_for_an_older_hash_keeps_the_change_pending', 'C1.5': 'a_recorded_send_clears_the_pending_change_and_its_request'}, timeout=5400)
grep('C1.6', 'PENDING_ALERT_AFTER: Duration = Duration::from_hours\\(24\\)', ['crates/ralphy-daemon/src/vault/cloud/pending.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
