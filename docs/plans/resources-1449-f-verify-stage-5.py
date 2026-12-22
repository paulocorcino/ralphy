#!/usr/bin/env python3
"""Stage 5 of resources-1449-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ Resources\\ tab\\ detaches\\ into\\ a\\ popup\\ window\\ \\(\\#1455\\)'
REPORT = 'docs/plans/resources-1449-f-stage-5-report.md'
FILES = ['crates/ralphy-daemon/src/assets.rs', 'crates/ralphy-daemon/src/assets/shell.rs', 'crates/ralphy-daemon/assets/ui/detached-resources.html', 'crates/ralphy-daemon/assets/ui/detached-resources-main.ts', 'crates/ralphy-daemon/assets/ui/wb-resources.ts', 'crates/ralphy-daemon/src/tests/asset_graph.rs', 'crates/ralphy-daemon/src/tests/module_graph.rs', 'crates/ralphy-daemon/src/tests.rs', 'crates/ralphy-daemon/src/tests/pages.rs', 'crates/xtask/src/asset_pins/collect.rs', 'crates/xtask/src/asset_pins/collect/tests.rs', 'crates/ralphy-daemon/src/tests/resources_popup.rs', 'crates/ralphy-daemon/ui-tests/wb-resources-popup.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'docs/research/host-resources-0107/windows.md']
GLOBS = ['tests/browser/resources/**']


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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C5.1': 'the_resources_popup_route_serves_its_page', 'C5.2': 'each_popup_loads_its_floor', 'C5.5': 'each_entry_module_creates_the_instances_before_it_wires_the_page'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C5.3': 'Detach opens the popup of the same machine', 'C5.4': 'the popup subscribes on its own socket'}, timeout=5400)
grep('C5.6', 'Performance open', ['docs/research/host-resources-0107/windows.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
