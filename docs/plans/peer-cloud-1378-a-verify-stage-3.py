#!/usr/bin/env python3
"""Stage 3 of peer-cloud-1378-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ main\\ daemon\\ sends\\ the\\ vaults\\ of\\ a\\ peer\\ with\\ no\\ connection'
REPORT = 'docs/plans/peer-cloud-1378-a-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/peer/cloud_sender.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/tests.rs',
    'crates/ralphy-daemon/src/peer.rs',
    'crates/ralphy-daemon/src/peer/client.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'changelog.d/1379.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C3.1': 'a_vault_write_in_a_peer_checkout_nudges_its_root', 'C3.2': 'a_peer_vault_change_sends_one_version_labeled_with_the_peer_host', 'C3.3': 'another_file_change_in_a_peer_checkout_sends_nothing', 'C3.4': 'a_peer_with_its_switch_off_gets_no_send', 'C3.5': 'a_peer_with_its_own_connection_is_not_watched', 'C3.6': 'the_sent_version_is_recorded_on_the_peer_and_is_the_next_parent', 'C3.7': 'a_full_quota_is_recorded_on_the_peer_as_a_local_send_records_it'}, timeout=5400)
grep('C3.8', 'VAULT_LIST_EVERY: Duration = Duration::from_mins\\(5\\)', ['crates/ralphy-daemon/src/peer/cloud_sender.rs'], want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=1800, gate='C3.9', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
