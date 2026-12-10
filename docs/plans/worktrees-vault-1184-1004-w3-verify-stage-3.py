#!/usr/bin/env python3
"""Stage 3 of worktrees-vault-1184-1004-w3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ project\\ menu\\ opens\\ the\\ Worktrees\\ modal'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w3-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/ui-tests/harness.mjs',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'crates/ralphy-daemon/assets/ui/globals.d.ts',
    'crates/ralphy-daemon/assets/ui/styles/04-canvas.css',
    'crates/ralphy-daemon/assets/ui/styles/08-modals.css',
    'crates/ralphy-daemon/assets/ui/wb-project-row.part.html',
    'crates/ralphy-daemon/assets/ui/wb-project.ts',
    'crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.ts',
    'crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/wb-settings.ts',
    'crates/ralphy-daemon/assets/ui/wb-settings-worktree.ts',
    'crates/ralphy-daemon/ui-tests/wb-worktrees-dialog.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/design-system/dropdown.md',
    'docs/ARCHITECTURE.md',
    'tests/browser/worktree/wb_worktrees_modal_1187.py',
    'changelog.d/1187.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'the project menu shows Worktrees with the finished count', 'C3.2': 'the worktrees list shows path kind origin and state for each tree', 'C3.3': 'remove on a finished tree runs at once', 'C3.4': 'remove on a tree with changes asks first and names what would be lost', 'C3.5': 'a tree of the operator has no remove', 'C3.6': 'remove is off for a tree whose origin is live, with the reason', 'C3.7': 'clean finished removes every finished tree', 'C3.8': 'the setting allow agent worktrees outside the project is in the repo settings'}, timeout=5400)
V.run_gate('python tests/browser/worktree/wb_worktrees_modal_1187.py', timeout=5400, gate='C3.9', _proof=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.10', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
