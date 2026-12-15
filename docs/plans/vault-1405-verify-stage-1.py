#!/usr/bin/env python3
"""Stage 1 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^fix\\(ade\\):\\ a\\ hidden\\ vault\\ field\\ shows\\ dots\\ when\\ edited,\\ and\\ the\\ eye\\ loads\\ its\\ value'
REPORT = 'docs/plans/vault-1405-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs',
    'changelog.d/1404.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'a kept hidden field shows the dots and the eye, and a new hidden row shows Value and no eye', 'C1.2': 'saving a kept hidden field left empty sends no value', 'C1.3': 'the eye fills the field with its value, and a save sends the edited value', 'C1.4': 'cancel and close leave no revealed value in the form'}, timeout=1800)
grep('C1.5', '^kind: internal$', ['changelog.d/1404.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
