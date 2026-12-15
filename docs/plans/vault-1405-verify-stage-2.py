#!/usr/bin/env python3
"""Stage 2 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(vault\\):\\ the\\ daemon\\ keeps\\ the\\ vault\\ it\\ last\\ wrote,\\ and\\ keeps\\ the\\ vault\\ out\\ of\\ git'
REPORT = 'docs/plans/vault-1405-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/keystore.rs',
    'crates/ralphy-daemon/src/vault/capture/vault_file.rs',
    'crates/ralphy-daemon/src/vault/capture.rs',
    'crates/ralphy-daemon/src/vault/changed.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/exclude.rs',
    'crates/ralphy-daemon/src/vault/verbs/entries.rs',
    'crates/ralphy-daemon/src/vault/verbs/open.rs',
    'crates/ralphy-daemon/src/vault/verbs/conflict.rs',
    'crates/ralphy-daemon/src/vault/conflict.rs',
    'crates/ralphy-daemon/src/vault/locate.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/for_main.rs',
    'crates/ralphy-daemon/src/vault/cloud/install.rs',
    'crates/ralphy-daemon/src/wording.rs',
    'assets/wording/daemon.json',
    'crates/ralphy-daemon/src/vault/tests.rs',
    'crates/ralphy-daemon/src/vault/tests/changed.rs',
    'crates/ralphy-daemon/src/vault/tests/out_of_git.rs',
    'crates/ralphy-daemon/src/vault/tests/locate.rs',
    'crates/ralphy-daemon/src/vault/tests/conflict.rs',
    'crates/ralphy-daemon/src/vault/tests/keystore.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.sides--changed.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state--changed.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state--gone.json',
    'crates/xtask/tests/ratchets/peer_reply_pin.rs',
    'docs/vault.md',
    'docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md',
    'changelog.d/1406.md',
    'changelog.d/1407.md',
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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_gate('cargo nextest run -p xtask --locked --retries 2', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'creating_a_vault_adds_the_exclude_line_once', 'C2.2': 'a_vault_verb_from_an_agent_worktree_uses_the_vault_of_its_registered_checkout', 'C2.3': 'a_folder_inside_an_agent_worktree_belongs_to_its_registered_checkout', 'C2.4': 'each_write_keeps_a_copy_of_the_vault_in_the_store', 'C2.5': 'a_vault_replaced_from_outside_is_not_written_until_the_operator_picks', 'C2.6': 'picking_the_file_on_disk_keeps_it_and_refreshes_the_kept_copy', 'C2.7': 'picking_the_saved_copy_puts_it_back_at_the_root', 'C2.8': 'a_deleted_vault_is_restored_from_the_kept_copy', 'C2.9': 'a_capture_after_an_outside_change_does_not_overwrite_the_file', 'C2.10': 'the_sides_of_a_changed_vault_show_counts_only_when_the_file_opens', 'C2.11': 'a_vault_from_before_the_kept_copy_is_adopted_without_a_question', 'C2.12': 'the_state_of_a_vault_says_whether_git_tracks_it', 'C2.13': 'picking_a_side_writes_it_and_recaptures_changed_files'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
