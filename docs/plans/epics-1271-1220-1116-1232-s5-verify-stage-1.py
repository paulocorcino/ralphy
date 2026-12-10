#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-s5: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ an\\ owner\\-only\\ page\\ carries\\ the\\ setup\\ link\\ to\\ the\\ browser'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s5-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/setup.rs',
    'crates/ralphy-daemon/src/setup/link_page.rs',
    'crates/ralphy-daemon/src/setup/tests.rs',
]
GLOBS = [
]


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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_setup_link_page_is_owner_only', 'C1.2': 'finishing_the_setup_deletes_the_link_page', 'C1.3': 'the_link_page_moves_the_browser_to_the_link'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
