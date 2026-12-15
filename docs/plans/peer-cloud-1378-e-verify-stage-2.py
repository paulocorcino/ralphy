#!/usr/bin/env python3
"""Stage 2 of peer-cloud-1378-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ restore\\ a\\ cloud\\ copy\\ into\\ a\\ peer\\ checkout\\ through\\ the\\ main\\ daemon'
REPORT = 'docs/plans/peer-cloud-1378-e-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer/tests.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/peer/client.rs',
    'crates/ralphy-daemon/src/vault/cloud/opened.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-targets.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-install.json',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'an_install_into_a_peer_checkout_goes_through_the_main_daemon', 'C2.2': 'an_entry_restored_into_a_peer_checkout_reaches_the_peer', 'C2.3': 'a_bearer_cannot_install_into_a_peer_checkout', 'C2.4': 'a_refused_peer_write_passes_its_status_on', 'C2.5': 'the_targets_list_peer_checkouts_with_their_host'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
