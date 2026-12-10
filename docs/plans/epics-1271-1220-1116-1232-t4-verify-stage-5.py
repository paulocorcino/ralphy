#!/usr/bin/env python3
"""Stage 5 of epics-1271-1220-1116-1232-t4: scope, stage gates and proofs. Run it from the phase tree's root."""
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
WSL_TARGET = '$HOME/ralphy-target-wsl-t4'
SUBJECT = '^feat\\(install\\):\\ the\\ installers\\ create\\ the\\ menu\\ entry\\ and\\ start\\ the\\ tray'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t4-stage-5-report.md'
FILES = [
    'assets/install/install.ps1',
    'assets/install/install.sh',
    '.github/workflows/release.yml',
    '.github/scripts/check-install-sh.sh',
    'docs/install.md',
    'docs/daemon.md',
    'changelog.d/1239.md',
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
    return f'wsl -d Ubuntu-22.04 -- bash -lc "cd {WSL_TREE} && export CARGO_TARGET_DIR={WSL_TARGET} && {inner}"'


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proof('pwsh -NoProfile -Command "Invoke-ScriptAnalyzer -Path assets/install/install.ps1 -Severity Warning,Error -EnableExit"', expect=[], check='C5.1', timeout=3600)
V.run_proof('shellcheck assets/install/install.sh .github/scripts/check-install-sh.sh', expect=[], check='C5.2', timeout=3600)
grep('C5.3', 'tray install', ['assets/install/install.ps1'], want=True)
grep('C5.4', 'tray install', ['assets/install/install.sh'], want=True)
grep('C5.5', 'RALPHY_TRAY_START', ['assets/install/install.ps1'], want=True)
grep('C5.6', 'RALPHY_TRAY_START', ['assets/install/install.sh'], want=True)
V.run_proof('actionlint .github/workflows/release.yml', expect=[], check='C5.7', timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
