#!/usr/bin/env python3
"""Stage 5 of resources-1449-i: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ machine\\ channel\\ carries\\ the\\ GPU\\ \\(\\#1458\\)'
REPORT = 'docs/plans/resources-1449-i-stage-5-report.md'
FILES = ['crates/ralphy-daemon/src/machine/gpu.rs', 'crates/ralphy-daemon/src/machine/gpu_tests.rs', 'crates/ralphy-daemon/src/machine.rs', 'crates/ralphy-daemon/src/machine/detail.rs', 'crates/ralphy-machine/Cargo.toml', 'Cargo.lock']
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C5.1': 'the_gpu_is_not_read_without_a_viewer', 'C5.2': 'a_blocked_gpu_read_gives_unknown_for_that_read', 'C5.3': 'no_gpu_sends_an_empty_list_and_a_reason', 'C5.4': 'only_windows_rows_carry_a_process_gpu'}, timeout=5400)
grep('C5.5', 'cargo-machete', ['crates/ralphy-machine/Cargo.toml'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
