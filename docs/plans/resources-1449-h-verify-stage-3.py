#!/usr/bin/env python3
"""Stage 3 of resources-1449-h: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ machine\\ channel\\ sends\\ the\\ listening\\ ports\\ \\(\\#1457\\)'
REPORT = 'docs/plans/resources-1449-h-stage-3-report.md'
FILES = ['crates/ralphy-daemon/src/machine/ports.rs', 'crates/ralphy-daemon/src/machine/ports_tests.rs', 'crates/ralphy-daemon/src/machine/detail.rs', 'crates/ralphy-daemon/src/machine.rs', 'crates/ralphy-daemon/tests/mux/machine_ports.rs', 'crates/ralphy-daemon/tests/mux/main.rs']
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C3.1': 'the_ports_view_sends_on_open', 'C3.2': 'ports_are_read_every_10_s_only_while_shown', 'C3.3': 'a_console_port_belongs_to_its_console', 'C3.4': 'a_port_with_an_owner_module_belongs_to_its_service', 'C3.5': 'machine_ports_reach_the_page'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
