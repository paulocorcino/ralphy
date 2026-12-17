#!/usr/bin/env python3
"""Stage 4 of idle-consoles-789-b: the custody record, and orphans ended at daemon start."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-4-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(daemon\\): the custody record ends orphaned consoles at daemon start$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/session/manager.rs',
        'crates/ralphy-daemon/src/session/manager/custody.rs',
        'crates/ralphy-daemon/src/session/manager/pump.rs',
        'crates/ralphy-proc-util/src/pid.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon -p ralphy-proc-util --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_custody_record_follows_spawn_and_end$/) | test(/a_matching_orphan_is_ended_at_start$/) | test(/a_reused_pid_is_not_touched$/) | test(/closing_a_console_forgets_its_custody_entry$/) | test(/a_bad_custody_file_is_set_aside$/)))"',
    expect={
        'C4.1': 'the_custody_record_follows_spawn_and_end',
        'C4.2': 'a_matching_orphan_is_ended_at_start',
        'C4.3': 'a_reused_pid_is_not_touched',
        'C4.4': 'closing_a_console_forgets_its_custody_entry',
        'C4.5': 'a_bad_custody_file_is_set_aside',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
