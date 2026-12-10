#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^perf\\(daemon\\):\\ drain\\ the\\ output\\ ring\\ at\\ once\\ and\\ share\\ one\\ buffer\\ per\\ chunk'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r6-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/session/manager/kept.rs',
    'crates/ralphy-daemon/src/session/manager.rs',
    'crates/ralphy-daemon/src/session/manager/attachment.rs',
    'crates/ralphy-daemon/src/session/manager/pump.rs',
    'crates/ralphy-daemon/src/routes/ws_session/bridge/channel.rs',
    'crates/ralphy-daemon/src/session/manager/tests/replay.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'the_ring_keeps_the_last_cap_bytes_after_overflow', 'C2.2': 'every_watcher_of_a_chunk_gets_the_same_buffer'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
