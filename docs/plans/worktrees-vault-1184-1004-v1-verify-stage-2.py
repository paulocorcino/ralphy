#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-v1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ key\\ store\\ and\\ the\\ create\\ and\\ open\\ verbs'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v1-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/wording.rs',
    'assets/wording/daemon.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.create.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.open.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.attributes.json',
    'crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'crates/ralphy-daemon/src/routes/audit_layer.rs',
    'crates/ralphy-daemon/src/vault/keystore.rs',
    'crates/ralphy-daemon/src/vault/access.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/verbs/open.rs',
    'crates/ralphy-daemon/src/vault/locate.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/routes/ws_command.rs',
    'crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs',
    'crates/ralphy-daemon/src/vault/tests/keystore.rs',
    'crates/ralphy-daemon/src/tests/vault_access.rs',
    'crates/ralphy-daemon/src/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'create_writes_a_binary_vault_at_the_checkout_root', 'C2.2': 'a_password_under_15_characters_is_refused_by_the_verb', 'C2.3': 'open_stores_the_identity_owner_only', 'C2.4': 'the_password_is_never_stored', 'C2.5': 'an_open_vault_stays_open_after_a_daemon_restart', 'C2.6': 'a_wrong_password_fails_with_a_clear_message', 'C2.7': 'a_bearer_caller_is_refused_every_vault_verb_of_this_slice', 'C2.8': 'a_password_verb_is_refused_on_a_forwarded_request', 'C2.9': 'a_vault_verb_for_a_repo_on_a_peer_is_answered_here', 'C2.10': 'attributes_appends_the_binary_line_once', 'C2.11': 'the_audit_record_of_a_vault_verb_has_no_password'}, timeout=5400)
grep('C2.12', 'Command::new\\("git"\\)', ['crates/ralphy-daemon/src/vault/'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
