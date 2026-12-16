#!/usr/bin/env python3
"""Stage 5 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ pick\\ a\\ vault\\ side\\ in\\ two\\ boxes,\\ restore\\ it,\\ and\\ remove\\ it\\ from\\ git'
REPORT = 'docs/plans/vault-1405-stage-5-report.md'
FILES = [
    'docs/DESIGN-SYSTEM.md',
    'crates/ralphy-daemon/assets/ui/styles/08-modals.css',
    'crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-store.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/ui-tests/wb-vault-conflict.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-vault-dialog.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs',
    'crates/ralphy-daemon/ui-tests/vault-page.mjs',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.attributes.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state.json',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json',
    'crates/ralphy-daemon/src/vault/verbs/open.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/access.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/verb/all.rs',
    'crates/ralphy-daemon/src/dispatch/verb/class.rs',
    'crates/ralphy-daemon/src/dispatch/argv.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/tests/vault_access.rs',
    'crates/ralphy-daemon/src/vault/tests/keystore.rs',
    'crates/xtask/tests/ui_contract/reply_fields.rs',
    'crates/xtask/tests/ratchets/peer_reply_pin.rs',
    'changelog.d/1408.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C5.1': 'a changed vault shows two boxes, and Keep this sends the side', 'C5.2': 'a deleted vault shows Restore, which sends the saved side', 'C5.3': 'a merge conflict shows the same two boxes', 'C5.4': 'a vault git tracks shows Remove from git, and after it Commit to finish', 'C5.5': 'a vault git does not track shows no git line'}, timeout=1800)
grep('C5.6', 'VaultAttributes|vault\\.attributes|attributesMissing', ['crates/ralphy-daemon', 'crates/xtask/tests'], want=False)
grep('C5.7', 'vault-choice', ['docs/DESIGN-SYSTEM.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
