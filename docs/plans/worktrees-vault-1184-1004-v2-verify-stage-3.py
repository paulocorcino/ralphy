#!/usr/bin/env python3
"""Stage 3 of worktrees-vault-1184-1004-v2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ add\\ to\\ vault\\ from\\ the\\ tree,\\ the\\ vault\\ mark\\ and\\ the\\ entry\\ list'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v2-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-files-menu.ts',
    'crates/ralphy-daemon/assets/ui/wb-files-levels.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-entries.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/wb-vault-store.ts',
    'crates/ralphy-daemon/ui-tests/wb-vault-entries.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/DESIGN-SYSTEM.md',
    'tests/browser/files/wb_vault_entries_999.py',
    'changelog.d/999.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'add to vault is in the menu of a file and not of a folder', 'C3.2': 'a file in the vault has the tree mark', 'C3.3': 'the entry list shows path state and the time of the last version', 'C3.4': 'each state shows in the list', 'C3.5': 'a tracked file shows the warning with add to gitignore', 'C3.6': 'the modal says how many earlier versions were dropped', 'C3.7': 'remove takes an entry out and says the file stays on disk'}, timeout=5400)
V.run_gate('python tests/browser/files/wb_vault_entries_999.py', timeout=5400, gate='C3.8', _proof=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.9', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
