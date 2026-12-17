#!/usr/bin/env python3
"""Stage 6 of idle-consoles-789-b: the daemon starts each Always on console by itself."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-6-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(daemon\\): the daemon starts Always on consoles by itself$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/routes/ws_session.rs',
        'crates/ralphy-daemon/src/routes/ws_session/always_on.rs',
        'crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs',
        'crates/ralphy-daemon/src/routes/ws_session/console_launch.rs',
        'crates/ralphy-daemon/src/routes/ws_session/peer_console.rs',
        'crates/ralphy-daemon/src/routes.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_start_pass_picks_local_always_on_records$/) | test(/the_start_pass_starts_each_record_once$/) | test(/an_always_on_console_runs_with_no_page$/) | test(/a_record_whose_repo_is_gone_is_skipped$/)))"',
    expect={
        'C6.1': 'the_start_pass_picks_local_always_on_records',
        'C6.2': 'the_start_pass_starts_each_record_once',
        'C6.3': 'an_always_on_console_runs_with_no_page',
        'C6.4': 'a_record_whose_repo_is_gone_is_skipped',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
