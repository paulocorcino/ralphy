#!/usr/bin/env python3
"""Stage 2 of idle-consoles-789-a: the Windows job container and the facts of one process."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-2-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(proc-util\\): a Windows job per console, and the facts of one process$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-proc-util/Cargo.toml',
        'crates/ralphy-proc-util/src/lib.rs',
        'crates/ralphy-proc-util/src/container.rs',
        'crates/ralphy-proc-util/src/container/job.rs',
        'crates/ralphy-proc-util/src/container/launcher_side.rs',
        'crates/ralphy-proc-util/src/container/facts.rs',
        'crates/ralphy-proc-util/src/bin/container_test_child.rs',
        'crates/ralphy-proc-util/tests/job.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-proc-util --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-proc-util --no-fail-fast -E "(package(ralphy-proc-util) & (test(/a_job_holds_a_grandchild_born_after_the_assign$/) | test(/ending_a_job_ends_every_member$/) | test(/dropping_the_job_ends_its_members$/) | test(/the_port_reports_a_member_that_enters_and_leaves$/) | test(/a_child_that_asks_for_breakaway_leaves_the_job$/) | test(/process_facts_are_known_or_unknown$/) | test(/wait_ready_returns_on_the_event_and_fails_on_timeout$/) | test(/container_modes_have_their_wire_words$/)))"',
    expect={
        'C2.1': 'a_job_holds_a_grandchild_born_after_the_assign',
        'C2.2': 'ending_a_job_ends_every_member',
        'C2.3': 'dropping_the_job_ends_its_members',
        'C2.4': 'the_port_reports_a_member_that_enters_and_leaves',
        'C2.5': 'a_child_that_asks_for_breakaway_leaves_the_job',
        'C2.6': 'process_facts_are_known_or_unknown',
        'C2.7': 'wait_ready_returns_on_the_event_and_fails_on_timeout',
        'C2.8': 'container_modes_have_their_wire_words',
    },
    timeout=3600,
)
V.run_proof('cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings', expect=[], check="C2.9", timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
