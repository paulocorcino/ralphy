#!/usr/bin/env python3
"""Stage 5 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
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
WSL_TARGET = '$HOME/ralphy-target-wsl-t1'
SUBJECT = '^feat\\(tray\\):\\ the\\ windows\\ tray\\ shell\\ with\\ one\\ tray\\ per\\ account'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-5-report.md'
FILES = [
    'crates/ralphy-tray/Cargo.toml',
    'crates/ralphy-tray/src/lib.rs',
    'crates/ralphy-tray/src/shell.rs',
    'crates/ralphy-tray/src/shell/pump.rs',
    'crates/ralphy-tray/src/shell/tests.rs',
    'crates/ralphy-tray/src/single.rs',
    'crates/ralphy-tray/src/single/tests.rs',
    'crates/ralphy-tray/src/session.rs',
    'crates/ralphy-tray/src/session/tests.rs',
    'deny.toml',
    'Cargo.lock',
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
    return f'wsl -d Ubuntu-22.04 -- bash -lc "cd {WSL_TREE} && CARGO_TARGET_DIR={WSL_TARGET} {inner}"'


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_gate('cargo deny --locked check -D unmatched-skip -D unmatched-skip-root -D unnecessary-skip', timeout=3600)
V.run_gate('cargo clippy -p ralphy-tray --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings', timeout=3600)
V.run_gate('cargo clippy -p ralphy-tray --locked --target aarch64-apple-darwin --all-targets -- -D warnings', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C5.1': 'a_second_tray_asks_the_first_to_open_the_window', 'C5.2': 'the_lock_goes_with_the_tray', 'C5.3': 'a_desktop_session_is_refused_over_ssh_in_wsl_and_without_a_display', 'C5.4': 'the_refusal_names_ralphy_daemon', 'C5.5': 'each_action_reaches_its_hook'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
