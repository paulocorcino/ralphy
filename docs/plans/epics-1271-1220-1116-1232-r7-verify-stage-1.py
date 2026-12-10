#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r7: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ poll\\ a\\ repo\\ on\\ a\\ disk\\ that\\ sends\\ no\\ change\\ events'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r7-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/watch.rs',
    'crates/ralphy-daemon/src/watch/repo_watcher.rs',
    'crates/ralphy-daemon/src/watch/fs_class.rs',
    'crates/ralphy-daemon/src/watch/tests.rs',
    'crates/ralphy-daemon/src/watch/wsl_tests.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_mount_of_9p_cifs_nfs_or_fuse_sends_no_events', 'C1.2': 'the_longest_mount_point_holding_the_path_decides', 'C1.3': 'a_repo_on_a_disk_with_no_events_is_watched_by_polling'}, timeout=5400)
V.run_gate('python docs/plans/epics-1271-1220-1116-1232-r7-wsl-check.py', timeout=5400, gate='C1.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
