#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r7: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ doctor\\ and\\ registration\\ name\\ a\\ slow\\ disk\\ and\\ a\\ project\\ registered\\ twice'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r7-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/doctor/projects.rs',
    'crates/ralphy-cli/src/doctor.rs',
    'crates/ralphy-cli/src/doctor/probe.rs',
    'crates/ralphy-cli/src/daemon/register.rs',
    'changelog.d/1265.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'doctor_names_a_project_on_a_disk_with_no_events', 'C2.2': 'doctor_names_a_project_registered_on_two_daemons_of_the_fleet', 'C2.3': 'a_wsl_path_and_a_windows_path_name_the_same_folder', 'C2.4': 'doctor_without_a_daemon_shows_no_fleet_line', 'C2.5': 'adding_a_project_on_a_slow_disk_says_so'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.6', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
