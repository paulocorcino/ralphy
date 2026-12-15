#!/usr/bin/env python3
"""Stage 2 of peer-cloud-1378: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ main\\ daemon\\ sends\\ the\\ vaults\\ of\\ the\\ peers\\ whose\\ cloud\\ claim\\ it\\ holds'
REPORT = 'docs/plans/peer-cloud-1378-stage-2-report.md'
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
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json',
    'crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs',
    'crates/ralphy-daemon/src/peer/cloud_sender.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/tests.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/claim.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/claim_tests.rs',
    'crates/ralphy-daemon/src/peer.rs',
    'crates/ralphy-daemon/src/peer/client.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'a_vault_write_in_a_peer_checkout_nudges_its_root', 'C2.2': 'a_peer_vault_change_sends_one_version_labeled_with_the_peer_host', 'C2.3': 'another_file_change_in_a_peer_checkout_sends_nothing', 'C2.4': 'a_peer_with_its_switch_off_gets_no_send', 'C2.5': 'a_peer_with_its_own_connection_is_not_watched', 'C2.6': 'the_sent_version_is_recorded_on_the_peer_and_is_the_next_parent', 'C2.7': 'a_full_quota_is_recorded_on_the_peer_as_a_local_send_records_it', 'C2.9': 'the_peer_takes_one_cloud_claim_at_a_time', 'C2.10': 'a_claim_that_was_not_renewed_ends_after_three_minutes', 'C2.11': 'a_peer_with_its_own_connection_refuses_the_cloud_claim', 'C2.12': 'a_cloud_claim_with_a_bad_id_is_refused', 'C2.13': 'a_page_cannot_claim_a_peer_for_cloud_sends', 'C2.14': 'the_vault_bytes_go_only_to_the_holder_of_the_claim', 'C2.15': 'the_vault_list_names_the_holder_of_the_claim', 'C2.17': 'only_the_main_that_holds_the_claim_sends', 'C2.18': 'another_main_sends_after_the_claim_ends', 'C2.19': 'an_older_peer_that_answers_404_gets_no_send'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.16': 'the reply of a cloud claim keeps its fields'}, timeout=1800)
grep('C2.8', 'VAULT_LIST_EVERY: Duration = Duration::from_mins\\(5\\)', ['crates/ralphy-daemon/src/peer/cloud_sender.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
