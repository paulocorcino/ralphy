#!/usr/bin/env python3
"""Stage 2 of resources-1449-g: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ top\\ consumers\\ of\\ a\\ machine\\ on\\ the\\ machine\\ channel\\ \\(\\#1456\\)'
REPORT = 'docs/plans/resources-1449-g-stage-2-report.md'
FILES = ['crates/ralphy-machine/src/top.rs', 'crates/ralphy-machine/src/top_tests.rs', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-daemon/src/machine/top.rs', 'crates/ralphy-daemon/src/machine.rs', 'crates/ralphy-daemon/src/mux/kinds/machine.rs', 'crates/ralphy-daemon/tests/mux/machine_top.rs', 'crates/ralphy-daemon/tests/mux/main.rs', 'crates/ralphy-daemon/ui-tests/fixtures/machine-top.json']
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
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target' / 'mac-clippy')
V.run_gate('cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings', timeout=3600)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C2.1': 'two_tables_give_the_cpu_share_of_the_whole_machine', 'C2.5': 'a_new_process_has_unknown_rates'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.2': 'the_top_view_reads_the_table_only_while_held', 'C2.3': 'a_top_row_names_its_process', 'C2.4': 'a_sort_frame_changes_the_order'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
