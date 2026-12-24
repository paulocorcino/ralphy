#!/usr/bin/env python3
"""Stage 1 of resources-1449-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ uPlot,\\ the\\ chart\\ module\\ and\\ the\\ Resources\\ tab\\ \\(\\#1455\\)'
REPORT = 'docs/plans/resources-1449-f-stage-1-report.md'
FILES = ['crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html', 'crates/ralphy-daemon/assets/ui/wb-tabs-store.ts', 'crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts', 'crates/ralphy-daemon/assets/ui/vendor/manifest.json', 'docs/WORKBENCH-BUILD-GUIDE.md', 'docs/DESIGN-SYSTEM.md', 'crates/ralphy-daemon/assets/ui/wb-chart.ts', 'crates/ralphy-daemon/assets/ui/wb-resources.ts', 'crates/ralphy-daemon/assets/ui/wb-resources.part.html', 'crates/ralphy-daemon/assets/ui/styles/14-resources.css', 'crates/ralphy-daemon/assets/ui/wb-machine-store.ts', 'crates/ralphy-daemon/assets/ui/index.html', 'crates/ralphy-daemon/assets/ui/main.ts', 'crates/ralphy-daemon/assets/ui/globals.d.ts', 'crates/ralphy-daemon/ui-tests/harness-components.mjs', 'crates/ralphy-daemon/ui-tests/wb-chart.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-resources.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'crates/ralphy-daemon/src/tests/shell_modules.rs', 'changelog.d/1455.md']
GLOBS = ['crates/ralphy-daemon/assets/ui/vendor/uplot/**']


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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.2': 'vendored_files_match_the_manifest'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.4': 'a sparkline takes its colors from the design tokens', 'C1.5': 'a chart update replaces its data and makes no new chart', 'C1.6': 'a hidden chart draws nothing until it shows', 'C1.7': 'a chart whose library fails to load shows the failure text', 'C1.8': 'Expand opens one Resources tab per machine', 'C1.9': 'the Performance list shows CPU and memory with a sparkline each', 'C1.10': 'a Resources tab takes the whole canvas'}, timeout=5400)
grep('C1.1', '"npm": "uplot",\\s*"version": "1\\.6\\.32"', ['crates/ralphy-daemon/assets/ui/vendor/manifest.json'], want=True)
grep('C1.3', 'vendor/uplot', ['crates/ralphy-daemon/assets/ui/wb-resources.ts', 'crates/ralphy-daemon/assets/ui/wb-machine-store.ts'], want=False)
grep('C1.11', '^#+ Sparkline', ['docs/DESIGN-SYSTEM.md'], want=True)
grep('C1.12', '^#+ Time chart', ['docs/DESIGN-SYSTEM.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
