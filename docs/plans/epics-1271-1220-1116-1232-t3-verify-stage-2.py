#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-t3: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(tray\\):\\ the\\ tray\\ on\\ linux\\ with\\ one\\ notice\\ when\\ no\\ tray\\ host\\ runs'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t3-stage-2-report.md'
FILES = [
    'crates/ralphy-tray/src/notify.rs',
    'crates/ralphy-tray/src/notify/tests.rs',
    'crates/ralphy-tray/src/controller.rs',
    'crates/ralphy-tray/src/controller/tests.rs',
    'crates/ralphy-tray/src/shell.rs',
    'crates/ralphy-tray/src/lib.rs',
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
V.run_gate('cargo clippy -p ralphy-tray --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C2.1': 'with_no_watcher_the_notice_is_sent_once_and_the_daemon_starts', 'C2.2': 'the_notice_names_the_appindicator_extension'}, timeout=5400)
V.run_proof(wsl('cargo nextest run -p ralphy-tray --locked'), expect=[], check='C2.3', timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
