#!/usr/bin/env python3
"""Stage 4 of resources-1449-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ Performance\\ sub\\-tab\\ with\\ disks,\\ network\\ and\\ the\\ large\\ chart\\ \\(\\#1455\\)'
REPORT = 'docs/plans/resources-1449-f-stage-4-report.md'
FILES = ['crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html', 'crates/ralphy-daemon/assets/ui/wb-resources.ts', 'crates/ralphy-daemon/assets/ui/wb-resources-performance.ts', 'crates/ralphy-daemon/assets/ui/wb-resources.part.html', 'crates/ralphy-daemon/assets/ui/styles/14-resources.css', 'crates/ralphy-daemon/assets/ui/wb-machine-store.ts', 'docs/DESIGN-SYSTEM.md', 'crates/ralphy-daemon/ui-tests/wb-resources-performance.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs']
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C4.1': 'selecting an item shows its large chart and numbers', 'C4.2': 'the range buttons offer 1 h and 24 h only for CPU and memory', 'C4.3': 'the 24 h chart draws the mean and the peak of each minute', 'C4.4': 'an unknown value shows a dash with its reason as tooltip', 'C4.5': 'the summary shows the fullest disk and the network', 'C4.6': 'each view says how often it updates', 'C4.7': 'the detail subscription follows the sub-tab', 'C4.8': 'a machine attention request opens the Resources tab'}, timeout=5400)
grep('C4.9', '^#+ Stat row', ['docs/DESIGN-SYSTEM.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
