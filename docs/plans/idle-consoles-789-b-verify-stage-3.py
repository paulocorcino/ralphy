#!/usr/bin/env python3
"""Stage 3 of idle-consoles-789-b: one start queue in the daemon for every console start."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-3-report.md"
WS_DIR = 'crates/ralphy-daemon/src/routes/ws_session'

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(daemon\\): every console start waits in one start queue$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/session/manager.rs',
        'crates/ralphy-daemon/src/session/manager/start_queue.rs',
        'crates/ralphy-daemon/src/session/manager/pump.rs',
        'crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs',
        'crates/ralphy-daemon/src/routes/ws_session/console_launch.rs',
        'crates/ralphy-daemon/src/routes/ws_session/peer_console.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_start_queue_runs_two_at_most$/) | test(/a_click_goes_before_a_waiting_background_start$/) | test(/a_start_ends_at_the_first_output_or_after_15_seconds$/)))"',
    expect={
        'C3.1': 'the_start_queue_runs_two_at_most',
        'C3.2': 'a_click_goes_before_a_waiting_background_start',
        'C3.3': 'a_start_ends_at_the_first_output_or_after_15_seconds',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
PY = Path(sys.executable).as_posix()
GREP_ADMIT_IN_THREE_SITES = (
    f'"{PY}" -c "import sys; fs = [\'agent_launch\', \'console_launch\', \'peer_console\']; '
    f'miss = [f for f in fs if \'.admit(\' not in open(\'{WS_DIR}/\' + f + \'.rs\', encoding=\'utf-8\').read()]; '
    'print(miss); sys.exit(bool(miss))"'
)
V.run_proof(GREP_ADMIT_IN_THREE_SITES, expect=[], check="C3.4")
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
