#!/usr/bin/env python3
"""Stage 4 of shared-host-1123-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(scripts\\):\\ the\\ update\\ script\\ finds\\ the\\ daemon\\ on\\ its\\ stored\\ port'
REPORT = 'docs/plans/shared-host-1123-a-stage-4-report.md'
FILES = [
    'scripts/update-ralphy.ps1',
]
GLOBS = []


def grep(cid: str, pattern: str, rel, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    rels = [rel] if isinstance(rel, str) else rel
    paths = [p for r in rels for p in (sorted(TREE.glob(r)) if any(c in r for c in '*?[') else [TREE / r])]
    for p in paths:
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rel}: {hits[:5] or "no match"}')


def touched_by_globs() -> list[str]:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('python docs/plans/shared-host-1123-a-ps-port.py recorded', expect={'C4.1': 'ps-port recorded ok'}, timeout=3600)
V.run_proofs('python docs/plans/shared-host-1123-a-ps-port.py stored', expect={'C4.2': 'ps-port stored ok'}, timeout=3600)
V.run_proofs('python docs/plans/shared-host-1123-a-ps-port.py default', expect={'C4.3': 'ps-port default ok'}, timeout=3600)
grep("C4.4", 'Get-PortFromArgv', 'scripts/update-ralphy.ps1', want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
