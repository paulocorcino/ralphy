#!/usr/bin/env python3
"""Stage 2 of shared-host-1123-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ the\\ login\\ page\\ offers\\ a\\ jump\\ to\\ a\\ neighbor'
REPORT = 'docs/plans/shared-host-1123-e-stage-2-report.md'
FILES = [
    'docs/DESIGN-SYSTEM.md',
    'crates/ralphy-daemon/assets/ui/wb-login-neighbors.ts',
    'crates/ralphy-daemon/assets/ui/wb-login.part.html',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/ui-tests/wb-login-neighbors.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/security/wb_login_neighbors.py',
    'changelog.d/1128.md',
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
V.assert_commit_present('^docs\\(design-system\\): add the neighbor list')
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.2': 'a neighbor link keeps the host and changes only the port', 'C2.3': 'a neighbor link through localhost keeps localhost', 'C2.4': 'no neighbor shows no list', 'C2.5': 'the list is not read after login'}, timeout=5400)
grep("C2.1", 'Neighbor list', 'docs/DESIGN-SYSTEM.md', want=True)
V.run_proofs('python tests/browser/security/wb_login_neighbors.py', expect={'C2.6': 'neighbor listed and the jump opens its login'}, timeout=3600)
grep("C2.7", r'^kind: ', 'changelog.d/1128.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C2.7', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
