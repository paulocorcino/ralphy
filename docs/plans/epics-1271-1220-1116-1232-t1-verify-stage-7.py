#!/usr/bin/env python3
"""Stage 7 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
WSL_TREE = '/mnt/' + str(TREE)[0].lower() + str(TREE)[2:].replace('\\', '/')
WSL_TARGET = '$HOME/ralphy-target-wsl-t1'
SUBJECT = '^docs\\(tray\\):\\ the\\ ade\\ page\\ refuses\\ translation;\\ map,\\ docs\\ and\\ changelog'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-7-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/index.html',
    'docs/ARCHITECTURE.md',
    'docs/daemon.md',
    'changelog.d/1234.md',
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


def wsl(inner: str) -> str:
    return f'wsl -d Ubuntu-22.04 -- bash -lc "cd {WSL_TREE} && CARGO_TARGET_DIR={WSL_TARGET} {inner}"'


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
grep('C7.1', '<html lang="en" translate="no">', ['crates/ralphy-daemon/assets/ui/index.html'], want=True)
grep('C7.2', '<meta name="google" content="notranslate"', ['crates/ralphy-daemon/assets/ui/index.html'], want=True)
grep('C7.3', 'app window \\(planned', ['docs/ARCHITECTURE.md'], want=False)
grep('C7.4', 'daemon of this account runs', ['docs/ARCHITECTURE.md'], want=True)
V.run_proof('cargo run -q -p xtask -- changelog --check', expect=[], check='C7.5', timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
