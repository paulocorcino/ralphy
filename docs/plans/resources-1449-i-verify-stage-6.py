#!/usr/bin/env python3
"""Stage 6 of resources-1449-i: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ Resources\\ view\\ shows\\ each\\ GPU\\ \\(\\#1458\\)'
REPORT = 'docs/plans/resources-1449-i-stage-6-report.md'
FILES = ['crates/ralphy-daemon/assets/ui/wb-resources-gpu.ts', 'crates/ralphy-daemon/assets/ui/wb-resources.part.html', 'crates/ralphy-daemon/assets/ui/main.ts', 'crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'crates/ralphy-daemon/ui-tests/harness-components.mjs', 'changelog.d/1458.md']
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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C6.1': 'each gpu is a performance item', 'C6.2': 'a gpu chart has the short ranges only', 'C6.3': 'no gpu shows a dash with its reason', 'C6.4': 'the gpu column follows the rows'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
