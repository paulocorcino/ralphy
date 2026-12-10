#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-t4: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(daemon\\):\\ the\\ login\\-entry\\ plan\\ of\\ daemon\\ install'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t4-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/autostart/login_plan.rs',
    'crates/ralphy-daemon/src/autostart/login_plan/tests.rs',
    'crates/ralphy-daemon/src/autostart.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --no-fail-fast', expect={'C1.1': 'windows_moves_the_daemon_entry_to_the_tray', 'C1.2': 'windows_without_the_tray_keeps_the_daemon_entry', 'C1.3': 'linux_adds_the_tray_next_to_the_unit', 'C1.4': 'macos_adds_the_tray_next_to_the_agent', 'C1.5': 'with_no_desktop_session_install_stays_as_it_is', 'C1.6': 'windows_never_starts_both_at_login'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
