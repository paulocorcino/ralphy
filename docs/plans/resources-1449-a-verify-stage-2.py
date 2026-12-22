#!/usr/bin/env python3
"""Stage 2 of resources-1449-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^build:\\ windows\\-sys\\ is\\ declared\\ once\\ in\\ the\\ workspace'
REPORT = 'docs/plans/resources-1449-a-stage-2-report.md'
FILES = ['Cargo.toml', 'crates/ralphy-cli/Cargo.toml', 'crates/ralphy-core/Cargo.toml', 'crates/ralphy-daemon/Cargo.toml', 'crates/ralphy-proc-util/Cargo.toml', 'crates/ralphy-tray/Cargo.toml', 'crates/xtask/tests/crate_dependencies.rs']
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
V.run_gate('cargo metadata --locked --format-version 1 --no-deps', timeout=3600)
V.run_proofs('cargo nextest run -p xtask --locked --retries 2', expect={'C2.1': 'windows_sys_comes_from_the_workspace'}, timeout=5400)
V.run_proofs('git diff --exit-code 0088e1609 HEAD -- Cargo.lock && echo PASS lock_unchanged', expect={'C2.3': 'lock_unchanged'}, timeout=5400)
grep('C2.2', '^windows-sys = "0\\.101"', ['Cargo.toml'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
