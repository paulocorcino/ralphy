#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-v4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ secrets\\ list\\ of\\ the\\ vault,\\ with\\ Show\\ and\\ Copy'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v4-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/files/wb_vault_secrets_1001.py',
    'changelog.d/1001.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'a hidden field is masked until show', 'C2.2': 'a text field shows its value', 'C2.3': 'copy puts the field value on the clipboard', 'C2.4': 'a new secret starts with one hidden field named value', 'C2.5': 'a variable name used twice in one secret is refused in the form'}, timeout=5400)
V.run_gate('python tests/browser/files/wb_vault_secrets_1001.py', timeout=5400, gate='C2.6', _proof=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.7', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
