#!/usr/bin/env python3
"""Stage 6 of idle-consoles-789-a: sampling observers and the work-process kind."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-6-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(daemon\\): sampling observers and the work-process kind$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/process_registry.rs',
        'crates/ralphy-daemon/src/process_registry/observers.rs',
        'crates/ralphy-daemon/src/process_registry/kind.rs',
        'crates/ralphy-daemon/src/process_registry/tests.rs',
        'crates/ralphy-daemon/src/session/manager/agent_status.rs',
        'crates/ralphy-daemon/src/session/manager/pump.rs',
        'crates/ralphy-daemon/src/process_registry/rows.rs',
        'crates/ralphy-daemon/src/session/manager.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_first_observer_starts_sampling_and_the_last_stops_it$/) | test(/a_process_left_running_after_its_turn_is_work$/) | test(/a_process_born_outside_a_turn_is_agent$/) | test(/without_a_turn_source_a_child_is_work$/) | test(/the_sampler_runs_at_the_smallest_interval$/) | test(/a_sample_fills_the_summary$/)))"',
    expect={
        'C6.1': 'the_first_observer_starts_sampling_and_the_last_stops_it',
        'C6.2': 'a_process_left_running_after_its_turn_is_work',
        'C6.3': 'a_process_born_outside_a_turn_is_agent',
        'C6.4': 'without_a_turn_source_a_child_is_work',
        'C6.5': 'the_sampler_runs_at_the_smallest_interval',
        'C6.6': 'a_sample_fills_the_summary',
    },
    timeout=3600,
)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
