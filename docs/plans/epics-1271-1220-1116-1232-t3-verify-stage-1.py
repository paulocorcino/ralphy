#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-t3: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(cli\\):\\ the\\ tray\\ starts\\ the\\ daemon\\ through\\ its\\ service\\ manager'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t3-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/start.rs',
    'crates/ralphy-cli/src/daemon/start/tests.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/restart/service.rs',
    'crates/ralphy-cli/src/tray.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C1.1': 'a_daemon_with_a_systemd_unit_starts_through_systemctl', 'C1.2': 'a_daemon_with_a_launchd_agent_starts_through_launchctl', 'C1.3': 'a_daemon_with_no_manager_starts_detached', 'C1.4': 'a_managed_start_never_spawns_a_second_daemon'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
