#!/usr/bin/env python3
"""Stage 3 of resources-1449-g: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ Top\\ consumers\\ sub\\-tab\\ of\\ the\\ Resources\\ tab\\ \\(\\#1456\\)'
REPORT = 'docs/plans/resources-1449-g-stage-3-report.md'
FILES = ['tests/browser/resources/measure_daemon_cpu_1455.py', 'docs/DESIGN-SYSTEM.md', 'crates/ralphy-daemon/assets/ui/wb-resources-top.ts', 'crates/ralphy-daemon/assets/ui/wb-resources-top.part.html', 'crates/ralphy-daemon/assets/ui/wb-resources.part.html', 'crates/ralphy-daemon/assets/ui/styles/14-resources.css', 'crates/ralphy-daemon/ui-tests/wb-resources-top.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'crates/ralphy-daemon/ui-tests/harness-components.mjs', 'docs/research/host-resources-0107/windows.md', 'changelog.d/1456.md']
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'a header click sorts the top consumers', 'C3.2': 'a process name is shown as text', 'C3.3': 'an unknown value shows a dash with its reason', 'C3.4': 'a console in belongs to opens the console'}, timeout=5400)
grep('C3.5', 'MEASURED.*Top consumers', ['docs/research/host-resources-0107/windows.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
