#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-t3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
WSL_TREE = '/mnt/' + str(TREE)[0].lower() + str(TREE)[2:].replace('\\', '/')
WSL_TARGET = '$HOME/ralphy-target-wsl-t3'
SUBJECT = '^feat\\(tray\\):\\ the\\ tray\\ on\\ macos\\ with\\ the\\ appkit\\ pump'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t3-stage-3-report.md'
FILES = [
    'crates/ralphy-tray/src/shell/pump.rs',
    'crates/ralphy-tray/src/shell.rs',
    'crates/ralphy-tray/src/shell/tests.rs',
    'crates/ralphy-tray/Cargo.toml',
    'Cargo.lock',
    'deny.toml',
]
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


def wsl(inner: str) -> str:
    return f'wsl -d Ubuntu-22.04 -- bash -lc "cd {WSL_TREE} && export CARGO_TARGET_DIR={WSL_TARGET} && {inner}"'


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_gate('cargo deny --locked check -D unmatched-skip -D unmatched-skip-root -D unnecessary-skip', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C3.1': 'a_click_shows_the_menu_on_macos_only'}, timeout=5400)
V.run_proof('cargo clippy -p ralphy-tray --locked --target aarch64-apple-darwin --all-targets -- -D warnings', expect=[], check='C3.2', timeout=3600)
grep('C3.3', 'does not run on this system yet', ['crates/ralphy-tray/src/'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
