#!/usr/bin/env python3
"""Stage 4 of epics-1271-1220-1116-1232-t4: scope, stage gates and proofs. Run it from the phase tree's root."""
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
WSL_TARGET = '$HOME/ralphy-target-wsl-t4'
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ tray\\ install\\ and\\ daemon\\ install\\ put\\ the\\ tray\\ at\\ login'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t4-stage-4-report.md'
FILES = [
    'crates/ralphy-cli/src/tray.rs',
    'crates/ralphy-cli/src/tray/tests.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/first_start.rs',
    'crates/ralphy-cli/src/uninstall.rs',
    'crates/ralphy-daemon/src/autostart/executor.rs',
    'crates/ralphy-cli/tests/verbs/tray.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C4.1': 'tray_install_and_no_tray_show_in_help', 'C4.2': 'daemon_install_puts_the_tray_at_login_in_a_desktop_session', 'C4.3': 'daemon_install_with_no_desktop_session_is_unchanged', 'C4.4': 'uninstall_removes_the_tray_entries_too', 'C4.5': 'tray_install_with_no_desktop_session_exits_2'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
