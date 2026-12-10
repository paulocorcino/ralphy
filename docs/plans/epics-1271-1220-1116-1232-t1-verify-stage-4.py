#!/usr/bin/env python3
"""Stage 4 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(tray\\):\\ the\\ ade\\ window\\ with\\ its\\ own\\ browser\\ profile'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-4-report.md'
FILES = [
    'crates/ralphy-tray/src/browser.rs',
    'crates/ralphy-tray/src/browser/tests.rs',
    'crates/ralphy-tray/src/browser/focus_windows.rs',
    'crates/ralphy-tray/Cargo.toml',
    'crates/ralphy-tray/src/lib.rs',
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
V.run_gate('cargo clippy -p ralphy-tray --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings', timeout=3600)
V.run_gate('cargo clippy -p ralphy-tray --locked --target aarch64-apple-darwin --all-targets -- -D warnings', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C4.1': 'the_app_window_gets_its_own_profile_and_no_sync_or_extensions', 'C4.2': 'windows_looks_for_edge_then_chrome_then_chromium', 'C4.3': 'linux_and_macos_look_for_the_same_browsers_in_order', 'C4.4': 'with_no_browser_the_default_browser_opens', 'C4.5': 'the_ade_window_is_found_by_its_title'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
