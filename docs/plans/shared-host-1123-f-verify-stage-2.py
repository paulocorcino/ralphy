#!/usr/bin/env python3
"""Stage 2 of shared-host-1123-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ a\\ bar\\ says\\ when\\ another\\ account\\ uses\\ Ralphy\\ and\\ the\\ login\\ is\\ off'
REPORT = 'docs/plans/shared-host-1123-f-stage-2-report.md'
FILES = [
    'docs/DESIGN-SYSTEM.md',
    'crates/ralphy-daemon/assets/ui/wb-neighbor-bar.ts',
    'crates/ralphy-daemon/assets/ui/wb-neighbor-bar.part.html',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/ui-tests/wb-neighbor-bar.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'changelog.d/1130.md',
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
V.assert_commit_present('^docs\\(design-system\\): add the notice bar')
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.2': 'the neighbor bar shows for an open daemon with a neighbor', 'C2.3': 'the neighbor bar hides once the login is on', 'C2.4': 'the neighbor bar button opens the login setup'}, timeout=5400)
grep("C2.1", 'Notice bar', 'docs/DESIGN-SYSTEM.md', want=True)
grep("C2.5", r'^kind: ', 'changelog.d/1130.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C2.5', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
