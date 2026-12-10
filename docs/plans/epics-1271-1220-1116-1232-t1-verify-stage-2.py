#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(tray\\):\\ the\\ tray\\ crate\\ and\\ its\\ controller'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-2-report.md'
FILES = [
    'Cargo.toml',
    'crates/ralphy-tray/Cargo.toml',
    'crates/ralphy-tray/src/lib.rs',
    'crates/ralphy-tray/src/controller.rs',
    'crates/ralphy-tray/src/controller/tests.rs',
    'Cargo.lock',
    'crates/xtask/tests/crate_dependencies.rs',
    'docs/ARCHITECTURE.md',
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
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C2.1': 'on_shows_open_and_quit', 'C2.2': 'starting_lasts_at_most_20_seconds', 'C2.3': 'off_shows_start_and_quit', 'C2.4': 'polls_every_500_ms_while_starting_and_5_s_otherwise', 'C2.5': 'a_daemon_that_stopped_is_never_restarted', 'C2.6': 'the_first_on_opens_the_window_once', 'C2.7': 'a_click_focuses_an_open_window_or_opens_one', 'C2.8': 'quit_stops_closes_the_window_and_exits', 'C2.9': 'a_refused_stop_keeps_the_tray_and_the_daemon'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked --no-fail-fast', expect={'C2.10': 'each_forbidden_edge_is_reported'}, timeout=5400)
grep('C2.11', 'ralphy-daemon.{0,80}ralphy-tray|ralphy-tray.{0,80}leaf', ['docs/ARCHITECTURE.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
