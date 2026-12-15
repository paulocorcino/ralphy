#!/usr/bin/env python3
"""Stage 1 of peer-cloud-1378-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ peer\\ takes\\ the\\ cloud\\ claim\\ of\\ one\\ main\\ daemon\\ at\\ a\\ time'
REPORT = 'docs/plans/peer-cloud-1378-b-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/telegram_state.rs',
    'crates/ralphy-daemon/src/main_claim.rs',
    'crates/ralphy-daemon/src/main_claim/tests.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/shared.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/claim_tests.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main.json',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'the_peer_takes_one_cloud_claim_at_a_time', 'C1.2': 'a_claim_that_was_not_renewed_ends_after_three_minutes', 'C1.3': 'a_peer_with_its_own_connection_refuses_the_cloud_claim', 'C1.4': 'a_cloud_claim_with_a_bad_id_is_refused', 'C1.5': 'a_page_cannot_claim_a_peer_for_cloud_sends', 'C1.6': 'the_vault_bytes_go_only_to_the_holder_of_the_claim', 'C1.7': 'the_vault_list_names_the_holder_of_the_claim'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.8': 'the reply of a cloud claim keeps its fields'}, timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
