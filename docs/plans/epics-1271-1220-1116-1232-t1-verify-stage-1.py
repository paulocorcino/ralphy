#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ daemon\\ stop\\ stops\\ the\\ daemon\\ through\\ its\\ owner'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/stop.rs',
    'crates/ralphy-cli/src/daemon/stop/tests.rs',
    'crates/ralphy-cli/src/daemon/restart.rs',
    'crates/ralphy-cli/src/daemon/restart/service.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/confirm.rs',
    'crates/ralphy-cli/tests/verbs/daemon_stop.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'docs/daemon.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C1.1': 'a_daemon_under_the_systemd_unit_is_stopped_through_systemctl', 'C1.2': 'a_daemon_under_the_launchd_agent_is_stopped_through_bootout', 'C1.3': 'the_managed_routes_never_kill_the_pid', 'C1.4': 'the_manager_commands_name_the_unit_and_the_agent', 'C1.5': 'daemon_stop_stops_a_daemon_of_a_scratch_store', 'C1.6': 'daemon_stop_with_no_daemon_says_so_and_exits_0', 'C1.7': 'both_commands_show_yes_in_their_help', 'C1.8': 'a_no_to_the_question_stops_nothing'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
