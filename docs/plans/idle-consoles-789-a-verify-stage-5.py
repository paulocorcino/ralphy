#!/usr/bin/env python3
"""Stage 5 of idle-consoles-789-a: the process registry and its summary in /api/sessions."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-5-report.md"

V.assert_clean_tree()
SUBJECT_0 = "^feat\\(daemon\\): the process registry keeps each console's processes$"
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/lib.rs',
        'crates/ralphy-daemon/src/process_registry.rs',
        'crates/ralphy-daemon/src/process_registry/rows.rs',
        'crates/ralphy-daemon/src/process_registry/events.rs',
        'crates/ralphy-daemon/src/process_registry/tests.rs',
        'crates/ralphy-daemon/src/session/manager.rs',
        'crates/ralphy-daemon/src/session/manager/pump.rs',
        'crates/ralphy-daemon/src/session.rs',
        'crates/ralphy-daemon/src/routes/api_sessions.rs',
        'crates/ralphy-daemon/assets/ui/globals-sessions.d.ts',
        'crates/ralphy-daemon/src/session/containers.rs',
        'crates/ralphy-daemon/src/session/tests.rs',
        'crates/ralphy-daemon/src/attention/tests.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_gate('node --test crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y -p typescript@7.0.2 tsc --noEmit -p crates/ralphy-daemon/assets/ui', timeout=1800)
V.run_gate('npx -y oxlint@1.97.0 --deny-warnings crates/ralphy-daemon/assets/ui crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y oxfmt@0.82.0 --check crates/ralphy-daemon/assets/ui/*.ts', timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/a_resync_enters_and_leaves_rows$/) | test(/a_resync_twice_changes_nothing$/) | test(/a_member_the_events_missed_appears_at_the_resync$/) | test(/a_fact_not_read_is_null_in_the_summary$/) | test(/a_retired_console_leaves_the_registry$/) | test(/the_session_row_carries_the_processes_block$/) | test(/a_reused_pid_is_a_new_row$/)))"',
    expect={
        'C5.1': 'a_resync_enters_and_leaves_rows',
        'C5.2': 'a_resync_twice_changes_nothing',
        'C5.3': 'a_member_the_events_missed_appears_at_the_resync',
        'C5.4': 'a_fact_not_read_is_null_in_the_summary',
        'C5.5': 'a_retired_console_leaves_the_registry',
        'C5.6': 'the_session_row_carries_the_processes_block',
        'C5.7': 'a_reused_pid_is_a_new_row',
    },
    timeout=3600,
)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
