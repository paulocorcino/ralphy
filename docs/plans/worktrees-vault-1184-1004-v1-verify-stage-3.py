#!/usr/bin/env python3
"""Stage 3 of worktrees-vault-1184-1004-v1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ vault\\ button\\ and\\ modal\\ create\\ and\\ open\\ a\\ vault'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v1-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-files.part.html',
    'crates/ralphy-daemon/assets/ui/wb-vault-store.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/app.ts',
    'crates/ralphy-daemon/ui-tests/wb-vault-dialog.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/vault.md',
    'docs/README.md',
    'tests/browser/files/wb_vault_create_998.py',
    'changelog.d/998.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'the vault button opens the vault modal', 'C3.2': 'with no vault the modal offers to create one', 'C3.3': 'create stays disabled until both passwords match and have 15 characters', 'C3.4': 'the create form shows the two warnings', 'C3.5': 'the modal warns when the gitattributes line is missing', 'C3.6': 'a closed vault asks for the password', 'C3.7': 'an open vault shows an empty list'}, timeout=5400)
grep('C3.8', '(?i)lost password', ['docs/vault.md'], want=True)
V.run_gate('python tests/browser/files/wb_vault_create_998.py', timeout=5400, gate='C3.9', _proof=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.10', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
