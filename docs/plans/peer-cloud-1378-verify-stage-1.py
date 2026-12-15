#!/usr/bin/env python3
"""Stage 1 of peer-cloud-1378: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ peer\\ gives\\ its\\ vaults\\ to\\ its\\ main\\ daemon\\ and\\ records\\ the\\ result'
REPORT = 'docs/plans/peer-cloud-1378-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/state.rs',
    'crates/ralphy-daemon/src/vault/cloud/version.rs',
    'crates/ralphy-daemon/src/vault/cloud/version/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud/history.rs',
    'crates/ralphy-daemon/src/vault/cloud/install.rs',
    'crates/ralphy-daemon/src/vault/cloud/install/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud/schedule.rs',
    'crates/ralphy-daemon/src/vault/cloud/schedule/tests.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/tests.rs',
    'crates/ralphy-daemon/src/routes/api_telegram.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vault.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-result.json',
    'crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'a_send_of_given_bytes_writes_one_version_with_the_given_host_and_parent', 'C1.2': 'a_send_of_given_bytes_records_nothing_in_the_store', 'C1.3': 'a_send_of_given_bytes_keeps_the_newest_versions', 'C1.4': 'a_second_send_adds_a_version_and_keeps_one_meta_json', 'C1.5': 'the_vault_list_names_each_vault_checkout_with_its_size_and_hash', 'C1.6': 'the_vault_bytes_are_refused_while_the_switch_is_off', 'C1.7': 'a_page_session_cannot_call_the_routes_for_a_main_daemon', 'C1.8': 'a_result_for_another_vault_id_records_nothing', 'C1.9': 'a_sent_result_shows_in_the_vault_state_of_the_peer', 'C1.10': 'a_quota_full_result_raises_the_quota_request_on_the_peer', 'C1.11': 'a_daemon_with_no_connection_sends_nothing_after_a_change', 'C1.13': 'an_install_records_the_hash_of_the_installed_vault'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.12': 'the replies a main daemon reads from a peer keep their fields'}, timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
